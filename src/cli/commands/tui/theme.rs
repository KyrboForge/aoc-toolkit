use std::{borrow::Cow, time::Duration};

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    symbols::border,
};

#[derive(Clone, Copy)]
pub(super) struct Icons {
    pub identity: &'static str,
    pub locked: &'static str,
    pub available: &'static str,
    pub registered: &'static str,
    pub ran: &'static str,
    pub panicked: &'static str,
    pub earned: &'static str,
    pub missing: &'static str,
    pub unknown: &'static str,
    pub busy: &'static str,
    pub separator: &'static str,
    pub highlight: &'static str,
    pub ellipsis: &'static str,
}

const UNICODE: Icons = Icons {
    identity: "🎄",
    locked: "■",
    available: "○",
    registered: "◆",
    ran: "✓",
    panicked: "×",
    earned: "★",
    missing: "☆",
    unknown: "?",
    busy: "●",
    separator: " · ",
    highlight: "› ",
    ellipsis: "…",
};

const ASCII: Icons = Icons {
    identity: "*",
    locked: "#",
    available: "o",
    registered: "+",
    ran: "v",
    panicked: "x",
    earned: "*",
    missing: "-",
    unknown: "?",
    busy: "*",
    separator: " . ",
    highlight: "> ",
    ellipsis: ".",
};

pub(super) struct Surfaces {
    pub shell: Style,
    pub surface: Style,
    pub elevated: Style,
    pub inset: Style,
    pub dim: Style,
    pub primary: Style,
    pub success_fill: Style,
    pub warning_fill: Style,
    pub error_fill: Style,
    pub info_fill: Style,
}

const BASE: Color = Color::Rgb(16, 24, 32);
const GREEN: Color = Color::Rgb(143, 224, 168);
const GOLD: Color = Color::Rgb(244, 205, 121);
const BLUE: Color = Color::Rgb(137, 199, 245);
const ERROR: Color = Color::Rgb(255, 154, 159);
const ELEVATED: Color = Color::Rgb(41, 60, 72);

static WINTER_SURFACES: Surfaces = Surfaces {
    shell: Style::new().bg(Color::Rgb(24, 37, 47)),
    surface: Style::new().bg(Color::Rgb(29, 44, 55)),
    elevated: Style::new().bg(ELEVATED),
    inset: Style::new().bg(BASE),
    dim: Style::new().fg(Color::Rgb(115, 141, 155)),
    primary: Style::new().fg(BASE).bg(GREEN).add_modifier(Modifier::BOLD),
    success_fill: Style::new().fg(GREEN).bg(Color::Rgb(33, 70, 56)),
    warning_fill: Style::new().fg(GOLD).bg(ELEVATED),
    error_fill: Style::new().fg(ERROR).bg(Color::Rgb(72, 45, 56)),
    info_fill: Style::new().fg(BLUE).bg(Color::Rgb(37, 63, 83)),
};

static MONO_SURFACES: Surfaces = Surfaces {
    shell: Style::new(),
    surface: Style::new(),
    elevated: Style::new().add_modifier(Modifier::BOLD),
    inset: Style::new(),
    dim: Style::new(),
    primary: Style::new()
        .add_modifier(Modifier::REVERSED)
        .add_modifier(Modifier::BOLD),
    success_fill: Style::new().add_modifier(Modifier::BOLD),
    warning_fill: Style::new().add_modifier(Modifier::UNDERLINED),
    error_fill: Style::new()
        .add_modifier(Modifier::BOLD)
        .add_modifier(Modifier::UNDERLINED),
    info_fill: Style::new().add_modifier(Modifier::BOLD),
};

static TERMINAL_SURFACES: Surfaces = Surfaces {
    success_fill: Style::new().fg(Color::LightGreen),
    warning_fill: Style::new().fg(Color::LightYellow),
    error_fill: Style::new().fg(Color::LightRed),
    info_fill: Style::new().fg(Color::LightBlue),
    ..MONO_SURFACES
};

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub base: Style,
    pub surfaces: &'static Surfaces,
    pub muted: Style,
    pub accent: Style,
    pub info: Style,
    pub success: Style,
    pub warning: Style,
    pub error: Style,
    pub star: Style,
    pub border: Style,
    pub focused_border: Style,
    pub selection: Style,
    pub key_hint: Style,
    pub icons: &'static Icons,
    ascii: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self::winter()
    }
}

