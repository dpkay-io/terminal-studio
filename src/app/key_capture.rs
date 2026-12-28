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
    /// Another widget has the keyboard (`other_widget_focused`): a search,
    /// filter or rename field, or a button Tab moved it to.
    pub other_widget_focused: bool,
}

/// Whether the terminal takes this frame's navigation keys.
pub(super) fn terminal_takes_navigation_keys(owners: &KeyOwners) -> bool {
    let KeyOwners {
        editor_active,
        overlay_open,
        notes_focused,
        floating_layer_open,
        other_widget_focused,
    } = *owners;
    !(editor_active || overlay_open || notes_focused || floating_layer_open || other_widget_focused)
}

/// Whether `focused` (egui's keyboard focus) is a text box: one keeps its
/// state under its id.
pub(super) fn text_box_focused(ctx: &egui::Context, focused: Option<egui::Id>) -> bool {
    focused.is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some())
}

/// Whether a widget other than the active terminal (`terminal`) has egui's
/// keyboard focus (`focused`): a text box, or a button or row Tab moved it
/// to. Its keys are egui's, so Tab keeps moving on and Escape gives the
/// keyboard back; the terminal's key loop stands down for the same test.
pub(super) fn other_widget_focused(focused: Option<egui::Id>, terminal: Option<egui::Id>) -> bool {
    focused.is_some_and(|id| Some(id) != terminal)
}

/// Whether `event` is something typed (as opposed to the mouse, a dropped
/// file, …).
pub(super) fn is_typed(event: &egui::Event) -> bool {
    use egui::Event::*;
    matches!(event, Text(_) | Key { .. } | Ime(_) | Copy | Cut | Paste(_))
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

/// Whether `event` is the Escape key.
pub(super) fn is_escape(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key {
            key: egui::Key::Escape,
            ..
        }
    )
}

/// Moves the navigation key events from `events` into `taken`, in order.
/// While a tab or file is dragged (`dragging`) Escape stays: it ends the drag.
pub(super) fn take_navigation_keys(
    events: &mut Vec<egui::Event>,
    taken: &mut Vec<egui::Event>,
    dragging: bool,
) {
    events.retain(|event| {
        if dragging && is_escape(event) {
            return true;
        }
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
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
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

    fn press(key_pressed: egui::Key) -> egui::RawInput {
        egui::RawInput {
            events: vec![key(key_pressed)],
            ..Default::default()
        }
    }

    /// A frame of a search box and a button after it, as in the panels.
    fn search_box_and_button(
        ctx: &egui::Context,
        input: egui::RawInput,
        id: egui::Id,
        focus: bool,
    ) {
        let mut query = String::new();
        run_ui(ctx, input, |ui| {
            crate::app::ui::search_bar::search_bar_persistent(
                ui,
                &mut query,
                "\u{1f50d}",
                "Search files\u{2026}",
                id,
                focus,
            );
            let _ = ui.button("\u{2715}");
        });
    }

    #[test]
    fn tab_from_a_search_box_leaves_the_keys_with_egui_until_escape() {
        let ctx = egui::Context::default();
        let terminal = Some(egui::Id::unique("terminal"));
        let id = egui::Id::unique("dir_search_input");
        search_box_and_button(&ctx, egui::RawInput::default(), id, true);
        search_box_and_button(&ctx, egui::RawInput::default(), id, false);
        assert_eq!(ctx.memory(|m| m.focused()), Some(id));
        // The box keeps Tab, and egui moves the keyboard to the button.
        search_box_and_button(&ctx, press(egui::Key::Tab), id, false);
        let focused = ctx.memory(|m| m.focused());
        assert!(
            focused.is_some() && focused != Some(id),
            "Tab moved the keyboard on"
        );
        assert!(!text_box_focused(&ctx, focused), "a button is no text box");
        // The button holds the keyboard, so Escape must reach egui.
        assert!(other_widget_focused(focused, terminal));
        search_box_and_button(&ctx, press(egui::Key::Escape), id, false);
        let focused = ctx.memory(|m| m.focused());
        assert_eq!(focused, None, "Escape gave the keyboard up");
        assert!(
            !other_widget_focused(focused, terminal),
            "the terminal takes keys again"
        );
    }

    #[test]
    fn the_terminal_holding_the_keyboard_is_no_other_widget() {
        let terminal = Some(egui::Id::unique("terminal"));
        assert!(!other_widget_focused(terminal, terminal));
        assert!(!other_widget_focused(None, terminal));
        assert!(other_widget_focused(
            Some(egui::Id::unique("row")),
            terminal
        ));
        assert!(other_widget_focused(Some(egui::Id::unique("row")), None));
    }

    #[test]
    fn a_focused_text_box_keeps_the_navigation_keys() {
        let owners = KeyOwners {
            other_widget_focused: true,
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
        take_navigation_keys(&mut events, &mut taken, false);
        assert_eq!(taken, nav.iter().map(|&k| key(k)).collect::<Vec<_>>());
        assert_eq!(events, vec![key(A), egui::Event::Text("a".into())]);
    }

    #[test]
    fn escape_is_left_to_a_drag() {
        let mut events = vec![key(egui::Key::Escape), key(egui::Key::Tab)];
        let mut taken = Vec::new();
        take_navigation_keys(&mut events, &mut taken, true);
        assert_eq!(events, vec![key(egui::Key::Escape)]);
        assert_eq!(taken, vec![key(egui::Key::Tab)]);
        assert!(is_escape(&events[0]) && !is_escape(&taken[0]));
    }

    #[test]
    fn typing_is_keys_text_and_the_clipboard_but_not_the_pointer() {
        let typed = [
            key(egui::Key::Escape),
            egui::Event::Text("a".into()),
            egui::Event::Paste("b".into()),
            egui::Event::Copy,
            egui::Event::Cut,
        ];
        assert!(typed.iter().all(is_typed));
        assert!(!is_typed(&egui::Event::PointerMoved(egui::Pos2::ZERO)));
        assert!(!is_typed(&egui::Event::PointerGone));
    }
}
