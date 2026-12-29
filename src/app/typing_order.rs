//! What was typed goes where the keyboard was at that moment, also when a
//! frame's input holds more than one step.
//!
//! egui takes the keyboard from a text box as soon as a frame's input holds
//! a click elsewhere, before the box has read what was typed ahead of that
//! click in the same frame. And a tab that was clicked, or that a shortcut
//! led to, is in front in the next frame only. So a click that follows
//! typing, typing that follows a click, and what the terminals keep back
//! (`keep_for_next_frame`) wait for the next frame, as does all after them.

use std::collections::{HashMap, HashSet};

use egui::{Event, ViewportId};

/// Splits each window's input between typing and a click.
#[derive(Default)]
pub(super) struct TypingOrder {
    /// The input held back for each window's next frame.
    held: HashMap<ViewportId, Vec<Event>>,
    /// The windows whose coming frame's input is in order already.
    ordered: HashSet<ViewportId>,
}

/// Puts a window's input in order before anything is taken out of it.
pub(super) fn order_now(ctx: &egui::Context, input: &mut egui::RawInput) {
    ctx.with_plugin(|order: &mut TypingOrder| {
        order.prepare(ctx, input);
        order.ordered.insert(input.viewport_id);
    });
}

/// Has `typed`, taken from the frame being drawn, come first in the next.
pub(super) fn keep_for_next_frame(ctx: &egui::Context, typed: Vec<Event>) {
    if typed.is_empty() {
        return;
    }
    let window = ctx.viewport_id();
    ctx.with_plugin(|order: &mut TypingOrder| order.keep(window, typed));
    ctx.request_repaint();
}

/// Where to split `events`: at the first button press with typing before it,
/// or the first typing with a press before it.
fn split_at(events: &[Event]) -> Option<usize> {
    let is_press = |event: &Event| matches!(event, Event::PointerButton { pressed: true, .. });
    let first = events.iter().position(|e| is_press(e) || is_typing(e))?;
    let is_other = |event: &Event| {
        if is_press(&events[first]) {
            is_typing(event)
        } else {
            is_press(event)
        }
    };
    let other = events[first..].iter().position(is_other)?;
    Some(first + other)
}

fn is_typing(event: &Event) -> bool {
    super::key_capture::is_typed(event) && !matches!(event, Event::Key { pressed: false, .. })
}

impl TypingOrder {
    /// Puts `typed` before what `window` has waiting already.
    fn keep(&mut self, window: ViewportId, mut typed: Vec<Event>) {
        let waiting = self.held.entry(window).or_default();
        typed.append(waiting);
        *waiting = typed;
    }

    /// The events `window` gets this frame out of `events`, after those held
    /// back last time. Returns whether some wait for the next one.
    fn order(&mut self, window: ViewportId, events: &mut Vec<Event>) -> bool {
        if let Some(mut earlier) = self.held.remove(&window) {
            earlier.append(events);
            *events = earlier;
        }
        let Some(split) = split_at(events) else {
            return false;
        };
        self.held.insert(window, events.split_off(split));
        true
    }

    fn prepare(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let window = input.viewport_id;
        if self.order(window, &mut input.events) {
            ctx.request_repaint_of(window);
        }
        self.held.retain(|id, _| input.viewports.contains_key(id));
    }
}