impl Theme {
    fn winter() -> Self {
        let violet = Color::Rgb(200, 179, 245);
        Self {
            base: Style::new().fg(Color::Rgb(227, 237, 240)).bg(BASE),
            surfaces: &WINTER_SURFACES,
            muted: Style::new().fg(Color::Rgb(163, 181, 191)),
            accent: Style::new().fg(violet).bold(),
            info: Style::new().fg(BLUE),
            success: Style::new().fg(GREEN),
            warning: Style::new().fg(GOLD),
            error: Style::new().fg(ERROR),
            star: Style::new().fg(GOLD),
            border: Style::new().fg(Color::Rgb(70, 96, 109)),
            focused_border: Style::new().fg(violet),
            selection: Style::new().bg(Color::Rgb(52, 73, 87)).bold(),
            key_hint: Style::new().fg(violet).bold(),
            icons: &UNICODE,
            ascii: false,
        }
    }

    fn terminal() -> Self {
        Self {
            surfaces: &TERMINAL_SURFACES,
            accent: Style::new().fg(Color::LightMagenta).bold(),
            info: Style::new().fg(Color::LightBlue),
            success: Style::new().fg(Color::LightGreen),
            warning: Style::new().fg(Color::LightYellow),
            error: Style::new().fg(Color::LightRed),
            star: Style::new().fg(Color::Yellow),
            focused_border: Style::new().fg(Color::LightMagenta),
            key_hint: Style::new().fg(Color::LightCyan).bold(),
            ..Self::mono()
        }
    }

    fn mono() -> Self {
        Self {
            base: Style::new(),
            surfaces: &MONO_SURFACES,
            muted: Style::new().dim(),
            accent: Style::new().bold(),
            info: Style::new(),
            success: Style::new().bold(),
            warning: Style::new().underlined(),
            error: Style::new().bold().underlined(),
            star: Style::new().bold(),
            border: Style::new().dim(),
            focused_border: Style::new().bold(),
            selection: Style::new().add_modifier(Modifier::REVERSED),
            key_hint: Style::new().bold(),
            icons: &UNICODE,
            ascii: false,
        }
    }

    pub(super) fn resolve(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let mut theme = match lookup("AOC_THEME").as_deref() {
            Some("catppuccin") => Self::winter(),
            Some("terminal") => Self::terminal(),
            Some("mono") => Self::mono(),
            _ if lookup("NO_COLOR").is_some_and(|value| !value.is_empty()) => Self::mono(),
            _ if lookup("COLORTERM").is_some_and(|value| {
                value.eq_ignore_ascii_case("truecolor") || value.eq_ignore_ascii_case("24bit")
            }) || lookup("WT_SESSION").is_some() =>
            {
                Self::winter()
            }
            _ => Self::terminal(),
        };
        theme.ascii = match lookup("AOC_ICONS").as_deref() {
            Some("ascii") => true,
            Some("unicode") => false,
            _ => matches!(lookup("TERM").as_deref(), Some("dumb" | "linux")),
        };
        if theme.ascii {
            theme.icons = &ASCII;
        }
        theme
    }

