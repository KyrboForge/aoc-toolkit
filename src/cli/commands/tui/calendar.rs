use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};

use crate::application::{
    progress::{DayAvailability, ProgressDay, SolverRegistration, StarSnapshot, VerifiedStar},
    run::PartStatus,
};

use super::{
    components::day_tile,
    mouse::Hit,
    picker::{DEMO_YEAR, Picker, Puzzle},
    theme::Theme,
    work::Account,
};

pub(super) fn has_run(day: &ProgressDay) -> bool {
    day.part_one.is_some() || day.part_two.is_some()
}

pub(super) fn snapshot(picker: &Picker, year: usize) -> Option<&StarSnapshot> {
    if picker.demo {
        return picker.demo_stars.as_ref().filter(|_| year == DEMO_YEAR);
    }
    match picker.account() {
        Some(Account::Known { stars, .. }) => stars.get(&year),
        _ => None,
    }
}

pub(super) fn input_cache(picker: &Picker, puzzle: Puzzle) -> Option<bool> {
    match picker.account() {
        Some(Account::Known { inputs, .. }) => inputs.get(&puzzle).copied(),
        _ => None,
    }
}

pub(super) fn verified(snapshot: Option<&StarSnapshot>, day: usize, part: u8) -> VerifiedStar {
    snapshot.map_or(VerifiedStar::Unknown, |stars| stars.star(day, part))
}

fn star_marker(star: VerifiedStar, theme: Theme) -> Span<'static> {
    let (icon, style) = match star {
        VerifiedStar::Earned => (theme.icons.earned, theme.star),
        VerifiedStar::Missing => (theme.icons.missing, theme.surfaces.dim),
        VerifiedStar::Unknown => (theme.icons.unknown, theme.muted),
    };
    Span::styled(icon, style)
}

pub(super) fn star_markers(
    day: usize,
    snapshot: Option<&StarSnapshot>,
    theme: Theme,
) -> [Span<'static>; 2] {
    [1, 2].map(|part| star_marker(verified(snapshot, day, part), theme))
}

#[derive(Clone, Copy)]
enum Local {
    Locked,
    Available,
    Registered,
    Ran,
    Panicked,
}

impl Local {
    fn for_day(day: &ProgressDay) -> Self {
        if day.availability == DayAvailability::Locked {
            Self::Locked
        } else if [day.part_one, day.part_two].contains(&Some(PartStatus::Panicked)) {
            Self::Panicked
        } else if has_run(day) {
            Self::Ran
        } else if day.registration == SolverRegistration::Registered {
            Self::Registered
        } else {
            Self::Available
        }
    }

    fn tile(self, theme: Theme) -> (Span<'static>, &'static str, Style) {
        let (glyph, name, tone, fill) = match self {
            Self::Locked => (
                theme.icons.locked,
                "Locked",
                theme.surfaces.dim,
                theme.surfaces.shell,
            ),
            Self::Available => (
                theme.icons.available,
                "Open",
                theme.info,
                theme.surfaces.inset,
            ),
            Self::Registered => (
                theme.icons.registered,
                "Ready",
                theme.accent,
                theme.surfaces.elevated,
            ),
            Self::Ran => (
                theme.icons.ran,
                "Run",
                theme.success,
                theme.surfaces.success_fill,
            ),
            Self::Panicked => (
                theme.icons.panicked,
                "Panic",
                theme.error,
                theme.surfaces.error_fill,
            ),
        };
        (Span::styled(glyph, tone), name, fill)
    }
}

fn columns(width: u16, count: usize, tile_height: u16) -> usize {
    let (minimum, maximum) = match tile_height {
        3 if count <= 12 => (8, 6),
        _ => (7, 10),
    };
    usize::from(width / minimum).clamp(1, count.clamp(1, maximum))
}

pub(super) fn height(width: u16, count: usize, tile_height: u16) -> u16 {
    let rows = count.div_ceil(columns(width, count, tile_height));
    let rows = u16::try_from(rows).unwrap_or_default();
    let gap = u16::from(tile_height == 3);
    (tile_height + gap) * rows - gap.min(rows)
}

