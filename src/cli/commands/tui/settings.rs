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
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use serde::{Deserialize, Serialize};

use super::{
    components::{dialog_area, filled_panel, table_selected, take_top},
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

    fn values(&self) -> [(&'static str, bool); ROWS] {
        let on = |value| if value { "on" } else { "off" };
        [
            (self.saved.theme.name(), self.theme_override()),
            (self.saved.icons.name(), self.icon_override()),
            (
                on(self.saved.reduced_motion),
                self.motion_override().is_some(),
            ),
            (on(self.saved.mouse), false),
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
    let wide = area.width >= 72 && area.height >= 15;
    let step = if wide {
        2 + u16::from(area.height >= 19)
    } else {
        1
    };
    let area = dialog_area(
        area,
        if wide { 116 } else { 64 },
        if wide { 21 } else { 13 },
    );
    let config_rows = if wide {
        5
    } else {
        area.height.saturating_sub(6)
    };
    let [content, notes] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(config_rows)]).areas(area);
    let list = if wide {
        let [list, preview] = Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)])
            .spacing(2)
            .areas(content);
        draw_preview(frame, theme, preview);
        list
    } else {
        content
    };

    draw_preferences(frame, picker, row, list, step);

    let block = filled_panel(theme, " Configuration ", false);
    let inner = if notes.height >= 4 {
        block.inner(notes)
    } else {
        notes
    };
    if notes.height >= 4 {
        frame.render_widget(block, notes);
    }
    let mut lines = Vec::new();
    if let Some(warning) = &picker.settings.warning {
        lines.push(Line::styled(warning.as_str(), theme.warning));
    }
    lines.push(Line::styled(
        "Environment overrides saved preferences.",
        theme.muted,
    ));
    lines.push(Line::styled(
        if picker.demo {
            "Demo mode: changes affect this session only."
        } else {
            "Saved per user. Changes apply immediately."
        },
        theme.info,
    ));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

fn draw_preferences(frame: &mut Frame<'_>, picker: &Picker, row: usize, list: Rect, step: u16) {
    let theme = picker.theme;
    let block = filled_panel(theme, " Settings ", true);
    let mut list_rows = block.inner(list);
    frame.render_widget(block, list);
    let count = usize::from(list_rows.height / step).min(ROWS);
    let offset = (row + 1).saturating_sub(count);
    let labels = ["Theme", "Icons", "Reduced motion", "Mouse"];
    let details = [
        "Choose the colour palette",
        "Choose Unicode or ASCII symbols",
        "Skip non-essential visual effects",
        "Click safe actions and select rows",
    ];
    for (index, (value, overridden)) in picker
        .settings
        .values()
        .into_iter()
        .enumerate()
        .skip(offset)
        .take(count)
    {
        let selected = row == index;
        let item = take_top(&mut list_rows, step);
        if selected {
            frame.buffer_mut().set_style(item, theme.selection);
        }
        let marker = if selected {
            theme.icons.highlight
        } else {
            "  "
        };
        let mut line = Line::from(vec![
            Span::styled(marker, theme.accent),
            Span::styled(
                if step > 1 {
                    format!("{:<16}", labels[index])
                } else {
                    format!("{} ", labels[index])
                },
                theme.text().bold(),
            ),
            preference_chip(theme, index, value),
        ]);
        if overridden {
            line.push_span(Span::styled(" (environment wins)", theme.warning));
        }
        if selected {
            line = table_selected(theme, line);
        }
        let mut text = vec![line];
        if step > 1 {
            text.push(Line::styled(format!("  {}", details[index]), theme.muted));
        }
        frame.render_widget(Paragraph::new(text), item);
        picker.mouse.region(item, Hit::Setting(index));
    }
}

fn preference_chip(theme: Theme, index: usize, value: &str) -> Span<'static> {
    let (label, style) = if index < 2 {
        let (left, right) = if theme.is_ascii() {
            ("<", ">")
        } else {
            ("◀", "▶")
        };
        (
            format!(" {left} {value} {right} "),
            theme.surfaces.success_fill,
        )
    } else {
        let on = value == "on";
        let dot = match (theme.is_ascii(), on) {
            (true, true) => "*",
            (true, false) => "o",
            (false, true) => "●",
            (false, false) => "○",
        };
        let style = if on {
            theme.surfaces.success_fill
        } else {
            theme.surfaces.elevated.patch(theme.muted)
        };
        (format!(" {dot} {value} "), style)
    };
    Span::styled(label, style.bold())
}

fn draw_preview(frame: &mut Frame<'_>, theme: Theme, area: Rect) {
    let block = filled_panel(theme, " Theme preview ", false);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let lines = [
        (theme.icons.earned, "Verified star", theme.star),
        (theme.icons.ran, "Run successful", theme.success),
        (theme.icons.busy, "Running / info", theme.info),
        (theme.icons.registered, "Focus / selection", theme.accent),
        (theme.icons.panicked, "Failure", theme.error),
        ("!", "Stale / warning", theme.warning),
    ]
    .into_iter()
    .map(|(icon, label, style)| {
        let swatch = style
            .fg
            .map_or_else(Style::new, |color| Style::new().bg(color));
        Line::from(vec![
            Span::styled("   ", swatch),
            Span::styled(format!("  {icon}  {label}"), style.bold()),
        ])
    })
    .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
