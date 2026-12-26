//! The input method of a window, as the system runs it: it listens only
//! while the app says where text goes, and gives up what is being composed
//! when the app stops saying so or interrupts it. Then nothing is typed, and
//! the app is told nothing.

use egui::output::IMEOutput;
use egui::{Event, ImeEvent};

use super::Harness;

#[derive(Debug, Default)]
pub(super) struct InputMethod {
    listening: bool,
    composing: bool,
}

impl InputMethod {
    /// Takes in what a frame said about where text goes.
    pub(super) fn after_frame(&mut self, asked: Option<&IMEOutput>) {
        let went_on = self.listening && asked.is_some_and(|i| !i.should_interrupt_composition);
        self.composing &= went_on;
        self.listening = asked.is_some();
    }
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.into(),
        active_range_chars: None,
    })
}

impl Harness {
    /// The input method composes `text`, a frame.
    pub fn composing(&mut self, text: &str) {
        self.rest();
        {
            let mut windows = self.windows();
            let input_method = &mut windows.focused().input_method;
            assert!(
                input_method.listening,
                "the app takes no input method's text"
            );
            input_method.composing = true;
        }
        self.send(preedit(text));
        self.frame();
    }

    /// Whether what is being composed is still there.
    pub fn is_composing(&mut self) -> bool {
        self.rest();
        self.windows().focused().input_method.composing
    }

    /// The input method settles on `text`.
    pub fn commit(&mut self, text: &str) {
        assert!(self.is_composing(), "the app ended the composition");
        self.windows().focused().input_method.composing = false;
        self.send(preedit(""));
        self.send(Event::Ime(ImeEvent::Commit(text.into())));
        self.frame();
    }

    /// An input method composes `commit`, showing each of `preedits` on the
    /// way, a frame each.
    pub fn compose(&mut self, preedits: &[&str], commit: &str) {
        for preedit in preedits {
            self.composing(preedit);
        }
        self.commit(commit);
    }
}
