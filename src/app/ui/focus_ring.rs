//! The ring around the button, menu entry or box that Tab or an arrow key
//! moved the keyboard to: what Space and Enter press.

use crate::theme;

const RING_WIDTH: f32 = 1.5;

/// Draws it, last in a window's frame. A text box shows its cursor and the
/// terminal (`terminal`) its own; what is only read (a note's preview) has
/// the keyboard for its shortcuts.
pub(in crate::app) fn show_focus_ring(ctx: &egui::Context, terminal: Option<egui::Id>) {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return;
    };
    if Some(focused) == terminal || crate::app::key_capture::text_box_focused(ctx, Some(focused)) {
        return;
    }
    let drawn = ctx.viewport(|v| v.this_pass.used_ids.contains_key(&focused));
    let Some(widget) = ctx.read_response(focused).filter(|_| drawn) else {
        return;
    };
    if !widget.sense.interactive() {
        return;
    }
    // Only what can be seen of it, in a list scrolled part of the way.
    let seen = widget.interact_rect.expand(RING_WIDTH);
    let painter = ctx.layer_painter(widget.layer_id).with_clip_rect(seen);
    painter.rect_stroke(
        widget.rect,
        theme::R_SM,
        egui::Stroke::new(RING_WIDTH, theme::active().accent),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// The rings drawn with `draw`'s widget focused.
    fn rings(terminal: bool, draw: impl Fn(&mut egui::Ui) -> egui::Response) -> usize {
        let ctx = egui::Context::default();
        let mut id = None;
        let mut frame = || {
            run_ui(&ctx, egui::RawInput::default(), |ui| {
                let widget = draw(ui);
                widget.request_focus();
                id = Some(widget.id);
                show_focus_ring(ui.ctx(), id.filter(|_| terminal));
            })
        };
        frame();
        let is_ring = |clipped: &&egui::epaint::ClippedShape| {
            matches!(&clipped.shape, egui::Shape::Rect(rect)
                if rect.stroke.width == RING_WIDTH && rect.stroke.color == theme::active().accent)
        };
        frame().shapes.iter().filter(is_ring).count()
    }

    #[test]
    fn only_a_focused_control_has_a_ring() {
        let button = |ui: &mut egui::Ui| ui.button("Cancel");
        assert_eq!(rings(false, button), 1);
        assert_eq!(rings(true, button), 0);
        let text_box = |ui: &mut egui::Ui| ui.text_edit_singleline(&mut String::new());
        assert_eq!(rings(false, text_box), 0);
        let read_only = |ui: &mut egui::Ui| {
            let sense = egui::Sense::focusable_noninteractive();
            ui.allocate_response(egui::vec2(50.0, 50.0), sense)
        };
        assert_eq!(rings(false, read_only), 0);
    }
}
