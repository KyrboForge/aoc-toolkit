use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::debounce::Debounce;
use super::filter::{Filter, Snapshot};
use super::{ChangeSource, WatchError};
use crate::project::Project;

const QUIET: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub(crate) struct Changes {
    pub changed: bool,
    pub warnings: Vec<String>,
}

/// Native filesystem notifications for one project. Events only wake it up;
/// the content snapshot decides whether anything changed.
pub(crate) struct Monitor {
    filter: Filter,
    watcher: RecommendedWatcher,
    events: mpsc::Receiver<notify::Result<notify::Event>>,
    disconnected: bool,
    debounce: Debounce,
    baseline: Snapshot,
}

impl Monitor {
    /// Watches the root and each relevant top-level directory, so build
    /// output at the root is never registered.
    pub(crate) fn new(project: &Project) -> Result<Self, WatchError> {
        let root = project.root.canonicalize().map_err(notify::Error::io)?;
        let (sender, events) = mpsc::channel();
        let mut watcher =
            RecommendedWatcher::new(sender, Config::default().with_follow_symlinks(false))?;
        watcher.watch(&root, RecursiveMode::NonRecursive)?;
        let mut filter = Filter::new(root, &project.config.progress.readme);
        if let Ok(cache) = crate::client::cache::root() {
            filter = filter.excluding_cache(&cache);
        }
        let mut monitor = Self {
            filter,
            watcher,
            events,
            disconnected: false,
            debounce: Debounce::new(QUIET),
            baseline: Snapshot::new(),
        };
        for path in monitor.top_level()? {
            monitor.watch_top_level(&path)?;
        }
        // Take the baseline after registration and before planning or execution.
        monitor.mark();
        Ok(monitor)
    }

    fn top_level(&self) -> notify::Result<Vec<PathBuf>> {
        std::fs::read_dir(self.filter.root())
            .and_then(|entries| entries.map(|entry| Ok(entry?.path())).collect())
            .map_err(notify::Error::io)
    }

    fn watch_top_level(&mut self, path: &Path) -> notify::Result<()> {
        if path.parent() != Some(self.filter.root())
            || !path.symlink_metadata().is_ok_and(|entry| entry.is_dir())
            || self.filter.ignores(path)
        {
            return Ok(());
        }
        // After a replacement, a backend can still have the old watch by path.
        let _ = self.watcher.unwatch(path);
        self.watcher.watch(path, RecursiveMode::Recursive)
    }

    fn repair_watches(&mut self, warnings: &mut Vec<String>) {
        match self.top_level() {
            Ok(paths) => {
                for path in paths {
                    if let Err(error) = self.watch_top_level(&path) {
                        warnings.push(format!("Cannot watch {}: {error}", path.display()));
                    }
                }
            }
            Err(error) => warnings.push(format!("Cannot rescan project watches: {error}")),
        }
    }

    /// Whether this event might have changed relevant content.
    fn accept(&mut self, event: &notify::Event, warnings: &mut Vec<String>) -> bool {
        if event.need_rescan() {
            self.repair_watches(warnings);
            return true;
        }
        if matches!(
            event.kind,
            EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_))
        ) {
            return false;
        }
        let mut relevant = false;
        for path in &event.paths {
            if self.filter.ignores(path) {
                continue;
            }
            relevant = true;
            if matches!(
                event.kind,
                EventKind::Any | EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
            ) && let Err(error) = self.watch_top_level(path)
            {
                warnings.push(format!("Cannot watch {}: {error}", path.display()));
            }
        }
        relevant
    }

    fn poll_at(&mut self, now: Instant) -> Changes {
        let mut changes = Changes::default();
        // Limit each drain so continuous writes leave time for cancellation.
        for _ in 0..1024 {
            let wake = match self.events.try_recv() {
                Ok(Ok(event)) => self.accept(&event, &mut changes.warnings),
                Ok(Err(error)) => {
                    changes.warnings.push(format!("File watcher: {error}"));
                    true
                }
                Err(error) => {
                    if error == mpsc::TryRecvError::Disconnected && !self.disconnected {
                        changes
                            .warnings
                            .push("File watcher disconnected".to_owned());
                        self.disconnected = true;
                    }
                    // shortcut: an edit reverted within the quiet period is missed even if the
                    // build read it, queue on writes if that happens without causing loops.
                    changes.changed =
                        self.debounce.settled(now) && self.filter.snapshot() != self.baseline;
                    break;
                }
            };
            if wake {
                self.debounce.record(now);
            }
        }
        changes
    }
}

