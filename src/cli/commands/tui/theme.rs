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
    pub idle: &'static str,
    pub separator: &'static str,
    pub highlight: &'static str,
    pub progress_full: &'static str,
    pub progress_empty: &'static str,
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
    idle: "○",
    separator: " · ",
    highlight: "› ",
    progress_full: "━",
    progress_empty: "─",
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
    idle: "o",
    separator: " . ",
    highlight: "> ",
    progress_full: "=",
    progress_empty: "-",
    ellipsis: ".",
};

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub base: Style,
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
        Self::catppuccin()
    }
}

impl Theme {
    fn catppuccin() -> Self {
        Self {
            base: Style::new()
                .fg(Color::Rgb(205, 214, 244))
                .bg(Color::Rgb(30, 30, 46)),
            muted: Style::new().fg(Color::Rgb(166, 173, 200)),
            accent: Style::new().fg(Color::Rgb(203, 166, 247)).bold(),
            info: Style::new().fg(Color::Rgb(137, 180, 250)),
            success: Style::new().fg(Color::Rgb(166, 227, 161)),
            warning: Style::new().fg(Color::Rgb(250, 179, 135)),
            error: Style::new().fg(Color::Rgb(243, 139, 168)),
            star: Style::new().fg(Color::Rgb(249, 226, 145)),
            border: Style::new().fg(Color::Rgb(108, 112, 134)),
            focused_border: Style::new().fg(Color::Rgb(203, 166, 247)),
            selection: Style::new().bg(Color::Rgb(69, 71, 90)).bold(),
            key_hint: Style::new().fg(Color::Rgb(180, 190, 254)).bold(),
            icons: &UNICODE,
            ascii: false,
        }
    }

    fn terminal() -> Self {
        Self {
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
            Some("catppuccin") => Self::catppuccin(),
            Some("terminal") => Self::terminal(),
            Some("mono") => Self::mono(),
            _ if lookup("NO_COLOR").is_some_and(|value| !value.is_empty()) => Self::mono(),
            _ if lookup("COLORTERM").is_some_and(|value| {
                value.eq_ignore_ascii_case("truecolor") || value.eq_ignore_ascii_case("24bit")
            }) || lookup("WT_SESSION").is_some() =>
            {
                Self::catppuccin()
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
                    '→' => '>',
                    '←' => '<',
                    '↑' | '▲' => '^',
                    '↓' | '▼' => 'v',
                    '·' | '…' => '.',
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
            ("catppuccin", Theme::catppuccin()),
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