pub(super) fn draw(frame: &mut Frame<'_>, picker: &Picker, area: Rect, tile_height: u16) {
    if area.is_empty() || picker.days.is_empty() {
        return;
    }
    let theme = picker.theme;
    let snapshot = snapshot(picker, picker.year);
    let columns = columns(area.width, picker.days.len(), tile_height);
    picker.calendar_columns.set(columns);
    let cell_width = area.width / u16::try_from(columns).unwrap_or(1);
    let gap = u16::from(tile_height == 3);
    let pitch = tile_height + gap;
    let visible_rows = ((area.height + gap) / pitch).max(1);
    let selected = picker.day.selected();
    let first_row =
        (selected.unwrap_or_default() / columns + 1).saturating_sub(usize::from(visible_rows));
    let first_index = first_row * columns;
    let count = usize::from(visible_rows) * columns;

    for (offset, day) in picker.days.iter().skip(first_index).take(count).enumerate() {
        let column = u16::try_from(offset % columns).unwrap_or_default();
        let row = u16::try_from(offset / columns).unwrap_or_default();
        let tile = Rect::new(
            area.x + column * cell_width,
            area.y + row * pitch,
            cell_width.saturating_sub(1).max(1),
            tile_height,
        )
        .intersection(area);
        let is_selected = selected == Some(first_index + offset);
        let (local, label, surface) = Local::for_day(day).tile(theme);
        let style = if is_selected {
            theme.selection
        } else {
            surface
        };
        let number = Span::styled(
            format!(
                "{}{:02}",
                if is_selected {
                    theme.icons.highlight.trim_end()
                } else {
                    ""
                },
                day.day
            ),
            if is_selected {
                theme.accent
            } else if day.availability == DayAvailability::Locked {
                theme.surfaces.dim.bold()
            } else {
                theme.text().bold()
            },
        );
        let stars = star_markers(day.day, snapshot, theme);
        let lines = match tile_height {
            1 => vec![Line::from_iter([number, local].into_iter().chain(stars))],
            2 => vec![
                Line::from(number),
                Line::from_iter([local].into_iter().chain(stars)),
            ],
            _ => {
                let tone = local.style;
                let local = if usize::from(tile.width) >= local.width() + label.len() + 3 {
                    Line::from(vec![local, Span::styled(format!(" {label}"), tone)])
                } else {
                    Line::from(local)
                };
                vec![Line::from(number), Line::from_iter(stars), local]
            }
        };
        day_tile(frame, tile, style, lines);
        picker.mouse.region(tile, Hit::Day(first_index + offset));
    }
}

pub(super) fn legend(theme: Theme, width: u16) -> Line<'static> {
    if width < 68 {
        return Line::from_iter([
            Local::Locked.tile(theme).0,
            Span::raw(" Lock "),
            Local::Available.tile(theme).0,
            Span::raw(" Open "),
            Local::Registered.tile(theme).0,
            Span::raw(" Ready "),
            Local::Ran.tile(theme).0,
            Span::raw(" Run "),
            Local::Panicked.tile(theme).0,
            Span::raw(" Panic"),
        ])
        .style(theme.muted);
    }
    Line::from_iter([
        star_marker(VerifiedStar::Earned, theme),
        Span::raw(" Verified "),
        star_marker(VerifiedStar::Missing, theme),
        Span::raw(" Missing "),
        star_marker(VerifiedStar::Unknown, theme),
        Span::raw(" Unknown "),
        Local::Locked.tile(theme).0,
        Span::raw(" Locked "),
        Local::Available.tile(theme).0,
        Span::raw(" Open "),
        Local::Registered.tile(theme).0,
        Span::raw(" Ready "),
        Local::Ran.tile(theme).0,
        Span::raw(" Run "),
        Local::Panicked.tile(theme).0,
        Span::raw(" Panic"),
    ])
    .style(theme.muted)
}
