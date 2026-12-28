//! Shortcuts a text box would delete text on, or type a character on.
//!
//! egui's text box deletes on some Ctrl chords whatever else is held:
//! Ctrl+Shift+W, which closes a tab, also deletes the word before the cursor.
//! Panels draw before the app reads its shortcuts, so the word was gone by
//! the time "Save changes?" came up. On Linux Alt+Shift+R, which shows the
//! file in the directory tree, also typed an "R" into it. These chords are
//! kept from the panels and given back once they are drawn: every shortcut
//! handler still sees them, the text boxes in the panels never do.
//!
//! That holds for a user's own shortcuts too: with Ctrl+W bound to an action,
//! Ctrl+W no longer deletes a word in a panel's text box, even in one where
//! the action itself doesn't run (a rename field).

use super::App;

impl App {
    /// Before the panels draw: take the shortcuts a text box would act on.
    pub(super) fn hold_text_changing_shortcuts(&mut self, ctx: &egui::Context) {
        self.held_text_changing_keys =
            ctx.input_mut(|i| self.shortcut_registry.take_text_changing(&mut i.events));
    }

    /// Before the app reads its shortcuts: give them back.
    pub(super) fn return_text_changing_shortcuts(&mut self, ctx: &egui::Context) {
        ctx.input_mut(|i| i.events.append(&mut self.held_text_changing_keys));
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use crate::egui_test_frames::run_ui;
    use crate::shortcuts::{AppAction, Shortcut, ShortcutRegistry};
    use egui::{Key, Modifiers};

    const TEXT: &str = "keep these words";
    const CTRL_SHIFT: Modifiers = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::NONE
    };

    fn press(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// The physical Control key on every platform, as egui's text box reads it.
    fn close_tab_registry() -> ShortcutRegistry {
        let close = Shortcut::key(Key::W).with_control().with_shift();
        ShortcutRegistry::for_tests(vec![(close, AppAction::CloseCurrentPane)])
    }

    /// The text left in a focused text box after `event`, and whether the
    /// app still finds its close shortcut once the box is drawn.
    fn after(event: egui::Event, hold: bool) -> (String, bool) {
        let ctx = egui::Context::default();
        let registry = close_tab_registry();
        let mut text = TEXT.to_owned();
        let mut closes = false;
        for events in [vec![], vec![event]] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = run_ui(&ctx, input, |ui| {
                let mut held = if hold {
                    ui.input_mut(|i| registry.take_text_changing(&mut i.events))
                } else {
                    Vec::new()
                };
                let mut output = egui::TextEdit::multiline(&mut text).show(ui);
                if !output.response.has_focus() {
                    output.response.request_focus();
                    let end = egui::text::CCursor::new(TEXT.chars().count());
                    output
                        .state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(end)));
                    output.state.store(ui.ctx(), output.response.id);
                }
                ui.input_mut(|i| i.events.append(&mut held));
                closes = ui
                    .input_mut(|i| registry.consume_where(i, AppAction::arranges_layout))
                    .is_some();
            });
        }
        (text, closes)
    }

    #[test]
    fn egui_deletes_a_word_on_the_close_shortcut_unless_it_is_held() {
        let (text, closes) = after(press(Key::W, CTRL_SHIFT), false);
        assert_eq!(text, "keep these ", "the bug this guards against");
        assert!(closes);
    }

    #[test]
    fn the_close_shortcut_deletes_nothing_and_still_closes() {
        let (text, closes) = after(press(Key::W, CTRL_SHIFT), true);
        assert_eq!(text, TEXT);
        assert!(closes);
    }

    #[test]
    fn a_text_box_keeps_the_deleting_keys_no_shortcut_uses() {
        let (text, closes) = after(press(Key::W, Modifiers::CTRL), true);
        assert_eq!(text, "keep these ");
        assert!(!closes);
    }
}
