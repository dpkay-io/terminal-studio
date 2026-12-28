//! Where a diff view is scrolled to: the start of a change, or what find
//! went to.

use super::ui::find_reveal::scroll_into_view;
use crate::search::TextSearchMatch;

/// What a diff view is asked to scroll to.
#[derive(Clone, Copy)]
pub(super) enum DiffScroll {
    /// The start of a change.
    Hunk(usize),
    /// What find went to, on a line of the file as it is now; above
    /// `covered_to` the find bar hides it.
    Match {
        found: TextSearchMatch,
        covered_to: f32,
    },
}

/// How far one line's row is from the next. A row is laid out sideways, so
/// it is never lower than a widget; the lines not drawn must count the same,
/// or every place below them is off.
pub(super) fn row_height(ui: &egui::Ui, line_h: f32) -> f32 {
    let spacing = ui.spacing();
    line_h.max(spacing.interact_size.y) + spacing.item_spacing.y
}

/// Scrolls to the match `found` on the row at `row_y`, and sideways to its
/// columns where `text` is given: where the line is drawn from, the line and
/// its font.
pub(super) fn scroll_to_match(
    ui: &egui::Ui,
    found: TextSearchMatch,
    row_y: egui::Rangef,
    covered_to: f32,
    text: Option<(f32, &str, &egui::FontId)>,
) {
    let x = text.map(|(left, line, font)| {
        let width = |columns: usize| {
            let before: String = line.chars().take(columns).collect();
            ui.fonts_mut(|f| f.layout_no_wrap(before, font.clone(), egui::Color32::WHITE))
                .size()
                .x
        };
        egui::Rangef::new(left + width(found.col_start), left + width(found.col_end))
    });
    scroll_into_view(ui, row_y, x, covered_to);
}
