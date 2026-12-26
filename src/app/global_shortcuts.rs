//! The shortcuts that don't depend on a terminal having the keyboard: those
//! that work everywhere, with a dialog or no tab open too, and those of an
//! editor, the notes or another box being typed in.

use super::{floating_layer_open, App};
use crate::shortcuts::AppAction;

impl App {
    /// The global shortcuts (`AppAction::is_global`), and Escape for an open
    /// find bar or search in all sessions.
    pub(super) fn run_global_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = self.text_box_has_keyboard(ctx);
        while let Some(action) = ctx.input_mut(|i| self.shortcut_registry.consume_global(i, typing))
        {
            self.run_action(action, ctx);
        }

        let find_open = self.term_search.active || self.text_search.active;
        // A dialog or menu over them has the key.
        if !(find_open || self.show_global_search)
            || self.any_modal_open()
            || floating_layer_open(ctx)
            || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            return;
        }
        if self.show_global_search {
            self.close_global_search();
        } else {
            self.close_find();
        }
    }

    /// The other shortcuts while a box has the keyboard. From an editor and
    /// the notes all that have a meaning there work; from any other field
    /// only the one that gives the keyboard back to the terminal.
    pub(super) fn run_text_box_shortcuts(&mut self, ctx: &egui::Context) {
        if self.any_modal_open() || floating_layer_open(ctx) {
            return;
        }
        let writing = (self.active_pane_is_text_editor() || self.notes_has_focus(ctx))
            && self.text_box_layout_keys_apply(ctx);
        let typing = self.text_box_has_keyboard(ctx);
        while let Some(action) = ctx.input_mut(|i| {
            self.shortcut_registry.consume_beside_typing(i, |action| {
                (writing && action.works_while_writing())
                    || (typing && action == AppAction::FocusTerminal)
            })
        }) {
            self.run_action(action, ctx);
        }
    }
}
