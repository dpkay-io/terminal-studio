//! Input methods that go on saying that nothing is being composed.
//!
//! Under Wayland every frame that had an event tells the compositor where the
//! text cursor is, and some answer that with an empty composition: an event,
//! so another frame, without end while a text box or terminal has the
//! keyboard. Only the first empty composition after a real one says
//! anything; the others are dropped.

use std::collections::HashSet;

use egui::{Event, ImeEvent, ViewportId};

#[derive(Default)]
pub(super) struct EmptyPreedits {
    /// The windows in which something is being composed.
    composing: HashSet<ViewportId>,
}

impl EmptyPreedits {
    /// Whether `event` in `window` is news.
    fn is_news(&mut self, window: ViewportId, event: &Event) -> bool {
        match event {
            Event::Ime(ImeEvent::Preedit { text, .. }) if text.is_empty() => {
                self.composing.remove(&window)
            }
            Event::Ime(ImeEvent::Preedit { .. }) => {
                self.composing.insert(window);
                true
            }
            _ => true,
        }
    }
}

impl egui::Plugin for EmptyPreedits {
    fn debug_name(&self) -> &'static str {
        "empty compositions"
    }

    fn input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        let window = input.viewport_id;
        input.events.retain(|event| self.is_news(window, event));
        self.composing.retain(|id| input.viewports.contains_key(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preedit(text: &str) -> Event {
        Event::Ime(ImeEvent::Preedit {
            text: text.to_owned(),
            active_range_chars: None,
        })
    }

    #[test]
    fn only_the_first_empty_composition_is_kept() {
        let ctx = egui::Context::default();
        ctx.add_plugin(EmptyPreedits::default());
        let seen = |events: Vec<Event>| {
            let mut seen = Vec::new();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                seen = ui.input(|i| i.events.clone());
            });
            seen
        };
        assert_eq!(seen(vec![preedit("")]), vec![]);
        assert_eq!(seen(vec![preedit("に")]), vec![preedit("に")]);
        let chosen = Event::Ime(ImeEvent::Commit("二".to_owned()));
        assert_eq!(
            seen(vec![preedit(""), chosen.clone(), preedit("")]),
            vec![preedit(""), chosen]
        );
        assert_eq!(seen(vec![preedit("")]), vec![]);
    }
}
