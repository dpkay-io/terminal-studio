//! Which keys the terminal takes before egui sees them.
//!
//! egui reads Tab, the arrows and Escape to move the keyboard between widgets,
//! so while a terminal has the keyboard they are taken out of the raw input
//! (and sent to the shell). Anything else holding the keyboard keeps them: a
//! text box above all, whose cursor they move.

/// What else may hold the keyboard this frame.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct KeyOwners {
    /// The active pane is a file or note editor.
    pub editor_active: bool,
    /// A dialog, the terminal's find bar or another overlay is open.
    pub overlay_open: bool,
    /// The right panel's notes (text box or preview) have the keyboard.
    pub notes_focused: bool,
    /// A menu, dropdown or popup is open.
    pub floating_layer_open: bool,
    /// A text box has the keyboard: a search, filter or rename field.
    pub text_box_focused: bool,
}

/// Whether the terminal takes this frame's navigation keys.
pub(super) fn terminal_takes_navigation_keys(owners: &KeyOwners) -> bool {
    let KeyOwners {
        editor_active,
        overlay_open,
        notes_focused,
        floating_layer_open,
        text_box_focused,
    } = *owners;
    !(editor_active || overlay_open || notes_focused || floating_layer_open || text_box_focused)
}

/// Whether `focused` (egui's keyboard focus) is a text box: one keeps its
/// state under its id.
pub(super) fn text_box_focused(ctx: &egui::Context, focused: Option<egui::Id>) -> bool {
    focused.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some())
}

/// The keys egui would move the keyboard with.
fn is_navigation_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::Tab
            | egui::Key::ArrowUp
            | egui::Key::ArrowDown
            | egui::Key::ArrowLeft
            | egui::Key::ArrowRight
            | egui::Key::Escape
    )
}

/// Moves the navigation key events from `events` into `taken`, in order.
pub(super) fn take_navigation_keys(events: &mut Vec<egui::Event>, taken: &mut Vec<egui::Event>) {
    events.retain(|event| {
        if let egui::Event::Key { key, .. } = event {
            if is_navigation_key(*key) {
                taken.push(event.clone());
                return false;
            }
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Draws a search box (the right panel's Search files) that asks for the
    /// keyboard on the first frame only, then one more frame without the
    /// request, as the panel does once its flag is cleared.
    fn focused_search_box(ctx: &egui::Context, id: egui::Id) {
        let mut query = String::new();
        for request_focus in [true, false] {
            run_ui(ctx, egui::RawInput::default(), |ui| {
                crate::app::ui::search_bar::search_bar_persistent(
                    ui,
                    &mut query,
                    "\u{1f50d}",
                    "Search files\u{2026}",
                    id,
                    request_focus,
                );
            });
        }
    }

    #[test]
    fn a_focused_search_box_is_a_text_box_after_its_focus_request() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("dir_search_input");
        focused_search_box(&ctx, id);
        let focused = ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(id));
        assert!(text_box_focused(&ctx, focused));
    }

    #[test]
    fn a_focused_widget_that_is_not_a_text_box_is_not_one() {
        let ctx = egui::Context::default();
        let terminal = egui::Id::unique("terminal");
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            ui.memory_mut(|m| m.request_focus(terminal));
        });
        assert!(!text_box_focused(&ctx, Some(terminal)));
        assert!(!text_box_focused(&ctx, None));
    }

    #[test]
    fn a_focused_text_box_keeps_the_navigation_keys() {
        let owners = KeyOwners {
            text_box_focused: true,
            ..KeyOwners::default()
        };
        assert!(!terminal_takes_navigation_keys(&owners));
    }

    #[test]
    fn with_nothing_else_holding_the_keyboard_the_terminal_takes_them() {
        assert!(terminal_takes_navigation_keys(&KeyOwners::default()));
        for owners in [
            KeyOwners {
                editor_active: true,
                ..KeyOwners::default()
            },
            KeyOwners {
                overlay_open: true,
                ..KeyOwners::default()
            },
            KeyOwners {
                notes_focused: true,
                ..KeyOwners::default()
            },
            KeyOwners {
                floating_layer_open: true,
                ..KeyOwners::default()
            },
        ] {
            assert!(!terminal_takes_navigation_keys(&owners));
        }
    }

    #[test]
    fn only_navigation_keys_are_taken() {
        use egui::Key::*;
        let nav = [Tab, ArrowUp, ArrowDown, ArrowLeft, ArrowRight, Escape];
        let mut events: Vec<egui::Event> = nav.iter().map(|&k| key(k)).collect();
        events.push(key(A));
        events.push(egui::Event::Text("a".into()));
        let mut taken = Vec::new();
        take_navigation_keys(&mut events, &mut taken);
        assert_eq!(taken, nav.iter().map(|&k| key(k)).collect::<Vec<_>>());
        assert_eq!(events, vec![key(A), egui::Event::Text("a".into())]);
    }
}
