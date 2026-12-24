//! Coming to rest: when a scenario may go on, and what it may record.
//!
//! The clock stands still while anything is under way: frames are drawn
//! until nothing is pending and two in a row show the same. Only then does
//! time go on, always by the same steps. So what is recorded depends on what
//! happened, never on how fast this machine was.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::harness::{Harness, Seen};
use super::panics;
use super::probe::{self, Probe};
use crate::app::cursor_blink::BLINK_PHASE;
use crate::clock;

/// How long anything may take, in real time, before the scenario fails.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often to look again for what wakes nobody when it is done.
pub(super) const POLL: Duration = Duration::from_millis(1);
/// A thread shows what it has and asks for a frame right after. This long
/// it may take to get there, in real time, before it is said not to.
const LATE_REQUEST: Duration = Duration::from_secs(2);

/// Once at rest, this much time goes by for what the app does after a while:
/// first animations, tooltips, a terminal following its pane's size, the
/// wait before a search; then the wait before git is asked again (1 s). In
/// all a whole blink of the terminal's cursor, which is then shown again.
const REST: Duration = BLINK_PHASE.saturating_mul(2);
const SMALL_STEPS: u32 = 8;
const SMALL_STEP: Duration = Duration::from_millis(50);
const LARGE_STEPS: u32 = 4;
const LARGE_STEP: Duration = match REST.checked_sub(SMALL_STEP.saturating_mul(SMALL_STEPS)) {
    Some(left) => match left.checked_div(LARGE_STEPS) {
        Some(step) => step,
        None => panic!("there are no large steps"),
    },
    None => panic!("a blink is shorter than the small steps"),
};
const _: () = assert!(REST.as_millis() >= 1000, "git is asked after 1 s");

/// A mouse moves without restarting a blink, and a text box's cursor blinks
/// at a pace of its own. So a rest goes on, by these steps, until every
/// cursor is shown: they are, both, within three blinks.
const CURSOR_STEP: Duration = Duration::from_millis(100);
const CURSOR_STEPS: u32 = 20;

/// An app that still wants to be drawn at once after this many more looks,
/// while the clock stands still, does so without end. (After any input egui
/// asks for a frame or two by itself.)
const LOOKS_WITHOUT_PAUSE: u32 = 5;

impl Harness {
    /// Waits until the app is at rest and `done` holds; fails, saying what
    /// it still waits for, after 20 seconds. `what` names it in the message.
    pub fn settle(&mut self, what: &str, done: impl Fn(&Probe) -> bool) {
        self.come_to_rest(what);
        let deadline = Instant::now() + PATIENCE;
        let seen = self.until_still(what, deadline, &done);
        self.at_rest = Some(seen);
    }

    /// Waits for `done` while the clock stands still. Only for what the app
    /// finds out for itself now and then, such as a note's file changed by
    /// another program (it looks once a second): call it right after the
    /// change, so that it always arrives at the same moment.
    pub fn wait_for(&mut self, what: &str, done: impl Fn(&Probe) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        self.at_rest = None;
        self.until_still(what, deadline, &done);
    }

    /// Comes to rest, unless nothing has happened since it last did.
    pub(super) fn rest(&mut self) -> &Seen {
        // Also what a scenario does to files on its own, without a word here.
        if self.at_rest.is_none() || self.file_reports.is_due(&self.watched_folders()) {
            self.come_to_rest("the app to come to rest");
        }
        self.note_shells();
        self.at_rest.as_ref().expect("just looked")
    }

    fn come_to_rest(&mut self, what: &str) {
        let deadline = Instant::now() + PATIENCE;
        self.until_heard_of_files(what, deadline);
        for (times, step) in [(SMALL_STEPS, SMALL_STEP), (LARGE_STEPS, LARGE_STEP)] {
            for _ in 0..times {
                self.let_pass(step);
                self.until_still(what, deadline, &|_| true);
            }
        }
        let mut seen = self.until_heard_of_files(what, deadline);
        for _ in 0..CURSOR_STEPS {
            if !seen.cursor_is_hidden {
                break;
            }
            self.let_pass(CURSOR_STEP);
            seen = self.until_heard_of_files(what, deadline);
        }
        self.at_rest = Some(self.until_calm(what, deadline, seen));
    }

    /// Everything done and drawn, at this very moment: no time goes by.
    pub(super) fn settle_now(&mut self, what: &str) -> Seen {
        let deadline = Instant::now() + PATIENCE;
        let seen = self.until_heard_of_files(what, deadline);
        self.until_calm(what, deadline, seen)
    }

    /// Lets time go by without drawing.
    pub(super) fn let_pass(&mut self, by: Duration) {
        clock::advance(by);
        self.last_frame.excuse();
    }

