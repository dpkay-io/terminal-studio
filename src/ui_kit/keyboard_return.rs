//! The keyboard goes back to the text box it was in once the last overlay
//! over it is closed.

use super::overlay_keys::any_overlay_drawn;

#[derive(Clone, Copy)]
struct Before {
    widget: egui::Id,
    /// What the window was at while the overlay was open; None until the
    /// first frame of it ends.
    place: Option<egui::Id>,
}

fn slot(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique("keyboard_before_overlays").with(ctx.viewport_id())
}

/// An overlay takes the keyboard from `widget`. The first of those open over
/// each other counts.
pub(super) fn remember_keyboard_before(ctx: &egui::Context, widget: egui::Id) {
    let before = Before {
        widget,
        place: None,
    };
    // Asked for first: `data_mut` holds the lock `slot` needs.
    let slot = slot(ctx);
    ctx.data_mut(|data| data.get_temp_mut_or_insert_with(slot, || before).widget);
}

/// Last in each frame of a window. `place` is what the user is at (the active
/// tab, and since when): when an overlay led somewhere else, the keyboard is
/// needed there. The active tab's own widgets, `of_tab`, take the keyboard
/// whenever nothing else has it.
pub fn give_keyboard_back(ctx: &egui::Context, place: egui::Id, of_tab: &[Option<egui::Id>]) {
    let slot = slot(ctx);
    let Some(before) = ctx.data(|data| data.get_temp::<Before>(slot)) else {
        return;
    };
    if any_overlay_drawn(ctx) {
        if before.place.is_none() {
            let place = Some(place);
            ctx.data_mut(|data| data.insert_temp(slot, Before { place, ..before }));
        }
        return;
    }
    ctx.data_mut(|data| data.remove::<Before>(slot));
    let is_drawn = |id: &egui::Id| ctx.viewport(|v| v.this_pass.used_ids.contains_key(id));
    let focused = ctx.memory(|m| m.focused()).filter(is_drawn);
    let is_free = focused.is_none() || of_tab.contains(&focused);
    if is_free && before.place == Some(place) && is_drawn(&before.widget) {
        ctx.memory_mut(|m| m.request_focus(before.widget));
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_ui};
    use crate::ui_kit::{overlay, OverlayPlace};

    /// A window with two text boxes; dialogs with a text box over them.
    struct Window {
        ctx: egui::Context,
        boxes: [egui::Id; 2],
        inside: Vec<egui::Id>,
        place: &'static str,
        terminal: Option<egui::Id>,
    }

    impl Window {
        /// With the keyboard in its first box.
        fn new() -> Self {
            let mut window = Self {
                ctx: egui::Context::default(),
                boxes: [egui::Id::NULL; 2],
                inside: Vec::new(),
                place: "a tab",
                terminal: None,
            };
            window.rest(&[]);
            window.focus(window.boxes[0]);
            window.rest(&[]);
            window
        }

        #[expect(
            clippy::disallowed_methods,
            reason = "plain boxes to move the keyboard between"
        )]
        fn frame(&mut self, input: egui::RawInput, dialogs: &[&str]) {
            self.inside.clear();
            let ctx = self.ctx.clone();
            run_ui(&ctx, input, |ui| {
                self.boxes = [0, 1].map(|_| ui.text_edit_singleline(&mut String::new()).id);
                for dialog in dialogs {
                    let id = egui::Id::unique(dialog);
                    overlay(ui.ctx(), id, OverlayPlace::Center, true, |ui, _| {
                        let text_box = ui.text_edit_singleline(&mut String::new());
                        self.inside.push(text_box.id);
                    });
                }
                give_keyboard_back(ui.ctx(), egui::Id::unique(self.place), &[self.terminal]);
            });
        }

        fn rest(&mut self, dialogs: &[&str]) {
            for _ in 0..3 {
                self.frame(Default::default(), dialogs);
            }
        }

        fn focus(&self, widget: egui::Id) {
            self.ctx.memory_mut(|m| m.request_focus(widget));
        }

        fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }
    }

    /// The bug: after a dialog was cancelled, what was typed next went to
    /// the terminal, not into the text box it was typed in before.
    #[test]
    fn the_text_box_behind_has_the_keyboard_again_once_all_are_closed() {
        let mut window = Window::new();
        window.rest(&["settings"]);
        assert_eq!(window.focused(), None);
        window.focus(window.inside[0]);
        window.rest(&["settings", "palette"]);
        window.focus(window.inside[1]);
        window.rest(&["settings", "palette"]);
        let in_settings = window.inside[0];
        window.rest(&["settings"]);
        assert_eq!(window.focused(), Some(in_settings));
        window.rest(&[]);
        assert_eq!(window.focused(), Some(window.boxes[0]));
    }

    #[test]
    fn escape_gives_it_back_too() {
        let mut window = Window::new();
        window.rest(&["settings"]);
        let escape = egui::RawInput {
            events: vec![key_pressed(egui::Key::Escape)],
            ..Default::default()
        };
        window.frame(escape, &["settings"]);
        window.rest(&[]);
        assert_eq!(window.focused(), Some(window.boxes[0]));
    }

    /// The quick switcher's first Escape empties its search.
    #[test]
    fn an_escape_that_closes_nothing_keeps_it_inside() {
        let mut window = Window::new();
        window.rest(&["switcher"]);
        let search = window.inside[0];
        window.focus(search);
        window.rest(&["switcher"]);
        for closes in [false, true] {
            let escape = egui::RawInput {
                events: vec![key_pressed(egui::Key::Escape)],
                ..Default::default()
            };
            window.frame(escape, &["switcher"]);
            assert_ne!(window.focused(), Some(window.boxes[0]));
            if !closes {
                window.rest(&["switcher"]);
                assert_eq!(window.focused(), Some(search));
            }
        }
        window.rest(&[]);
        assert_eq!(window.focused(), Some(window.boxes[0]));
    }

    #[test]
    fn the_terminal_taking_it_meanwhile_gives_it_up() {
        let mut window = Window::new();
        window.terminal = Some(window.boxes[1]);
        window.rest(&["settings"]);
        window.focus(window.boxes[1]);
        window.rest(&[]);
        assert_eq!(window.focused(), Some(window.boxes[0]));
    }

    #[test]
    fn it_stays_where_the_dialog_led() {
        // To another tab.
        let mut window = Window::new();
        window.rest(&["palette"]);
        window.place = "another tab";
        window.rest(&[]);
        assert_eq!(window.focused(), None);

        // To another text box.
        let mut window = Window::new();
        window.rest(&["palette"]);
        window.frame(Default::default(), &[]);
        window.focus(window.boxes[1]);
        window.rest(&[]);
        assert_eq!(window.focused(), Some(window.boxes[1]));
    }
}
