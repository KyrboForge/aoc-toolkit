use ratatui::{
    layout::Rect,
    text::{Line, Span},
};

use crate::application::{
    progress::{DayAvailability, ProgressDay, SolverRegistration, StarSnapshot, VerifiedStar},
    run::PartStatus,
};

use super::{components::grid_columns, picker::Picker, theme::Theme, work::Account};

const CELL_WIDTH: u16 = 8;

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

    fn marker(self, theme: Theme) -> Span<'static> {
        let (glyph, style) = match self {
            Self::Locked => (theme.icons.locked, theme.muted),
            Self::Available => (theme.icons.available, theme.info),
            Self::Registered => (theme.icons.registered, theme.accent),
            Self::Ran => (theme.icons.ran, theme.success),
            Self::Panicked => (theme.icons.panicked, theme.error),
        };
        Span::styled(glyph, style)
    }
}

pub(super) fn has_run(day: &ProgressDay) -> bool {
    day.part_one.is_some() || day.part_two.is_some()
}

pub(super) fn snapshot(picker: &Picker, year: usize) -> Option<&StarSnapshot> {
    match picker.account() {
        Some(Account::Known { stars, .. }) => stars.get(&year),
        _ => None,
    }
}

pub(super) fn verified(snapshot: Option<&StarSnapshot>, day: usize, part: u8) -> VerifiedStar {
    snapshot.map_or(VerifiedStar::Unknown, |stars| stars.star(day, part))
}

fn star_marker(star: VerifiedStar, theme: Theme) -> Span<'static> {
    let (icon, style) = match star {
        VerifiedStar::Earned => (theme.icons.earned, theme.star),
        VerifiedStar::Missing => (theme.icons.missing, theme.muted),
        VerifiedStar::Unknown => (theme.icons.unknown, theme.muted),
    };
    Span::styled(icon, style)
}

pub(super) fn markers(
    day: &ProgressDay,
    snapshot: Option<&StarSnapshot>,
    theme: Theme,
) -> [Span<'static>; 3] {
    [
        Local::for_day(day).marker(theme),
        star_marker(verified(snapshot, day.day, 1), theme),
        star_marker(verified(snapshot, day.day, 2), theme),
    ]
}

pub(super) fn grid(
    days: &[ProgressDay],
    snapshot: Option<&StarSnapshot>,
    theme: Theme,
    width: u16,
    selected: Option<usize>,
) -> Vec<Line<'static>> {
    days.chunks(columns(width, days.len()))
        .map(|row| {
            Line::from_iter(row.iter().flat_map(|day| {
                let [local, one, two] = markers(day, snapshot, theme);
                let mut cell = [
                    Span::styled(format!("{:02} ", day.day), theme.base),
                    local,
                    one,
                    two,
                ];
                if selected == Some(day.day) {
                    for span in &mut cell {
                        span.style = span.style.patch(theme.selection);
                    }
                }
                cell.into_iter().chain([Span::raw("  ")])
            }))
        })
        .collect()
}

/// Screen cells of day `index` in a grid drawn at `area`, without the trailing gap.
pub(super) fn cell(area: Rect, index: usize, columns: usize) -> Rect {
    let column = u16::try_from(index % columns).unwrap_or(u16::MAX);
    let row = u16::try_from(index / columns).unwrap_or(u16::MAX);
    Rect::new(
        area.x.saturating_add(column.saturating_mul(CELL_WIDTH)),
        area.y.saturating_add(row),
        CELL_WIDTH - 2,
        1,
    )
    .intersection(area)
}

pub(super) fn columns(width: u16, count: usize) -> usize {
    grid_columns(width, CELL_WIDTH, count)
}

pub(super) fn legend(theme: Theme) -> [Line<'static>; 2] {
    [
        Line::from(vec![
            Local::Locked.marker(theme),
            Span::raw(" Locked  "),
            Local::Available.marker(theme),
            Span::raw(" Open  "),
            Local::Registered.marker(theme),
            Span::raw(" Registered  "),
            Local::Ran.marker(theme),
            Span::raw(" Ran OK  "),
            Local::Panicked.marker(theme),
            Span::raw(" Panicked"),
        ]),
        Line::from(vec![
            star_marker(VerifiedStar::Earned, theme),
            Span::raw(" Earned  "),
            star_marker(VerifiedStar::Missing, theme),
            Span::raw(" Missing  "),
            star_marker(VerifiedStar::Unknown, theme),
            Span::raw(" Unknown  "),
            Span::styled(theme.chrome("· verified stars by part"), theme.muted),
        ]),
    ]
}
