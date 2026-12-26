//! What a restored terminal shows while its shell is not running: why, and a
//! button to try again where that can help.

use crate::app::not_started::NotStarted;
use crate::theme;
use crate::ui_kit;

const TRY_AGAIN: &str = "Try Again";
/// Pressing it does the same as the button: Tab reaches a pane's content
/// only after every button before it.
const TRY_AGAIN_KEY: egui::Key = egui::Key::Enter;
const TRY_AGAIN_KEY_HINT: &str = "or press Enter";

/// Fills `ui` with why the tab is not running, a third of the way down, and
/// scrolls where that has no room. Returns whether to try again: by the
/// button, or by its key when the tab `has_keys`.
pub(super) fn show(ui: &mut egui::Ui, why: NotStarted, keeps_output: bool, has_keys: bool) -> bool {
    let offers_retry = why.waits_for_the_user();
    let height = ui.available_height();
    let message = ui_kit::label(why.message(keeps_output));
    let wrapped = egui::WidgetText::from(message.clone()).into_galley(
        ui,
        Some(egui::TextWrapMode::Wrap),
        ui.available_width(),
        egui::TextStyle::Body,
    );
    let mut needed = wrapped.size().y;
    if offers_retry {
        needed += theme::SP_5 + ui.spacing().interact_size.y + theme::SP_2 + theme::FONT_UI_MD;
    }

    let mut again = false;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        // Else it takes 64 points at least, over what is below a small split.
        .min_scrolled_height(0.0)
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(((height - needed) / 3.0).max(0.0));
                ui.add(egui::Label::new(message).wrap());
                if offers_retry {
                    ui.add_space(theme::SP_5);
                    let style = ui_kit::ActionButtonStyle::Primary;
                    again = ui_kit::action_button(ui, TRY_AGAIN, true, style).clicked();
                    if has_keys {
                        ui.add_space(theme::SP_2);
                        ui.label(ui_kit::label_secondary(TRY_AGAIN_KEY_HINT));
                    }
                }
            });
        });
    again || (offers_retry && has_keys && ui.input(|i| i.events.iter().any(is_try_again_key)))
}

/// Whether `event` is a fresh press: held down, the key would try again and
/// again, and go on into the shell once that runs.
fn is_try_again_key(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key {
            key: TRY_AGAIN_KEY,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use std::cell::Cell;

    const ROOMY: egui::Vec2 = egui::vec2(400.0, 300.0);
    /// About the smallest a split can be dragged to.
    const TINY: egui::Vec2 = egui::vec2(90.0, 55.0);
    const EVERY: [NotStarted; 4] = [
        NotStarted::Failed,
        NotStarted::Soon,
        NotStarted::TooMany,
        NotStarted::Stopped,
    ];

    /// Draws it in the top left `size` of a larger window, with `events`.
    /// Whether it asked to try again.
    fn draw(
        ctx: &egui::Context,
        why: NotStarted,
        size: egui::Vec2,
        has_keys: bool,
        events: Vec<egui::Event>,
    ) -> bool {
        draw_shapes(ctx, why, size, has_keys, events).0
    }

    /// [`draw`], and where it painted.
    fn draw_shapes(
        ctx: &egui::Context,
        why: NotStarted,
        size: egui::Vec2,
        has_keys: bool,
        events: Vec<egui::Event>,
    ) -> (bool, Vec<egui::Rect>) {
        let again = Cell::new(false);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, ROOMY * 2.0)),
            events,
            ..Default::default()
        };
        let output = run_ui(ctx, input, |ui| {
            let pane = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(pane), |ui| {
                again.set(again.get() | show(ui, why, true, has_keys));
            });
        });
        let painted = output
            .shapes
            .iter()
            .map(|s| s.shape.visual_bounding_rect().intersect(s.clip_rect))
            .filter(|rect| rect.is_positive())
            .collect();
        (again.get(), painted)
    }

    /// The heights at which a click in the middle of the pane, or below it,
    /// tries again.
    fn clicks_that_try_again(why: NotStarted, size: egui::Vec2) -> Vec<usize> {
        const STEP: usize = 6;
        let tries_again = |y: &usize| {
            let ctx = egui::Context::default();
            let pos = egui::pos2(size.x / 2.0, *y as f32);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let mut again = false;
            for event in [egui::Event::PointerMoved(pos), button(true), button(false)] {
                again |= draw(&ctx, why, size, false, vec![event]);
            }
            again
        };
        let window = 2 * ROOMY.y as usize;
        (0..window).step_by(STEP).filter(tries_again).collect()
    }

    #[test]
    fn only_a_failed_one_has_the_button() {
        for why in EVERY {
            let has_it = !clicks_that_try_again(why, ROOMY).is_empty();
            assert_eq!(has_it, why == NotStarted::Failed, "{why:?}");
        }
    }

    #[test]
    fn nothing_of_it_is_outside_a_tiny_split() {
        let ctx = egui::Context::default();
        let pos = (TINY / 2.0).to_pos2();
        let scroll = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -500.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        };
        let mut events = vec![egui::Event::PointerMoved(pos), scroll];
        for frame in 0..30 {
            let events = std::mem::take(&mut events);
            let (_, painted) = draw_shapes(&ctx, NotStarted::Failed, TINY, true, events);
            assert!(!painted.is_empty(), "frame {frame}");
            for rect in painted {
                assert!(rect.max.y <= TINY.y + 0.5, "frame {frame}: {rect:?}");
            }
        }
    }

    #[test]
    fn enter_tries_a_failed_one_again_when_the_tab_has_the_keys() {
        let enter = |repeat| {
            vec![egui::Event::Key {
                key: TRY_AGAIN_KEY,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: egui::Modifiers::NONE,
            }]
        };
        for why in EVERY {
            let ctx = egui::Context::default();
            let again = draw(&ctx, why, ROOMY, true, enter(false));
            assert_eq!(again, why == NotStarted::Failed, "{why:?}");
            assert!(!draw(&ctx, why, ROOMY, false, enter(false)), "{why:?}");
            assert!(!draw(&ctx, why, ROOMY, true, enter(true)), "held: {why:?}");
        }
    }
}