impl ChangeSource for Monitor {
    fn poll(&mut self) -> Changes {
        self.poll_at(Instant::now())
    }

    fn mark(&mut self) {
        self.baseline = self.filter.snapshot();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::thread;

    use super::*;

    fn project(root: &Path) -> Project {
        let config = toml::from_str(
            "schema_version = 1\n[project]\nlanguage = \"rust\"\nsolutions = \"src\"\n\
             [runner]\nmanifest = \"Cargo.toml\"\nprofile = \"release\"\n",
        )
        .unwrap();
        Project {
            root: root.to_path_buf(),
            config,
        }
    }

    fn wait_for_change(monitor: &mut Monitor) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let changes = monitor.poll();
            assert!(changes.warnings.is_empty(), "{:?}", changes.warnings);
            if changes.changed {
                monitor.mark();
                return;
            }
            assert!(Instant::now() < deadline, "file change was not reported");
            thread::sleep(Duration::from_millis(25));
        }
    }

    #[test]
    fn native_watcher_registers_new_top_level_directories() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let mut monitor = Monitor::new(&project(root)).unwrap();

        // Watch registration must catch creation of the directory itself.
        fs::create_dir(root.join("shared")).unwrap();
        let source = root.join("shared/grid.rs");
        fs::write(&source, "synthetic one").unwrap();
        wait_for_change(&mut monitor);

        // A non-recursive root watch alone cannot see this second edit.
        fs::write(source, "synthetic two").unwrap();
        wait_for_change(&mut monitor);
    }

    #[test]
    fn atomic_saves_and_identical_rewrites_use_settled_content() {
        use notify::Event;
        use notify::event::{CreateKind, Flag, MetadataKind, RenameMode};

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let source = root.join("lib.rs");
        let temporary = root.join("lib.rs.tmp");
        fs::write(&source, "synthetic one").unwrap();
        let mut monitor = Monitor::new(&project(&root)).unwrap();

        let (sender, events) = mpsc::channel();
        monitor.events = events;
        let send = |event| sender.send(Ok(event)).unwrap();
        let now = Instant::now();
        let renamed = || {
            Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
                .add_path(temporary.clone())
                .add_path(source.clone())
        };

        fs::write(&temporary, "synthetic two").unwrap();
        send(Event::new(EventKind::Create(CreateKind::File)).add_path(temporary.clone()));
        assert!(!monitor.poll_at(now).changed);

        fs::rename(&temporary, &source).unwrap();
        send(renamed());
        assert!(!monitor.poll_at(now + QUIET).changed);
        assert!(monitor.poll_at(now + QUIET * 2).changed);
        monitor.mark();
        assert!(!monitor.poll_at(now + QUIET * 3).changed);

        fs::write(&temporary, "synthetic two").unwrap();
        fs::rename(&temporary, &source).unwrap();
        send(renamed());
        assert!(!monitor.poll_at(now + QUIET * 4).changed);
        assert!(!monitor.poll_at(now + QUIET * 5).changed);

        fs::write(&source, "synthetic three").unwrap();
        send(
            Event::new(EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)))
                .add_path(source.clone()),
        );
        assert!(!monitor.poll_at(now + QUIET * 6).changed);
        assert!(!monitor.poll_at(now + QUIET * 7).changed);

        send(Event::new(EventKind::Other).set_flag(Flag::Rescan));
        assert!(!monitor.poll_at(now + QUIET * 8).changed);
        assert!(monitor.poll_at(now + QUIET * 9).changed);
    }
}
