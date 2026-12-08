//! User-level TUI preferences and their screen. Environment variables win over
//! saved values, which win over terminal detection. No secrets belong here.

use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::{List, ListState, Paragraph, Wrap},
};
use serde::{Deserialize, Serialize};

use super::{
    components::panel,
    mouse::Hit,
    picker::{Overlay, Picker},
    theme::Theme,
};

const ENVIRONMENT: [&str; 7] = [
    "AOC_THEME",
    "NO_COLOR",
    "AOC_ICONS",
    "AOC_REDUCED_MOTION",
    "COLORTERM",
    "WT_SESSION",
    "TERM",
];
const ROWS: usize = 4;
const MAX_FILE_BYTES: u64 = 4096;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum ThemeChoice {
    #[default]
    Auto,
    Terminal,
    Mono,
    Catppuccin,
}

impl ThemeChoice {
    const ALL: [Self; 4] = [Self::Auto, Self::Terminal, Self::Mono, Self::Catppuccin];

    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Terminal => "terminal",
            Self::Mono => "mono",
            Self::Catppuccin => "catppuccin",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum IconChoice {
    #[default]
    Auto,
    Unicode,
    Ascii,
}

impl IconChoice {
    const ALL: [Self; 3] = [Self::Auto, Self::Unicode, Self::Ascii];

    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Unicode => "unicode",
            Self::Ascii => "ascii",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub theme: ThemeChoice,
    pub icons: IconChoice,
    pub reduced_motion: bool,
    pub mouse: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Auto,
            icons: IconChoice::Auto,
            reduced_motion: false,
            mouse: true,
        }
    }
}

/// Saved preferences plus the environment captured at startup.
#[derive(Default)]
pub(super) struct Settings {
    pub saved: Preferences,
    env: BTreeMap<&'static str, String>,
    /// `None` never writes: demo mode and tests without a temporary directory.
    path: Option<PathBuf>,
    pub warning: Option<String>,
}

impl Settings {
    pub fn from_user(demo: bool) -> Self {
        let env = ENVIRONMENT
            .into_iter()
            .filter_map(|key| Some((key, std::env::var_os(key)?.to_string_lossy().into_owned())))
            .collect();
        let path = dirs::config_dir().map(|dir| dir.join("aoc-toolkit").join("tui.toml"));
        Self::load(path, env, !demo)
    }

    pub fn load(
        path: Option<PathBuf>,
        env: BTreeMap<&'static str, String>,
        writable: bool,
    ) -> Self {
        let (saved, warning) = match path.as_deref().map(read) {
            Some(Ok(saved)) => (saved, None),
            Some(Err(error)) => (
                Preferences::default(),
                Some(format!(
                    "Preferences unreadable, using defaults ({})",
                    error.kind()
                )),
            ),
            None => (Preferences::default(), None),
        };
        Self {
            saved,
            env,
            path: path.filter(|_| writable),
            warning,
        }
    }

    fn var(&self, key: &str) -> Option<&str> {
        self.env.get(key).map(String::as_str)
    }

    fn theme_override(&self) -> bool {
        matches!(
            self.var("AOC_THEME"),
            Some("catppuccin" | "terminal" | "mono")
        ) || self.var("NO_COLOR").is_some_and(|value| !value.is_empty())
    }

    fn icon_override(&self) -> bool {
        matches!(self.var("AOC_ICONS"), Some("unicode" | "ascii"))
    }

    fn motion_override(&self) -> Option<bool> {
        let value = self.var("AOC_REDUCED_MOTION").filter(|v| !v.is_empty())?;
        Some(!matches!(value, "0" | "false"))
    }

    pub fn theme(&self) -> Theme {
        Theme::resolve(|key| {
            match key {
                "AOC_THEME" if !self.theme_override() => Some(self.saved.theme.name()),
                "AOC_ICONS" if !self.icon_override() => Some(self.saved.icons.name()),
                _ => self.var(key),
            }
            .map(str::to_owned)
        })
    }

    pub fn reduced_motion(&self) -> bool {
        self.motion_override().unwrap_or(self.saved.reduced_motion)
    }

