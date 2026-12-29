//! A key pressed while the terminals have the keyboard: a shortcut of the
//! app, a move between splits, or the terminal's.

use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::{input, key_capture, App};

impl App {
    pub(super) fn terminal_key(
        &mut self,
        ctx: &egui::Context,
        session: Option<u32>,
        key: egui::Key,
        modifiers: &egui::Modifiers,
        layout: &mut LayoutRequests,
    ) {
        match self.shortcut_registry.match_event(&key, modifiers) {
            Some(action) if action.arranges_layout() => {
                self.apply_layout_shortcut(action, layout);
            }
            // Also a global one, when its chord is a key held back from egui
            // (`raw_input_hook`).
            Some(action) => self.run_action(action, ctx),
            None => {
                // With no split that way the arrow is the terminal's.
                let moved = key_capture::split_direction(key, *modifiers)
                    .is_some_and(|dir| self.focus_split_towards(dir, ctx));
                if !moved {
                    self.press_terminal_key(session, &key, modifiers);
                }
            }
        }
    }

    /// Ctrl+X (and, on Windows, Shift+Delete) arrives as Cut.
    pub(super) fn cut_in_terminal(&mut self, ctx: &egui::Context, session: Option<u32>) {
        let modifiers = ctx.input(|i| i.modifiers);
        if let Some((key, modifiers)) = input::cut_key(&modifiers) {
            self.press_terminal_key(session, &key, &modifiers);
        }
    }
}