    /// Busy spinner frame, derived from elapsed time so it needs no state.
    pub fn spinner(self, elapsed: Duration) -> &'static str {
        const UNICODE: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        const ASCII: [&str; 4] = ["|", "/", "-", "\\"];
        let frames: &[&str] = if self.ascii { &ASCII } else { &UNICODE };
        let index = elapsed.as_millis() / 100 % frames.len() as u128;
        frames[usize::try_from(index).unwrap_or_default()]
    }

    pub fn begin_frame(self, frame: &mut Frame<'_>) {
        let area = frame.area();
        frame.buffer_mut().set_style(area, self.base);
    }

    pub fn text(self) -> Style {
        Style {
            fg: self.base.fg,
            ..Style::new()
        }
    }

    pub fn is_ascii(self) -> bool {
        self.ascii
    }

    pub fn panel_border(self) -> border::Set<'static> {
        if self.ascii {
            border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            }
        } else {
            border::ROUNDED
        }
    }

    pub fn chrome(self, text: &'static str) -> Cow<'static, str> {
        if !self.ascii || text.is_ascii() {
            return Cow::Borrowed(text);
        }
        Cow::Owned(
            text.chars()
                .map(|ch| match ch {
                    '—' => '-',
                    '→' | '▶' | '›' => '>',
                    '←' => '<',
                    '↑' | '▲' => '^',
                    '↓' | '▼' => 'v',
                    '·' | '…' => '.',
                    '★' | '●' => '*',
                    '☆' | '○' => 'o',
                    '◆' | '◇' => '+',
                    '▥' | '■' => '#',
                    '↻' => '~',
                    '’' => '\'',
                    _ => ch,
                })
                .collect(),
        )
    }

    pub fn elapsed(self, elapsed: Duration) -> String {
        let text = format!("{elapsed:.2?}");
        if self.ascii {
            text.replace('µ', "u")
        } else {
            text
        }
    }

    pub fn ascii_plot(self, frame: &mut Frame<'_>, area: Rect) {
        if !self.ascii {
            return;
        }
        let buffer = frame.buffer_mut();
        for row in area.rows() {
            for column in row.columns() {
                let cell = &mut buffer[(column.x, row.y)];
                let symbol = match cell.symbol().chars().next() {
                    Some('─') => '-',
                    Some('│') => '|',
                    Some('└') => '+',
                    Some('▀'..='▟' | '\u{2800}'..='\u{28ff}') => '#',
                    _ => continue,
                };
                cell.set_char(symbol);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(env: &[(&str, &str)]) -> Theme {
        Theme::resolve(|key| {
            env.iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn explicit_palette_beats_environment_detection() {
        for (explicit, expected) in [
            ("catppuccin", Theme::winter()),
            ("terminal", Theme::terminal()),
            ("mono", Theme::mono()),
        ] {
            let actual = resolve(&[
                ("AOC_THEME", explicit),
                ("NO_COLOR", "1"),
                ("COLORTERM", "truecolor"),
            ]);
            assert_eq!(actual.base, expected.base);
            assert_eq!(actual.accent, expected.accent);
        }
    }

    #[test]
    fn palette_detection_uses_no_color_then_truecolor_then_terminal() {
        let mono = resolve(&[("NO_COLOR", "0"), ("WT_SESSION", "fixture")]);
        assert_eq!(mono.accent.fg, None);
        let terminal = resolve(&[("AOC_THEME", "unknown"), ("COLORTERM", "256color")]);
        assert_eq!(terminal.base.bg, None);
        assert_eq!(terminal.accent.fg, Some(Color::LightMagenta));
        for env in [
            [("COLORTERM", "truecolor"), ("NO_COLOR", "")],
            [("COLORTERM", "24bit"), ("NO_COLOR", "")],
            [("WT_SESSION", "fixture"), ("NO_COLOR", "")],
        ] {
            assert_eq!(resolve(&env).base, Theme::default().base);
        }
    }

    #[test]
    fn icon_override_beats_terminal_capability_hint() {
        assert!(
            resolve(&[("AOC_ICONS", "ascii"), ("TERM", "xterm")])
                .icons
                .identity
                .is_ascii()
        );
        assert!(
            !resolve(&[("AOC_ICONS", "unicode"), ("TERM", "dumb")])
                .icons
                .identity
                .is_ascii()
        );
        for term in ["dumb", "linux"] {
            assert!(resolve(&[("TERM", term)]).icons.identity.is_ascii());
        }
        assert!(!resolve(&[]).icons.identity.is_ascii());
    }
}