    fn change(&mut self, row: usize, backwards: bool) {
        // Another instance may have saved since the file was read; only this row changes.
        // After a warning the session values are newer than the file.
        if self.warning.is_none()
            && let Some(latest) = self.path.as_deref().and_then(|path| read(path).ok())
        {
            self.saved = latest;
        }
        let saved = &mut self.saved;
        match row {
            0 => saved.theme = cycle(&ThemeChoice::ALL, saved.theme, backwards),
            1 => saved.icons = cycle(&IconChoice::ALL, saved.icons, backwards),
            2 => saved.reduced_motion = !saved.reduced_motion,
            _ => saved.mouse = !saved.mouse,
        }
        if let Some(path) = &self.path {
            self.warning = write(path, self.saved)
                .err()
                .map(|error| format!("Preferences not saved ({})", error.kind()));
        }
    }

    fn rows(&self) -> [String; ROWS] {
        let on = |value| if value { "on" } else { "off" };
        let note = |overridden| {
            if overridden {
                "  (environment wins)"
            } else {
                ""
            }
        };
        [
            format!(
                "Theme           {}{}",
                self.saved.theme.name(),
                note(self.theme_override())
            ),
            format!(
                "Icons           {}{}",
                self.saved.icons.name(),
                note(self.icon_override())
            ),
            format!(
                "Reduced motion  {}{}",
                on(self.saved.reduced_motion),
                note(self.motion_override().is_some())
            ),
            format!("Mouse           {}", on(self.saved.mouse)),
        ]
    }
}

fn cycle<T: Copy + PartialEq>(all: &[T], current: T, backwards: bool) -> T {
    let index = all.iter().position(|item| *item == current).unwrap_or(0);
    let step = if backwards { all.len() - 1 } else { 1 };
    all[(index + step) % all.len()]
}

/// A missing file is the default; anything else unreadable is an error.
fn read(path: &Path) -> io::Result<Preferences> {
    use std::io::Read;
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(error) => return Err(error),
    };
    let mut text = String::new();
    file.take(MAX_FILE_BYTES).read_to_string(&mut text)?;
    toml::from_str(&text).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn write(path: &Path, preferences: Preferences) -> io::Result<()> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(directory)?;
    let text = toml::to_string(&preferences).map_err(|_| io::ErrorKind::InvalidData)?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(text.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

impl Picker {
    pub(super) fn handle_settings_key(&mut self, key: KeyEvent, row: usize) {
        let press = key.kind == KeyEventKind::Press;
        let next = match key.code {
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char(',') => {
                self.overlay = None;
                return;
            }
            KeyCode::Up | KeyCode::BackTab => (row + ROWS - 1) % ROWS,
            KeyCode::Down | KeyCode::Tab => (row + 1) % ROWS,
            KeyCode::Enter | KeyCode::Right | KeyCode::Left | KeyCode::Char(' ') if press => {
                self.settings.change(row, key.code == KeyCode::Left);
                self.theme = self.settings.theme();
                row
            }
            _ => row,
        };
        self.overlay = Some(Overlay::Settings(next));
    }
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, row: usize, area: Rect) {
    let theme = picker.theme;
    let block = panel(theme, " Settings ", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let [list, notes] = Layout::vertical([Constraint::Length(4), Constraint::Min(0)]).areas(inner);
    let mut state = ListState::default().with_selected(Some(row));
    frame.render_stateful_widget(
        List::new(picker.settings.rows())
            .highlight_symbol(theme.icons.highlight)
            .highlight_style(theme.selection),
        list,
        &mut state,
    );
    picker
        .mouse
        .rows(list, state.offset(), ROWS, |row| Some(Hit::Setting(row)));
    let mut lines = vec![Line::default()];
    if let Some(warning) = &picker.settings.warning {
        lines.push(Line::styled(warning.as_str(), theme.warning));
        lines.push(Line::styled(
            "Changing a setting replaces the file.",
            theme.muted,
        ));
    }
    lines.push(Line::styled(
        if picker.demo {
            "Demo mode: changes last for this session only."
        } else {
            "Saved for your user, not in the project."
        },
        theme.muted,
    ));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), notes);
}
