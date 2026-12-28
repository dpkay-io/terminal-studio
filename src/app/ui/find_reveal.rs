//! Where find's matches are in a file, a note or a diff, and the scroll that
//! brings the one gone to into view: one rule for the three.

use std::ops::Range;

use crate::search::TextSearchMatch;

/// The rectangles, relative to `galley`, that `matches` (in order of their
/// lines) cover, each with its index. Lines are the galley's text's, so a
/// wrapped line has a rectangle on each of its rows.
pub(in crate::app) fn match_rects<'a>(
    galley: &'a egui::Galley,
    matches: &'a [TextSearchMatch],
) -> impl Iterator<Item = (usize, egui::Rect)> + 'a {
    let (mut line, mut column) = (0, 0);
    galley.rows.iter().flat_map(move |row| {
        let columns = column..column + row.glyphs.len();
        let of_line = line;
        if row.ends_with_newline {
            (line, column) = (line + 1, 0);
        } else {
            column = columns.end;
        }
        let first = matches.partition_point(|m| m.line < of_line);
        matches[first..]
            .iter()
            .enumerate()
            .take_while(move |(_, m)| m.line == of_line)
            .filter_map(move |(i, m)| Some((first + i, part_on_row(row, &columns, m)?)))
    })
}

/// What `found` covers of `row`, which holds `columns` of its line.
fn part_on_row(
    row: &egui::epaint::text::PlacedRow,
    columns: &Range<usize>,
    found: &TextSearchMatch,
) -> Option<egui::Rect> {
    let start = found.col_start.max(columns.start);
    let end = found.col_end.min(columns.end);
    if start >= end {
        return None;
    }
    let left = row.glyphs[start - columns.start].pos.x;
    let right = row.glyphs[end - 1 - columns.start].max_x();
    Some(egui::Rect::from_min_max(
        egui::pos2(row.pos.x + left, row.pos.y),
        egui::pos2(row.pos.x + right, row.pos.y + row.size.y),
    ))
}

/// Scrolls the scroll area around `ui` — one that is not `animated`: a step
/// taken while the view still slides would find a match in view that is on
/// its way out of it — so that what is at `y` (and `x`, on
/// screen) is in the middle, unless it is in view already, as a terminal's
/// find leaves a match on screen where it is. Above `covered_to` the find
/// bar hides what is there. A direction it is in view in stays put.
pub(in crate::app) fn scroll_into_view(
    ui: &egui::Ui,
    y: egui::Rangef,
    x: Option<egui::Rangef>,
    covered_to: f32,
) {
    let clip = ui.clip_rect();
    let seen =
        |range: egui::Rangef, view: egui::Rangef| view.min <= range.min && range.max <= view.max;
    let y_view = egui::Rangef::new(clip.min.y.max(covered_to), clip.max.y);
    let off_y = Some(y).filter(|&y| !seen(y, y_view));
    let off_x = x.filter(|&x| !seen(x, clip.x_range()));
    if off_y.is_none() && off_x.is_none() {
        return;
    }
    // The middle of the view asks for no movement.
    let target = egui::Rect::from_x_y_ranges(
        off_x.unwrap_or(clip.x_range()),
        off_y.unwrap_or(clip.y_range()),
    );
    ui.scroll_to_rect(target, Some(egui::Align::Center));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::search::TextSearchState;

    /// The rows (top to bottom) and match index of each rectangle of `query`
    /// in `text`, wrapped at `width`.
    fn found(text: &str, query: &str, width: f32) -> Vec<(usize, usize)> {
        let mut search = TextSearchState::new();
        search.query = query.to_owned();
        search.search(text);
        let mut found = Vec::new();
        let _ = run_ui(&egui::Context::default(), Default::default(), |ui| {
            let font = egui::FontId::monospace(12.0);
            let galley =
                ui.fonts_mut(|f| f.layout(text.to_owned(), font, egui::Color32::WHITE, width));
            found = match_rects(&galley, &search.matches)
                .map(|(i, rect)| {
                    let row = galley.rows.iter().position(|r| r.pos.y == rect.min.y);
                    (row.expect("on a row"), i)
                })
                .collect();
        });
        found
    }

    #[test]
    fn a_match_is_on_the_row_its_line_wrapped_to() {
        let text = "aaaa aaaa aaaa\nxx\n\nyy xx";
        let unwrapped = found(text, "xx", f32::INFINITY);
        assert_eq!(unwrapped, [(1, 0), (3, 1)]);
        // Five characters a row: the first line takes three.
        assert_eq!(found(text, "xx", 40.0), [(3, 0), (5, 1)]);
    }

    #[test]
    fn a_match_over_a_wrap_has_a_rectangle_on_each_row() {
        let rects = found(&"a".repeat(8), "aaaaaaaa", 40.0);
        assert!(
            rects.len() > 1 && rects.iter().all(|&(_, i)| i == 0),
            "{rects:?}"
        );
    }
}
