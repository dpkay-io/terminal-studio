//! What a restored terminal shows while its shell is not running: why, and a
//! button to try again where that can help.

use crate::app::not_started::NotStarted;
use crate::theme;
use crate::ui_kit;

const TRY_AGAIN: &str = "Try Again";

/// Fills `ui` with the reason, in the middle. Returns whether to try again.
pub(super) fn show(ui: &mut egui::Ui, why: NotStarted) -> bool {
    let area = ui.max_rect();
    let mut again = false;
    ui.vertical_centered(|ui| {
        ui.add_space(area.height() / 3.0);
        ui.add(egui::Label::new(ui_kit::label(why.message())).wrap());
        if why.waits_for_the_user() {
            ui.add_space(theme::SP_5);
            again = ui_kit::action_button(ui, TRY_AGAIN, true, ui_kit::ActionButtonStyle::Primary)
                .clicked();
        }
    });
    again
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use std::cell::Cell;

    const SIZE: egui::Vec2 = egui::vec2(400.0, 300.0);

    /// Draws it with `events`; whether it asked to try again.
    fn draw(ctx: &egui::Context, why: NotStarted, events: Vec<egui::Event>) -> bool {
        let again = Cell::new(false);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        run_ui(ctx, input, |ui| again.set(again.get() | show(ui, why)));
        again.get()
    }

    /// Whether a click anywhere down the middle tries again.
    fn a_click_tries_again(why: NotStarted) -> bool {
        const STEP: usize = 8;
        (0..SIZE.y as usize).step_by(STEP).any(|y| {
            let ctx = egui::Context::default();
            let pos = egui::pos2(SIZE.x / 2.0, y as f32);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            draw(&ctx, why, vec![egui::Event::PointerMoved(pos)]);
            draw(&ctx, why, vec![button(true)]) | draw(&ctx, why, vec![button(false)])
        })
    }

    #[test]
    fn only_a_failed_one_has_the_button() {
        assert!(a_click_tries_again(NotStarted::Failed));
        assert!(!a_click_tries_again(NotStarted::Soon));
        assert!(!a_click_tries_again(NotStarted::TooMany));
        assert!(!a_click_tries_again(NotStarted::Stopped));
    }
}
