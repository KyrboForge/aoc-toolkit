use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use crate::project::ReadmeSettings;

/// Fingerprints for files that can trigger a rerun.
pub(crate) type Snapshot = BTreeMap<PathBuf, u64>;

const SNAPSHOT_BUFFER_SIZE: usize = 64 * 1024;
const CONTENT_LIMIT: u64 = 64 * 1024 * 1024;

/// Decides which paths of a project matter, for both events and snapshots.
pub(crate) struct Filter {
    root: PathBuf,
    readme: Option<PathBuf>,
    cache: Option<PathBuf>,
}

impl Filter {
    /// `root` must be canonical, like the paths later passed to [`Self::ignores`].
    pub(crate) fn new(root: PathBuf, readme: &ReadmeSettings) -> Self {
        // The toolkit rewrites this file after a run.
        let readme = readme
            .enabled
            .then(|| {
                readme
                    .path
                    .as_deref()
                    .unwrap_or_else(|| Path::new("README.md"))
            })
            .filter(|path| {
                path.components()
                    .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
            })
            .map(|path| {
                path.components()
                    .filter(|component| matches!(component, Component::Normal(_)))
                    .collect()
            });
        Self {
            root,
            readme,
            cache: None,
        }
    }

    /// Ignores a cache directory that the user placed inside the project.
    pub(crate) fn excluding_cache(mut self, cache: &Path) -> Self {
        let cache = resolve(cache);
        self.cache = (cache != self.root && cache.starts_with(&self.root)).then_some(cache);
        self
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn ignores(&self, path: &Path) -> bool {
        let Ok(relative) = path.strip_prefix(&self.root) else {
            return true;
        };
        if self
            .cache
            .as_ref()
            .is_some_and(|cache| path.starts_with(cache))
        {
            return true;
        }
        if let Some(readme) = &self.readme {
            // Its atomic replacement is a `.tmpXXXXXX` sibling.
            let temporary = relative.parent() == readme.parent()
                && relative
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_prefix(".tmp"))
                    .is_some_and(|suffix| {
                        suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
                    });
            if relative == readme || temporary {
                return true;
            }
        }

        let mut current = self.root.clone();
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            let name = component.as_os_str().to_string_lossy();
            // A `target` module inside the sources is not a build directory.
            let build_directory =
                name == "target" && (current == self.root || current.join("Cargo.toml").is_file());
            if build_directory || ignored_name(&name) {
                return true;
            }
            current.push(component);
            if let Ok(metadata) = current.symlink_metadata() {
                if metadata.is_symlink() && components.peek().is_some() {
                    return true;
                }
                if metadata.is_dir()
                    && current
                        .join("CACHEDIR.TAG")
                        .symlink_metadata()
                        .is_ok_and(|tag| tag.is_file())
                {
                    return true;
                }
            }
        }
        false
    }

    /// Hashes relevant files without following symlinks. Entries that vanish or
    /// cannot be read are left out.
    pub(crate) fn snapshot(&self) -> Snapshot {
        let mut snapshot = Snapshot::new();
        let mut directories = vec![self.root.clone()];
        let mut buffer = vec![0; SNAPSHOT_BUFFER_SIZE];
        while let Some(directory) = directories.pop() {
            let Ok(entries) = fs::read_dir(directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if self.ignores(&path) {
                    continue;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let mut hasher = DefaultHasher::new();
                if kind.is_dir() {
                    directories.push(path);
                    continue;
                } else if kind.is_symlink() {
                    fs::read_link(&path).ok().hash(&mut hasher);
                } else if kind.is_file() {
                    if hash_file(&path, &mut buffer, &mut hasher).is_err() {
                        continue;
                    }
                } else {
                    continue;
                }
                snapshot.insert(path, hasher.finish());
            }
        }
        snapshot
    }
}

/// Canonicalizes a path whose last components may not exist yet.
fn resolve(path: &Path) -> PathBuf {
    path.canonicalize()
        .unwrap_or_else(|_| match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => resolve(parent).join(name),
            _ => path.to_path_buf(),
        })
}

fn hash_file(path: &Path, buffer: &mut [u8], hasher: &mut DefaultHasher) -> std::io::Result<()> {
    let mut file = fs::File::open(path)?;
    let metadata = file.metadata()?;
    let len = metadata.len();
    len.hash(hasher);
    if len > CONTENT_LIMIT {
        metadata.modified()?.hash(hasher);
        return Ok(());
    }

    // Fill each chunk completely so short reads cannot affect the fingerprint.
    // Stop at the initial length even if another process keeps appending.
    let mut remaining = usize::try_from(len).map_err(std::io::Error::other)?;
    while remaining > 0 {
        let count = remaining.min(buffer.len());
        file.read_exact(&mut buffer[..count])?;
        hasher.write(&buffer[..count]);
        remaining -= count;
    }
    Ok(())
}

