//! The events a frame brings the terminals, and what each does.

use egui::Event;

use crate::app::held_keys::HeldKeys;
use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::{input, key_capture, App};

/// What is read once per frame, before the events are run one by one.
pub(super) struct FrameStart {
    /// The focused terminal.
    pub session: Option<u32>,
    pub menu_open: bool,
    /// A widget's drag, such as a panel's edge, goes on over the terminal.
    pub widget_dragging: bool,
}

/// What of `frame`, the frame's events, and `held`, the keys kept from egui,
/// is the terminals', in the order it came.
fn terminal_events(
    frame: Vec<Event>,
    held: &mut HeldKeys,
    keyboard_was_elsewhere: bool,
    dragging_something: bool,
) -> Vec<Event> {
    let mut frame = held.put_back(frame);
    if keyboard_was_elsewhere {
        // Typed into the box that gave the keyboard up on it: the Escape that
        // left a filter, the Enter that ended a rename.
        frame.retain(|event| !key_capture::is_typed(event));
    }
    if dragging_something {
        // Escape ends the drag; the shell never hears of it.
        frame.retain(|event| !key_capture::is_escape(event));
    }
    frame
}

impl App {
    pub(super) fn take_terminal_events(&mut self, ctx: &egui::Context) -> Vec<Event> {
        terminal_events(
            ctx.input(|i| i.events.clone()),
            &mut self.terminal.held_keys,
            self.widget_with_keyboard.is_some(),
            self.drag_state.payload.is_some(),
        )
    }

    /// Does what `events[index]` asks of the terminals.
    pub(super) fn terminal_event(
        &mut self,
        ctx: &egui::Context,
        start: &FrameStart,
        events: &[Event],
        index: usize,
        layout: &mut LayoutRequests,
    ) {
        let FrameStart {
            session,
            menu_open,
            widget_dragging,
        } = *start;
        match &events[index] {
            Event::Text(text)
                if !menu_open && !input::follows_translated_alt_key(events, index) =>
            {
                if let Some(sid) = session {
                    self.terminal.selection.clear_range();
                    self.type_into_terminal(sid, text.as_bytes().to_vec());
                }
            }
            Event::Ime(ime) => {
                if let Some(sid) = session {
                    self.terminal_ime_event(sid, ime);
                }
            }
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => self.terminal_key(ctx, session, *key, modifiers, layout),
            Event::Cut => self.cut_in_terminal(ctx, session),
            Event::Copy => self.copy_in_terminal(ctx, session),
            Event::Paste(text) => {
                if let Some(sid) = session {
                    self.paste_into_terminal(sid, text);
                }
            }
            Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            } if !menu_open && !widget_dragging => {
                self.terminal_button(ctx, session, *pos, *button, *pressed, modifiers);
            }
            // Read live: an event before may have begun a selection.
            Event::PointerMoved(pos)
                if !self.terminal.selection.dragging && !widget_dragging && !menu_open =>
            {
                let hovered = self.terminal.pointed_at(session);
                self.report_mouse_move(ctx, *pos, hovered);
            }
            Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } if !widget_dragging && !menu_open => {
                self.terminal_wheel(ctx, session, delta.y, *unit, modifiers);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: egui::Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn text(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    /// What egui sees of a frame's `events`, and the keys held from it.
    fn held_from(mut events: Vec<Event>) -> (Vec<Event>, HeldKeys) {
        let mut held = HeldKeys::default();
        held.take_from(&mut events, |event| {
            key_capture::is_terminals_key(event, false)
        });
        (events, held)
    }

    #[test]
    fn held_keys_come_back_where_they_were_typed_and_are_taken() {
        let typed = vec![text("a"), press(egui::Key::ArrowLeft), text("b")];
        let (frame, mut held) = held_from(typed.clone());
        assert_eq!(terminal_events(frame, &mut held, false, false), typed);
        assert!(held.is_empty());
    }

    #[test]
    fn what_was_typed_into_a_box_that_had_the_keyboard_stays_there() {
        let (frame, mut held) = held_from(vec![
            text("a"),
            press(egui::Key::Escape),
            Event::Copy,
            Event::PointerGone,
        ]);
        let events = terminal_events(frame, &mut held, true, false);
        assert_eq!(events, [Event::PointerGone]);
    }

    #[test]
    fn escape_ends_a_drag_and_is_not_the_shells() {
        let (frame, mut held) = held_from(vec![
            press(egui::Key::Escape),
            text("a"),
            press(egui::Key::Tab),
        ]);
        let events = terminal_events(frame, &mut held, false, true);
        assert_eq!(events, [text("a"), press(egui::Key::Tab)]);
    }
}