    /// Draws a few more frames if the app wants one at once: only one that
    /// goes on wanting that is recorded as drawing without pause.
    fn until_calm(&mut self, what: &str, deadline: Instant, mut seen: Seen) -> Seen {
        for _ in 0..LOOKS_WITHOUT_PAUSE {
            if !seen.next_frames.iter().any(Duration::is_zero) {
                break;
            }
            seen = self.until_still(what, deadline, &|_| true);
        }
        seen
    }

    /// Draws frames until nothing is pending and the app knows of every
    /// change to the files it watches.
    fn until_heard_of_files(&mut self, what: &str, deadline: Instant) -> Seen {
        loop {
            let seen = self.until_still(what, deadline, &|_| true);
            let watched = self.watched_folders();
            match self.file_reports.wait(&watched, deadline) {
                Ok(true) => {}
                Ok(false) => return seen,
                Err(why) => self.give_up(what, &why),
            }
        }
    }

    /// Draws frames, all at the same moment, until nothing is pending and
    /// two in a row show the same: whatever was done by the first of them
    /// has been drawn by the second.
    fn until_still(
        &mut self,
        what: &str,
        deadline: Instant,
        done: &dyn Fn(&Probe) -> bool,
    ) -> Seen {
        let mut last: Option<Seen> = None;
        // At rest, and `done` did not hold: what to say when time is up,
        // whatever the last round was doing just then.
        let mut still_not_so = false;
        loop {
            self.draw();
            let pending = self.pending();
            let why = if !pending.is_empty() {
                last = None;
                pending.join("\n")
            } else if let Err(busy) = self.wait_for_workers(deadline) {
                busy
            } else {
                let seen = self.look();
                if last.as_ref().is_some_and(|last| last.same(&seen)) {
                    self.check_it_was_asked_for(what);
                    if done(&seen.probe) {
                        return seen;
                    }
                    still_not_so = true;
                }
                last = Some(seen);
                if !still_not_so && Instant::now() < deadline {
                    continue;
                }
                "what is drawn keeps changing".into()
            };
            if Instant::now() >= deadline {
                if still_not_so {
                    self.give_up(what, "the app is at rest, and it is not so");
                }
                self.give_up(what, &why);
            }
            self.wake.wait_until(deadline.min(Instant::now() + POLL));
        }
    }

    /// Fails if the app showed something new without having asked for the
    /// frame: outside a scenario it would show only with the next input.
    fn check_it_was_asked_for(&mut self, what: &str) {
        let late = Instant::now() + LATE_REQUEST;
        while let Some(unasked) = self.last_frame.unasked(self.repaints.count()) {
            if Instant::now() >= late {
                panic!(
                    "while waiting for {what}, this changed on screen, and nothing had \
                     asked for a frame to be drawn:\n{}",
                    unasked.what
                );
            }
            self.wake.wait_until(late);
        }
    }

    fn watched_folders(&self) -> Vec<PathBuf> {
        let app = self.app.as_ref();
        app.map(probe::watched_folders).unwrap_or_default()
    }

    /// Fails if a thread has panicked: what it had to do is not under way
    /// any more, but not done either.
    fn pending(&self) -> Vec<String> {
        let panics = panics::so_far();
        assert!(panics.is_empty(), "{}", panics.join("\n"));
        let app = self.app.as_ref();
        app.map(|app| probe::pending(app, &self.shells))
            .unwrap_or_default()
    }

    fn wait_for_workers(&self, deadline: Instant) -> Result<(), String> {
        match &self.app {
            Some(app) => probe::wait_for_workers(app, &self.shells, deadline),
            None => Ok(()),
        }
    }

    fn give_up(&mut self, what: &str, why: &str) -> ! {
        let seen = self.look();
        let state = seen.probe.describe().join("\n");
        panic!(
            "waited {} s for {what}:\n{why}\n\nThe app's state:\n{state}\n\nOn screen:\n{:#?}",
            PATIENCE.as_secs(),
            seen.probe.texts
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::cursor_blink::{CursorBlink, CURSOR_SHOWN};

    #[test]
    fn a_rest_is_a_whole_blink() {
        let steps = SMALL_STEP * SMALL_STEPS + LARGE_STEP * LARGE_STEPS;
        assert_eq!(steps, REST);
        let start = Instant::now();
        let mut blink = CursorBlink::new(start);
        // After a key, and after each of the next rests.
        blink.frame(start, true, true, Some(1));
        for rests in 1..=3 {
            let shown = blink.frame(start + steps * rests, true, false, Some(1));
            assert_eq!(shown.alpha, CURSOR_SHOWN, "after {rests}");
        }
    }
}
