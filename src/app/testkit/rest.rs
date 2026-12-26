//! Coming to rest: when a scenario may go on, and what it may record.
//!
//! The clock stands still while anything is under way: frames are drawn
//! until two in a row show the same (three, if the app still wants a frame
//! at once: its next one may differ), then one piece of background work is
//! done ([`turns`]), and so on until nothing is pending. Only then does time
//! go on, always by the same steps. So what is recorded depends on what
//! happened, never on how fast this machine was.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::harness::{Harness, Seen};
use super::panics;
use super::probe::{self, Probe, Questions};
use super::turns::{self, Done};
use crate::app::cursor_blink::BLINK_PHASE;
use crate::clock;

/// How long anything may take, in real time, before the scenario fails.
pub(super) const PATIENCE: Duration = Duration::from_secs(20);
/// How often to look again for what wakes nobody when it is done.
pub(super) const POLL: Duration = Duration::from_millis(1);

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

    /// Draws until `done`, for what a thread does that asks for no frame: the
    /// detector of the programs in the terminals (docs/restructure/bugs.md).
    pub fn draw_until(&mut self, what: &str, done: impl Fn(&Probe) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        self.at_rest = None;
        loop {
            self.next_work(deadline)
                .unwrap_or_else(|why| self.give_up(what, &why));
            self.last_frame.excuse();
            self.draw();
            if done(&self.look().probe) {
                return;
            }
            assert!(Instant::now() < deadline, "waited for {what}");
            std::thread::sleep(POLL);
        }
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

    /// Until everything is done and drawn, and the app knows of every change
    /// to the files it watches.
    fn until_heard_of_files(&mut self, what: &str, deadline: Instant) -> Seen {
        loop {
            let seen = self.until_still(what, deadline, &|_| true);
            let watched = self.watched_folders();
            match self.file_reports.ask(&watched) {
                Ok(true) => {}
                Ok(false) => return seen,
                Err(why) => self.give_up(what, &why),
            }
        }
    }

    /// Lets time go by without drawing.
    pub(super) fn let_pass(&mut self, by: Duration) {
        clock::advance(by);
        self.last_frame.excuse();
    }

    /// Draws, and has background work done, all at the same moment, until
    /// nothing is under way any more and `done` holds.
    fn until_still(
        &mut self,
        what: &str,
        deadline: Instant,
        done: &dyn Fn(&Probe) -> bool,
    ) -> Seen {
        self.until_unchanging(what, deadline);
        let mut was_at_rest = false;
        loop {
            let work = match self.next_work(deadline) {
                Ok(work) => work,
                Err(_) if was_at_rest => {
                    self.give_up(what, "the app was at rest, and it was not so")
                }
                Err(why) => self.give_up(what, &why),
            };
            let at_rest = work.is_none();
            self.heed(work);
            let seen = self.until_unchanging(what, deadline);
            if at_rest && done(&seen.probe) {
                return seen;
            }
            was_at_rest = at_rest;
        }
    }

    /// What the frames after `work` may show goes by whether its thread
    /// asked for one.
    fn heed(&mut self, work: Option<Done>) {
        match work {
            Some(work) if work.asked => self.last_frame.excuse(),
            Some(work) => self.last_frame.nobody_asked(format!(
                "{} was done, and its thread did not ask for a frame",
                work.name
            )),
            None => self
                .last_frame
                .nobody_asked("nothing was under way that is known (`testkit::turn`)".into()),
        }
    }

    /// Has one piece of background work done, if any is left, and draws
    /// until that shows: for what the app does while output is still coming
    /// in. False once there is none.
    pub fn work_once(&mut self) -> bool {
        const WHAT: &str = "a piece of background work";
        let deadline = Instant::now() + PATIENCE;
        self.at_rest = None;
        self.until_unchanging(WHAT, deadline);
        let work = self
            .next_work(deadline)
            .unwrap_or_else(|why| self.give_up(WHAT, &why));
        let worked = work.is_some();
        self.heed(work);
        self.until_unchanging(WHAT, deadline);
        worked
    }

    /// Has all background work that is under way done with no frame drawn in
    /// between: the next frame finds all of its results at once, as after a
    /// frame that took long.
    pub fn work_unseen(&mut self) {
        let deadline = Instant::now() + PATIENCE;
        self.at_rest = None;
        while let Some(work) = self
            .next_work(deadline)
            .unwrap_or_else(|why| self.give_up("the work under way", &why))
        {
            self.heed(Some(work));
        }
    }

    /// Draws frames until two in a row show the same: whatever was done by
    /// the first of them has been drawn by the second. One more if the app
    /// still wants a frame at once: the second can have begun something too
    /// (a text box that takes the keyboard shows its cursor a frame later).
    fn until_unchanging(&mut self, what: &str, deadline: Instant) -> Seen {
        const SAME: u32 = 1;
        const SAME_IF_IT_GOES_ON: u32 = 2;
        let mut last: Option<Seen> = None;
        let mut same_in_a_row = 0;
        loop {
            self.draw();
            if let Some(unasked) = self.last_frame.unasked() {
                panic!(
                    "while waiting for {what}, this changed on screen, and nothing had asked \
                     for a frame to be drawn: {unasked}"
                );
            }
            let seen = self.look();
            let is_same = last.as_ref().is_some_and(|last| last.same(&seen));
            same_in_a_row = if is_same { same_in_a_row + 1 } else { 0 };
            let enough = if seen.next_frames.iter().any(Duration::is_zero) {
                SAME_IF_IT_GOES_ON
            } else {
                SAME
            };
            if same_in_a_row >= enough {
                return seen;
            }
            if last.is_some() && Instant::now() >= deadline {
                self.give_up(what, "what is drawn keeps changing");
            }
            last = Some(seen);
        }
    }

    /// Has the next piece of background work done, whenever it comes. `None`
    /// once there is none: nothing is pending, and every thread has answered
    /// that it is done. An error, saying why, if it is not so by `deadline`.
    fn next_work(&mut self, deadline: Instant) -> Result<Option<Done>, String> {
        let mut questions: Option<Questions> = None;
        loop {
            if let Some(work) = turns::let_one_work(POLL, deadline)? {
                return Ok(Some(work));
            }
            let pending = self.pending();
            let why = if !pending.is_empty() {
                pending.join("\n")
            } else if let Some(unheard) = self.file_reports.open() {
                unheard
            } else {
                let Some(app) = &self.app else {
                    return Ok(None);
                };
                let questions = questions.get_or_insert_with(|| Questions::ask(app, &self.shells));
                match questions.open(&self.shells) {
                    Some(busy) => busy,
                    None => return Ok(None),
                }
            };
            if Instant::now() >= deadline {
                return Err(why);
            }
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
