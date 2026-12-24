//! When the app asks to be drawn again. eframe draws a frame only for
//! input or once one was asked for, while a scenario draws whenever it
//! likes. So what the app asks for is written down, and a change that would
//! have waited for somebody to move the mouse is an error.

use std::time::Duration;

use super::{diff, turns};

/// Hears of every request made on `ctx`, by whichever thread.
pub(super) fn listen(ctx: &egui::Context) {
    ctx.set_repaint_observer(|_| turns::asked());
}

/// What the windows show, window by window.
pub(super) type Pictures = Vec<Vec<String>>;

/// Why there is a next frame.
#[derive(Default)]
enum Reason {
    /// Input, time that went by, or work whose thread asked for it.
    #[default]
    Good,
    /// Only that the last one wanted another at once: the app's drawing
    /// thread goes on with what it began.
    WantedByTheLast,
    /// None: who might have asked and did not. Good for no frame until
    /// there is another reason, whatever the app wants for itself. An
    /// animation is no reason to show what somebody else has done.
    None(String),
}

/// The last frame, to compare the next one with.
#[derive(Default)]
pub(super) struct LastFrame {
    pictures: Pictures,
    /// The app wants another one at once, or should: see [`Self::follow`].
    goes_on: bool,
    reason: Reason,
    unasked: Option<String>,
}

impl LastFrame {
    /// There is a good reason for the next frame.
    pub(super) fn excuse(&mut self) {
        self.reason = Reason::Good;
    }

    /// Nothing is under way in the drawing thread, and `who` did not ask:
    /// the next frames must show what this one does.
    pub(super) fn nobody_asked(&mut self, who: String) {
        self.reason = Reason::None(who);
    }

    /// A frame was drawn. The app wants the one after it after `next`.
    ///
    /// `resized`: it has resized a terminal. The app does so after drawing
    /// it, and never asks for the frame that shows it: a known bug
    /// (`docs/restructure/bugs.md`), let through here and nowhere else.
    pub(super) fn follow(&mut self, pictures: &Pictures, next: Duration, resized: bool) {
        if self.pictures != *pictures {
            let nobody = match &self.reason {
                Reason::Good => None,
                Reason::WantedByTheLast if self.goes_on => None,
                Reason::WantedByTheLast => Some("the last frame did not ask for another"),
                Reason::None(who) => Some(who.as_str()),
            };
            if let (Some(who), None) = (nobody, &self.unasked) {
                let (old, new) = (self.pictures.iter(), pictures.iter());
                let changed = old.zip(new).find(|(old, new)| old != new);
                let what = changed.map_or("a window opened or closed".into(), |(old, new)| {
                    diff::explain(&old.join("\n"), &new.join("\n"))
                });
                self.unasked = Some(format!("{who}:\n{what}"));
            }
            self.pictures.clone_from(pictures);
        }
        self.goes_on = next.is_zero() || resized;
        if matches!(self.reason, Reason::Good) {
            self.reason = Reason::WantedByTheLast;
        }
    }

    /// Who did not ask for a frame, and what it showed.
    pub(super) fn unasked(&self) -> Option<&str> {
        self.unasked.as_deref()
    }
}

/// For the recording: when the app wants its next frame. The clock stands
/// still, so this is exact.
pub(super) fn next_frame(delay: Duration) -> String {
    const NEVER: Duration = Duration::from_secs(24 * 60 * 60);
    const NANOS_PER_MILLI: f64 = 1e6;
    if delay.is_zero() {
        "drawn without pause".into()
    } else if delay > NEVER {
        "not drawn again by itself".into()
    } else {
        // Rounded: egui computes some in seconds, as `f32`.
        let ms = (delay.as_nanos() as f64 / NANOS_PER_MILLI).round();
        format!("drawn again after {ms} ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATER: Duration = Duration::from_millis(1);

    fn pictures(text: &str) -> Pictures {
        vec![vec![text.to_owned()]]
    }

    /// A frame showing "old" that wants the next after `next`.
    fn after_old(next: Duration) -> LastFrame {
        let mut last = LastFrame::default();
        last.follow(&pictures("old"), next, false);
        assert!(last.unasked().is_none(), "the first has a good reason");
        last
    }

    #[test]
    fn a_change_in_a_frame_nobody_asked_for_is_told() {
        let mut last = after_old(LATER);
        last.follow(&pictures("new"), LATER, false);
        let told = last.unasked().unwrap();
        assert!(told.contains("the last frame did not ask") && told.contains("new"));
    }

    #[test]
    fn a_frame_the_last_one_wanted_may_go_on_with_what_it_began() {
        let mut last = after_old(Duration::ZERO);
        last.follow(&pictures("new"), Duration::ZERO, false);
        last.follow(&pictures("newer"), LATER, false);
        assert!(last.unasked().is_none());
        last.excuse();
        last.follow(&pictures("newest"), LATER, false);
        assert!(last.unasked().is_none());
    }

    #[test]
    fn a_terminal_resized_by_the_last_frame_is_a_known_bug() {
        let mut last = after_old(LATER);
        last.follow(&pictures("old"), LATER, true);
        last.follow(&pictures("new"), LATER, false);
        assert!(last.unasked().is_none());
        last.nobody_asked("a thread".into());
        last.follow(&pictures("new"), LATER, true);
        last.follow(&pictures("newer"), LATER, false);
        assert!(last.unasked().is_some(), "but no excuse for others");
    }

    #[test]
    fn work_that_did_not_ask_is_not_excused_by_an_app_that_never_rests() {
        let mut last = after_old(Duration::ZERO);
        last.nobody_asked("a file's loader".into());
        // Also not when it shows only a frame later.
        last.follow(&pictures("old"), Duration::ZERO, false);
        assert!(last.unasked().is_none());
        last.follow(&pictures("new"), Duration::ZERO, false);
        assert!(last.unasked().unwrap().starts_with("a file's loader:"));
    }

    #[test]
    fn the_next_frame_is_told_to_a_millisecond() {
        assert_eq!(next_frame(Duration::ZERO), "drawn without pause");
        assert_eq!(next_frame(Duration::MAX), "not drawn again by itself");
        let nearly = Duration::from_micros(499_998);
        assert_eq!(next_frame(nearly), "drawn again after 500 ms");
    }
}
