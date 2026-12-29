//! How far a mouse wheel or trackpad event scrolls a terminal (pure).

/// The smallest cell height a point delta is divided by.
const MIN_CELL_H: f32 = 1.0;

/// Lines to scroll for one wheel event, positive = up (into the history).
///
/// A trackpad (`Point`) moves the text with the fingers: one line per cell
/// height. "Lines per scroll tick" (`scroll_lines`, at least 1) is for wheel
/// notches (`Line`) only; multiplying trackpad deltas by it made the text
/// race ahead of the fingers. `Page` scrolls a screen per page.
pub(in crate::app) fn wheel_lines(
    delta_y: f32,
    unit: egui::MouseWheelUnit,
    cell_h: f32,
    visible_rows: f32,
    scroll_lines: u32,
) -> f32 {
    match unit {
        egui::MouseWheelUnit::Point => delta_y / cell_h.max(MIN_CELL_H),
        egui::MouseWheelUnit::Line => delta_y * scroll_lines.max(1) as f32,
        egui::MouseWheelUnit::Page => delta_y * visible_rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::MouseWheelUnit::{Line, Page, Point};

    const CELL_H: f32 = 17.0;
    const ROWS: f32 = 40.0;

    #[test]
    fn trackpad_points_scroll_one_to_one() {
        for scroll_lines in [1, 3, 20] {
            assert_eq!(
                wheel_lines(2.0 * CELL_H, Point, CELL_H, ROWS, scroll_lines),
                2.0
            );
            assert_eq!(
                wheel_lines(-CELL_H, Point, CELL_H, ROWS, scroll_lines),
                -1.0
            );
        }
    }

    #[test]
    fn wheel_notches_use_lines_per_tick() {
        assert_eq!(wheel_lines(1.0, Line, CELL_H, ROWS, 3), 3.0);
        assert_eq!(wheel_lines(-1.0, Line, CELL_H, ROWS, 3), -3.0);
        assert_eq!(wheel_lines(1.0, Line, CELL_H, ROWS, 0), 1.0);
    }

    #[test]
    fn page_scrolls_a_screen() {
        assert_eq!(wheel_lines(1.0, Page, CELL_H, ROWS, 3), ROWS);
    }

    #[test]
    fn a_zero_cell_height_never_divides_by_zero() {
        assert!(wheel_lines(10.0, Point, 0.0, ROWS, 3).is_finite());
    }
}
