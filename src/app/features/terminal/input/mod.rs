//! What the keyboard and the mouse do in a frame once the panes are drawn,
//! and in which order.
//!
//! A terminal's input has no view of its own and no list of actions: each
//! event acts on a session at once, in the order the events came, so that
//! what is typed reaches the shell as one queue.

mod clipboard;
mod events;
mod focus_reports;
pub(in crate::app) mod ime;
mod keys;
mod mouse_buttons;
pub(in crate::app) mod mouse_reports;
pub(in crate::app) mod selection;
pub(in crate::app) mod typing;
mod wheel;

pub(super) use clipboard::read_clipboard_text;

use events::FrameStart;

use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::{floating_layer_open, key_capture, typing_order, App};

impl App {
    /// The frame's keys and pointer: the app's shortcuts first, then the
    /// terminals, unless something else has the keyboard; then the terminal's
    /// menu.
    pub(in crate::app) fn route_input(
        &mut self,
        ui: &mut egui::Ui,
        active_is_editor: bool,
        session: Option<u32>,
        layout: &mut LayoutRequests,
    ) {
        let ctx = &ui.ctx().clone();
        // Both asked before the shortcuts, which may open a dialog or move
        // the keyboard.
        let any_other_widget_focused =
            key_capture::other_widget_focused(ctx.memory(|m| m.focused()), self.active_term_ui_id);
        let modal_open = self.any_modal_open();

        self.panels_are_drawn(ctx);
        // Before the editor's and terminal's keys: it works from both, and
        // from the right panel's notes.
        self.run_preview_shortcut(ctx);
        self.run_global_shortcuts(ctx);
        self.run_editor_layout_keys(ctx, active_is_editor, modal_open, layout);
        self.run_text_box_shortcuts(ctx);

        if !active_is_editor
            && !any_other_widget_focused
            && !modal_open
            && !floating_layer_open(ctx)
        {
            self.read_terminal_input(ui, session, layout);
        }
        // Drawn every frame, outside the input handling above, which stands
        // down while a floating layer (this menu) is open.
        self.show_terminal_context_menu(ui, session);
    }

    /// The input of the terminals, `session` being the focused one.
    fn read_terminal_input(
        &mut self,
        ui: &egui::Ui,
        session: Option<u32>,
        layout: &mut LayoutRequests,
    ) {
        let ctx = ui.ctx();
        self.report_focus_change(session);
        // Read before the next two, which change what it goes by.
        let widget_dragging = self.widget_drags_over_terminal(ctx);
        // A selection being dragged follows the pointer, also past the
        // terminal's edges, scrolling the view there.
        self.drag_terminal_selection(ctx);
        self.settle_mouse_reports(ctx);

        let start = FrameStart {
            session,
            menu_open: self.terminal.menu_pos.is_some(),
            widget_dragging,
        };
        let events = self.take_terminal_events(ctx);
        let typed_into = self.pane_state.active_pane_id;
        let mut typed_later = Vec::new();
        for (index, event) in events.iter().enumerate() {
            // An event before this one led to another tab: what is typed after
            // it is for that tab, in front next frame.
            let led_away = layout.any() || self.pane_state.active_pane_id != typed_into;
            if led_away && key_capture::is_typed(event) {
                typed_later.push(event.clone());
                continue;
            }
            self.terminal_event(ctx, &start, &events, index, layout);
        }
        typing_order::keep_for_next_frame(ctx, typed_later);

        if let Some(sid) = session {
            self.show_terminal_ime(ui, sid);
        }
    }
}