fn ignored_name(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".aoc-toolkit"
            | "Cargo.lock"
            | "puzzle.md"
            | "puzzle.html"
            | "puzzle.txt"
            | "4913"
            | ".DS_Store"
    ) || [".env", ".#"].iter().any(|prefix| name.starts_with(prefix))
        || ["~", ".swp", ".swx", ".tmp"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        || (name.starts_with('#') && name.ends_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, content: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn ignores_generated_private_and_editor_files_only() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        write(root, "Cargo.toml", "");
        write(root, "build-output/CACHEDIR.TAG", "");
        let readme = ReadmeSettings {
            enabled: true,
            path: Some("./docs/progress.md".into()),
            ..ReadmeSettings::default()
        };
        let filter = Filter::new(root.to_path_buf(), &readme);

        for path in [
            "target/debug/app",
            "build-output/debug/app",
            ".git/index",
            ".aoc-toolkit/progress/rust.json",
            ".env",
            ".env.local",
            "Cargo.lock",
            "docs/progress.md",
            "docs/.tmpAb12Cd",
            "src/2025/puzzle.md",
            "puzzle.html",
            "puzzle.txt",
            "src/lib.rs~",
            "src/.lib.rs.swp",
            "src/.lib.rs.swx",
            "src/lib.rs.tmp",
            "src/.#lib.rs",
            "src/#lib.rs#",
            "src/4913",
            ".DS_Store",
        ] {
            assert!(filter.ignores(&root.join(path)), "{path}");
        }
        for path in [
            "src/lib.rs",
            "src/target/mod.rs",
            "shared/src/grid.rs",
            "tests/fixtures/example.txt",
            "Cargo.toml",
            ".cargo/config.toml",
            "aoc.toml",
            "docs/notes.md",
            "docs/.tmp-config",
            "README.md",
        ] {
            assert!(!filter.ignores(&root.join(path)), "{path}");
        }
    }

    #[test]
    fn ignores_only_a_cache_inside_the_project() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        write(&root, "src/lib.rs", "synthetic");
        let filter = |cache: &Path| {
            Filter::new(root.clone(), &ReadmeSettings::default()).excluding_cache(cache)
        };

        // The cache may not exist yet, and may be spelled through a symlink.
        let inside = filter(&directory.path().join("local/cache"));
        let before = inside.snapshot();
        write(&root, "local/cache/inputs/synthetic.txt", "1");
        assert_eq!(inside.snapshot(), before);
        assert!(inside.ignores(&root.join("local/cache/inputs")));

        assert!(!filter(&root).ignores(&root.join("src/lib.rs")));
        assert!(!filter(root.parent().unwrap()).ignores(&root.join("src/lib.rs")));
    }

    #[test]
    fn snapshot_reflects_content_rather_than_events() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        write(root, "src/lib.rs", "synthetic one");
        let filter = Filter::new(root.to_path_buf(), &ReadmeSettings::default());
        let before = filter.snapshot();

        write(root, "src/lib.rs", "synthetic one");
        write(root, "target/debug/app", "binary");
        assert_eq!(filter.snapshot(), before);

        write(root, "src/lib.rs", "synthetic two");
        assert_ne!(filter.snapshot(), before);
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_does_not_read_through_symlinks() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("project");
        let outside = directory.path().join("outside");
        write(&root, "shared/lib.rs", "in project");
        write(&outside, "lib.rs", "outside project");
        std::os::unix::fs::symlink(&outside, root.join("linked-dir")).unwrap();
        std::os::unix::fs::symlink(outside.join("lib.rs"), root.join("linked-file")).unwrap();
        let filter = Filter::new(root.clone(), &ReadmeSettings::default());
        let before = filter.snapshot();
        write(&outside, "lib.rs", "new content outside project");
        assert_eq!(filter.snapshot(), before);
        assert!(filter.ignores(&root.join("linked-dir/lib.rs")));
    }

    #[test]
    fn snapshot_uses_size_and_mtime_above_the_content_limit() {
        use std::io::Write as _;
        use std::time::{Duration, UNIX_EPOCH};

        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let path = root.join("large.bin");
        let mut file = fs::File::create(path).unwrap();
        let limit = 64 * 1024 * 1024;
        file.set_len(limit + 1).unwrap();
        let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        file.set_modified(modified).unwrap();
        let filter = Filter::new(root.to_path_buf(), &ReadmeSettings::default());
        let before = filter.snapshot();
        assert_eq!(before.len(), 1);

        file.write_all(b"synthetic edit").unwrap();
        file.set_modified(modified).unwrap();
        assert_eq!(filter.snapshot(), before);

        file.set_modified(modified + Duration::from_secs(5))
            .unwrap();
        assert_ne!(filter.snapshot(), before);
        file.set_modified(modified).unwrap();
        file.set_len(limit + 2).unwrap();
        file.set_modified(modified).unwrap();
        assert_ne!(filter.snapshot(), before);
    }
}