impl egui::Plugin for TypingOrder {
    fn debug_name(&self) -> &'static str {
        "typing before clicks"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if !self.ordered.remove(&input.viewport_id) {
            self.prepare(ctx, input);
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;

    const WINDOW: ViewportId = ViewportId::ROOT;

    fn button(pressed: bool) -> Event {
        Event::PointerButton {
            pos: egui::pos2(5.0, 5.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn typed(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    #[test]
    fn a_click_after_typing_waits_for_the_next_frame() {
        let mut order = TypingOrder::default();
        let mut events = vec![typed("a"), button(true), button(false), typed("b")];
        assert!(order.order(WINDOW, &mut events));
        assert_eq!(events, vec![typed("a")]);

        // Those typed after the click wait for one more, in order.
        let mut events = vec![typed("c")];
        assert!(order.order(WINDOW, &mut events));
        assert_eq!(events, vec![button(true), button(false)]);
        let mut events = vec![];
        assert!(!order.order(WINDOW, &mut events));
        assert_eq!(events, vec![typed("b"), typed("c")]);
        assert!(order.held.is_empty());
    }

    /// The bug: typed right after a click on another tab, it went to the tab
    /// that was in front before.
    #[test]
    fn typing_after_a_click_waits_for_the_next_frame() {
        let mut order = TypingOrder::default();
        let mut events = vec![button(true), button(false), typed("a"), typed("b")];
        assert!(order.order(WINDOW, &mut events));
        assert_eq!(events, vec![button(true), button(false)]);
        let mut events = vec![];
        assert!(!order.order(WINDOW, &mut events));
        assert_eq!(events, vec![typed("a"), typed("b")]);
    }

    #[test]
    fn typing_kept_back_comes_first_in_its_windows_next_frame() {
        let ctx = egui::Context::default();
        ctx.add_plugin(TypingOrder::default());
        let mut seen = Vec::new();
        let mut frame = |events: Vec<Event>, kept: Vec<Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                seen.push(ui.input(|i| i.events.clone()));
                keep_for_next_frame(ui.ctx(), kept.clone());
            });
        };
        // A click waits behind the typing already.
        frame(vec![typed("a"), typed("b"), button(true)], vec![typed("b")]);
        frame(vec![typed("c")], vec![]);
        frame(vec![], vec![]);
        frame(vec![], vec![]);
        assert_eq!(
            seen,
            vec![
                vec![typed("a"), typed("b")],
                vec![typed("b")],
                vec![button(true)],
                vec![typed("c")],
            ]
        );
    }

    #[test]
    fn typing_alone_and_clicks_alone_are_left_as_they_are() {
        let mut order = TypingOrder::default();
        for events in [
            vec![typed("a"), typed("b")],
            vec![button(true), button(false)],
            vec![typed("a"), button(false)],
            vec![],
        ] {
            let mut given = events.clone();
            assert!(!order.order(WINDOW, &mut given));
            assert_eq!(given, events);
        }
    }

    #[test]
    fn letting_a_key_go_is_not_typing() {
        let released = Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(split_at(&[released, button(true)]), None);
    }

    #[test]
    fn each_window_keeps_its_own() {
        let mut order = TypingOrder::default();
        let other = ViewportId::from_hash_of("other");
        order.order(WINDOW, &mut vec![typed("a"), button(true)]);
        let mut events = vec![typed("b")];
        assert!(!order.order(other, &mut events));
        assert_eq!(events, vec![typed("b")]);
    }

    /// The bug: an arrow key is taken out before egui sees the input, so the
    /// click after it no longer waited and the arrow went to the wrong tab.
    #[test]
    fn input_put_in_order_early_is_not_put_in_order_twice() {
        let ctx = egui::Context::default();
        ctx.add_plugin(TypingOrder::default());
        let mut input = egui::RawInput {
            events: vec![typed("a"), button(true), button(false)],
            ..Default::default()
        };
        order_now(&ctx, &mut input);
        assert_eq!(input.events, vec![typed("a")]);
        input.events.clear();
        let seen = |input| {
            let mut seen = Vec::new();
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                seen = ui.input(|i| i.events.clone());
            });
            seen
        };
        assert_eq!(seen(input), vec![], "the click still waits");
        assert_eq!(
            seen(egui::RawInput::default()),
            vec![button(true), button(false)]
        );
    }

    /// The bug: a text box lost what was typed right before a click elsewhere.
    #[test]
    fn a_text_box_reads_what_was_typed_before_a_click_elsewhere() {
        let ctx = egui::Context::default();
        ctx.add_plugin(TypingOrder::default());
        let mut text = String::new();
        let mut focused = true;
        let mut frame = |events: Vec<Event>, text: &mut String| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                ui.add_space(100.0);
                let id = egui::Id::unique("box");
                ui.add(egui::TextEdit::singleline(text).id(id));
                if std::mem::take(&mut focused) {
                    ui.memory_mut(|m| m.request_focus(id));
                }
            });
            ctx.memory(|m| m.focused())
        };
        frame(vec![], &mut text);
        frame(vec![], &mut text);
        let elsewhere = egui::Event::PointerMoved(egui::pos2(5.0, 5.0));
        frame(
            vec![typed("hi"), elsewhere, button(true), button(false)],
            &mut text,
        );
        let focus = frame(vec![], &mut text);
        assert_eq!(text, "hi");
        assert_eq!(focus, None, "the click took the keyboard, a frame later");
    }
}
