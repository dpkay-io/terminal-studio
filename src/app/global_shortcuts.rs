//! The shortcuts that don't depend on a terminal having the keyboard: those
//! that work everywhere, with a dialog or no tab open too, and those of an
//! editor, the notes or another box being typed in.

use super::key_capture::text_box_focused;
use super::ui::{active_text_box_id, find_bar::find_box_id};
use super::{floating_layer_open, App};
use crate::shortcuts::AppAction;

impl App {
    /// Between the panels and the shortcuts: gives the shortcuts kept from
    /// the panels' text boxes back, and forgets a search box that was asked
    /// for but not drawn (the file search without a folder), or it would take
    /// the keyboard from a terminal opened later.
    pub(super) fn panels_are_drawn(&mut self, ctx: &egui::Context) {
        self.return_text_changing_shortcuts(ctx);
        self.next_frame.search_box = None;
    }

    /// The global shortcuts (`AppAction::is_global`), and Escape for an open
    /// find bar or search in all sessions.
    pub(super) fn run_global_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = self.text_box_has_keyboard(ctx);
        while let Some(action) = ctx.input_mut(|i| self.shortcut_registry.consume_global(i, typing))
        {
            self.run_action(action, ctx);
        }

        // A dialog or menu over them has the key.
        if !(self.find_is_open() || self.show_global_search)
            || self.any_modal_open()
            || self.another_box_had_keyboard(ctx)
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

    /// Whether Escape was pressed in a box of its own, which it left: a search,
    /// a rename, the notes. Not the find bar's, nor that of the focused tab.
    fn another_box_had_keyboard(&self, ctx: &egui::Context) -> bool {
        let had = self.widget_with_keyboard;
        had != Some(find_box_id(ctx))
            && had != active_text_box_id(ctx)
            && text_box_focused(ctx, had)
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
