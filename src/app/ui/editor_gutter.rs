//! The file editor's line numbers, each beside the row its line starts on:
//! a wrapped line takes several rows.

/// Room between a number and the gutter's right edge.
const NUMBER_PAD: f32 = 4.0;

/// The number of each line of `galley`'s text, with its first row.
fn lines_of(
    galley: &egui::Galley,
) -> impl Iterator<Item = (usize, &egui::epaint::text::PlacedRow)> {
    let mut starts_line = true;
    galley
        .rows
        .iter()
        .filter(move |row| std::mem::replace(&mut starts_line, row.ends_with_newline))
        .enumerate()
        .map(|(index, row)| (index + 1, row))
}

/// Paints the numbers in view of the text laid out as `galley` at
/// `galley_pos`, right-aligned at `right`.
pub(in crate::app) fn paint_line_numbers(
    ui: &egui::Ui,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    right: f32,
    font: &egui::FontId,
    color: egui::Color32,
) {
    let view = ui.clip_rect().y_range();
    for (number, row) in lines_of(galley) {
        let row_y = row.rect().y_range();
        let y = galley_pos.y + row_y.center();
        if galley_pos.y + row_y.max < view.min {
            continue;
        }
        if galley_pos.y + row_y.min > view.max {
            break;
        }
        ui.painter().text(
            egui::pos2(right - NUMBER_PAD, y),
            egui::Align2::RIGHT_CENTER,
            number,
            font.clone(),
            color,
        );
    }
}
