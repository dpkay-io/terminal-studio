//! Keys kept from egui for part of a frame, and their place among the
//! frame's other input.

use egui::Event;

/// The keys taken out of a frame's input before egui sees it: those a
/// terminal gets itself (`key_capture`), or a Ctrl+Tab no text box may see.
#[derive(Default)]
pub(super) struct HeldKeys {
    /// The whole frame's input in the order it came, when keys were taken.
    frame: Vec<Entry>,
}

struct Entry {
    event: Event,
    held: bool,
}

impl HeldKeys {
    /// Takes the events for which `is_held` out of `events`, instead of what
    /// was held before.
    pub(super) fn take_from(&mut self, events: &mut Vec<Event>, is_held: impl Fn(&Event) -> bool) {
        self.frame.clear();
        if !events.iter().any(&is_held) {
            return;
        }
        self.frame.extend(events.drain(..).map(|event| Entry {
            held: is_held(&event),
            event,
        }));
        let others = self.frame.iter().filter(|entry| !entry.held);
        events.extend(others.map(|entry| entry.event.clone()));
    }

    pub(super) fn clear(&mut self) {
        self.frame.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.frame.is_empty()
    }

    /// The keys alone.
    pub(super) fn take(&mut self) -> impl Iterator<Item = Event> {
        std::mem::take(&mut self.frame)
            .into_iter()
            .filter(|entry| entry.held)
            .map(|entry| entry.event)
    }

    /// The keys, each back in its place among `events`: what is left of the
    /// frame's others once the app's shortcuts took theirs.
    pub(super) fn put_back(&mut self, events: Vec<Event>) -> Vec<Event> {
        if self.is_empty() {
            return events;
        }
        let mut left = events.into_iter().peekable();
        let mut all = Vec::with_capacity(self.frame.len());
        for Entry { event, held } in self.frame.drain(..) {
            if held {
                all.push(event);
            } else {
                all.extend(left.next_if(|next| is_same(next, &event)));
            }
        }
        all.extend(left);
        all
    }
}

/// Whether `seen`, of the frame's events as egui has them, is `came`: egui
/// notes which keys repeat.
fn is_same(seen: &Event, came: &Event) -> bool {
    match (seen, came) {
        (
            Event::Key {
                key,
                pressed,
                modifiers,
                ..
            },
            Event::Key {
                key: came_key,
                pressed: came_pressed,
                modifiers: came_modifiers,
                ..
            },
        ) => (key, pressed, modifiers) == (came_key, came_pressed, came_modifiers),
        _ => seen == came,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::key_pressed;
    use egui::Key;

    fn text(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    fn is_arrow(event: &Event) -> bool {
        matches!(
            event,
            Event::Key {
                key: Key::ArrowLeft | Key::ArrowRight,
                ..
            }
        )
    }

    /// The bug: `a`, ←, `b` typed within one frame reached the shell as `ab`
    /// and then ←.
    #[test]
    fn keys_come_back_between_the_letters_they_were_typed_between() {
        let typed = vec![text("a"), key_pressed(Key::ArrowLeft), text("b")];
        let mut events = typed.clone();
        let mut held = HeldKeys::default();
        held.take_from(&mut events, is_arrow);
        assert_eq!(events, [text("a"), text("b")], "egui sees no arrow");
        assert_eq!(held.put_back(events), typed);
        assert!(held.is_empty());
    }

    /// The bug: egui marks a key held down as repeating, which made it another
    /// key, and those taken out came before it.
    #[test]
    fn a_key_held_down_keeps_its_place() {
        let ctx = egui::Context::default();
        let frame = |mut events: Vec<Event>| {
            let mut held = HeldKeys::default();
            held.take_from(&mut events, is_arrow);
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut all = Vec::new();
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                all = held.put_back(ui.input(|i| i.events.clone()));
            });
            all.iter().map(is_arrow).collect::<Vec<_>>()
        };
        let down = key_pressed(Key::Backspace);
        frame(vec![down.clone()]);
        let came = vec![down, key_pressed(Key::ArrowLeft)];
        assert_eq!(frame(came), [false, true]);
    }

    #[test]
    fn what_a_shortcut_took_meanwhile_stays_gone() {
        let shortcut = key_pressed(Key::K);
        let mut events = vec![
            key_pressed(Key::ArrowLeft),
            shortcut.clone(),
            text("a"),
            key_pressed(Key::ArrowRight),
            text("b"),
        ];
        let mut held = HeldKeys::default();
        held.take_from(&mut events, is_arrow);
        events.retain(|event| *event != shortcut);
        assert_eq!(
            held.put_back(events),
            [
                key_pressed(Key::ArrowLeft),
                text("a"),
                key_pressed(Key::ArrowRight),
                text("b"),
            ]
        );
    }

    #[test]
    fn input_nobody_held_is_kept_as_it_is() {
        let mut held = HeldKeys::default();
        let mut events = vec![text("a"), text("b")];
        held.take_from(&mut events, is_arrow);
        assert!(held.is_empty());
        assert_eq!(held.put_back(events), [text("a"), text("b")]);
        // Not lost either when it came from elsewhere.
        let mut events = vec![key_pressed(Key::ArrowLeft)];
        held.take_from(&mut events, is_arrow);
        let all = held.put_back(vec![text("c")]);
        assert_eq!(all, [key_pressed(Key::ArrowLeft), text("c")]);
    }

    #[test]
    fn only_the_keys_are_taken_and_only_those_of_the_last_frame() {
        let mut held = HeldKeys::default();
        for key in [Key::ArrowLeft, Key::ArrowRight] {
            held.take_from(&mut vec![text("a"), key_pressed(key)], is_arrow);
        }
        let keys: Vec<Event> = held.take().collect();
        assert_eq!(keys, [key_pressed(Key::ArrowRight)]);
        assert!(held.is_empty());
    }
}
