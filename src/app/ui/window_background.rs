//! The background of a window: the panels draw none of their own, and
//! eframe's is black in every theme.

/// Fills the whole window `ui` is the root of, before anything else is drawn.
pub(in crate::app) fn show_window_background(ui: &egui::Ui) {
    let window = ui.ctx().content_rect();
    let colour = crate::theme::active().bg_panel_fill;
    ui.painter().rect_filled(window, 0.0, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_the_window_has_the_themes_background() {
        let ctx = egui::Context::default();
        let size = egui::vec2(640.0, 480.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let drawn = crate::egui_test_frames::run_ui(&ctx, input, |ui| show_window_background(ui));
        let egui::Shape::Rect(rect) = &drawn.shapes[0].shape else {
            panic!("a filled window");
        };
        assert_eq!(rect.rect.size(), size);
        assert_eq!(rect.fill, crate::theme::active().bg_panel_fill);
    }
}
