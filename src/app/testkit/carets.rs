//! The blinking cursors: the terminal's and that of egui's text boxes. A
//! step is recorded while they are shown, or a change to them would show in
//! some steps only.

use egui::epaint::ClippedShape;
use egui::text_edit::TextEditState;
use egui::{Color32, Rect, Shape, Stroke};

/// How the cursor of the text box with the keyboard is drawn, if one has it.
/// Only while its window is being drawn.
pub(super) fn text_box_cursor(ctx: &egui::Context) -> Option<Stroke> {
    let focused = ctx.memory(|memory| memory.focused())?;
    TextEditState::load(ctx, focused)?;
    let window_has_keyboard = ctx.input(|input| input.focused);
    window_has_keyboard.then(|| ctx.global_style().visuals.text_cursor.stroke)
}

/// Where a text box's cursor is drawn.
pub(super) fn find(shapes: &[ClippedShape], cursor: Stroke) -> Option<Rect> {
    shapes.iter().find_map(|clipped| match &clipped.shape {
        Shape::LineSegment { points, stroke } if *stroke == cursor => {
            let place = Rect::from_two_pos(points[0], points[1]);
            clipped.clip_rect.intersects(place).then_some(place)
        }
        _ => None,
    })
}

/// Where a box of this colour is drawn: the terminal's cursor has one that
/// nothing else has.
pub(super) fn find_box(shapes: &[ClippedShape], color: Color32) -> Option<Rect> {
    shapes.iter().find_map(|clipped| match &clipped.shape {
        Shape::Rect(shape) if shape.fill == color => {
            let shown = clipped.clip_rect.intersect(shape.rect);
            shown.is_positive().then_some(shape.rect)
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use std::time::Duration;

    /// A text box with the keyboard, this long after its last key.
    fn draw(ctx: &egui::Context, at: Duration, focused: bool) -> Option<Option<Rect>> {
        let input = egui::RawInput {
            time: Some(at.as_secs_f64()),
            focused,
            ..Default::default()
        };
        let mut cursor = None;
        let output = run_ui(ctx, input, |ui| {
            let mut text = "typed".to_owned();
            ui.text_edit_singleline(&mut text).request_focus();
            cursor = text_box_cursor(ui.ctx());
        });
        cursor.map(|cursor| find(&output.shapes, cursor))
    }

    #[test]
    fn a_text_boxs_cursor_is_found_while_it_is_shown() {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            draw(&ctx, Duration::ZERO, true);
        }
        let shown = draw(&ctx, Duration::from_millis(400), true);
        assert!(matches!(shown, Some(Some(_))), "{shown:?}");
        let hidden = draw(&ctx, Duration::from_millis(600), true);
        assert_eq!(hidden, Some(None));
        // No keyboard, no cursor to wait for.
        assert_eq!(draw(&ctx, Duration::from_millis(400), false), None);
    }
}
