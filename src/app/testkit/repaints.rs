//! When the app asked to be drawn again. eframe draws a frame only for
//! input or once one was asked for, while a scenario draws whenever it
//! likes. So what the app asks for is written down, and a change that would
//! have waited for somebody to move the mouse is an error.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::diff;
use super::shell_link::Wake;

/// A frame asked for within this time is one the app draws to look for what
/// it is waiting for (its polls are 100 to 160 ms apart). A later one, such
/// as the cursor's next blink, has nothing to do with it.
const SOON: Duration = Duration::from_millis(160);

/// Counts what other threads asked for: they have something new to show.
#[derive(Clone, Default)]
pub(super) struct Repaints(Arc<AtomicUsize>);

impl Repaints {
    /// Hears of every request made on `ctx` from now on, and wakes a waiting
    /// scenario. The thread that calls this is the one that draws.
    pub(super) fn listen(&self, ctx: &egui::Context, wake: Arc<Wake>) {
        let drawing = std::thread::current().id();
        let asked = self.clone();
        ctx.set_repaint_observer(move |_| {
            if std::thread::current().id() != drawing {
                asked.0.fetch_add(1, Ordering::AcqRel);
            }
            wake.wake();
        });
    }

    pub(super) fn count(&self) -> usize {
        self.0.load(Ordering::Acquire)
    }
}

/// What the windows show, window by window.
pub(super) type Pictures = Vec<Vec<String>>;

/// The last frame, to compare the next one with.
#[derive(Default)]
pub(super) struct LastFrame {
    pictures: Pictures,
    /// Other threads' requests when it began.
    asked_before: usize,
    /// How long after it the app wants the next one.
    next: Duration,
    /// Something was done since then that draws a frame by itself: input,
    /// or time that went by.
    excused: bool,
    unasked: Option<Unasked>,
}

/// A frame that showed something new although none was asked for.
pub(super) struct Unasked {
    asked_before: usize,
    pub(super) what: String,
}

impl LastFrame {
    /// Before the first frame of an app.
    pub(super) fn none() -> LastFrame {
        LastFrame {
            excused: true,
            ..Default::default()
        }
    }

    pub(super) fn excuse(&mut self) {
        self.excused = true;
    }

    /// A frame was drawn. `asked_before` is [`Repaints::count`] at its start.
    pub(super) fn follow(&mut self, pictures: &Pictures, asked_before: usize, next: Duration) {
        if self.pictures != *pictures {
            if !self.excused && self.next > SOON && self.unasked.is_none() {
                let (old, new) = (self.pictures.iter(), pictures.iter());
                let changed = old.zip(new).find(|(old, new)| old != new);
                self.unasked = Some(Unasked {
                    asked_before: self.asked_before,
                    what: changed.map_or("a window opened or closed".into(), |(old, new)| {
                        diff::explain(&old.join("\n"), &new.join("\n"))
                    }),
                });
            }
            self.pictures.clone_from(pictures);
        }
        self.asked_before = asked_before;
        self.next = next;
        self.excused = false;
    }

    /// A change nobody has asked to have drawn, now that `asked` requests
    /// were made in all. Threads ask after they have changed something, so
    /// only an answer at rest counts.
    pub(super) fn unasked(&mut self, asked: usize) -> Option<&Unasked> {
        self.unasked.take_if(|change| change.asked_before != asked);
        self.unasked.as_ref()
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

    const LATER: Duration = Duration::from_millis(500);

    fn pictures(text: &str) -> Pictures {
        vec![vec![text.to_owned()]]
    }

    /// A frame showing "old" that asked for the next after `next`.
    fn after_old(next: Duration) -> LastFrame {
        let mut last = LastFrame::none();
        last.follow(&pictures("old"), 7, next);
        last
    }

    #[test]
    fn a_change_nobody_asked_to_draw_is_told() {
        let mut last = after_old(LATER);
        last.follow(&pictures("new"), 7, LATER);
        assert!(last.unasked(7).unwrap().what.contains("new"));
        // Until the thread that made it asks after all.
        assert!(last.unasked(8).is_none());
        assert!(last.unasked(8).is_none());
    }

    #[test]
    fn a_change_that_was_asked_for_is_fine() {
        let mut soon = after_old(SOON);
        soon.follow(&pictures("new"), 7, LATER);
        assert!(soon.unasked(7).is_none());

        let mut after_input = after_old(LATER);
        after_input.excuse();
        after_input.follow(&pictures("new"), 7, LATER);
        assert!(after_input.unasked(7).is_none());
        // Input excuses one frame, not the one after.
        after_input.follow(&pictures("newer"), 7, LATER);
        assert!(after_input.unasked(7).is_some());

        let mut asked_before_the_change = after_old(LATER);
        asked_before_the_change.follow(&pictures("new"), 8, LATER);
        assert!(asked_before_the_change.unasked(8).is_none());

        let mut same = after_old(LATER);
        same.follow(&pictures("old"), 7, LATER);
        assert!(same.unasked(7).is_none());
    }

    #[test]
    fn requests_of_other_threads_are_counted() {
        let ctx = egui::Context::default();
        let repaints = Repaints::default();
        repaints.listen(&ctx, Arc::default());
        ctx.request_repaint();
        assert_eq!(repaints.count(), 0);
        let elsewhere = ctx.clone();
        std::thread::spawn(move || elsewhere.request_repaint_after(LATER))
            .join()
            .unwrap();
        assert_eq!(repaints.count(), 1);
    }

    #[test]
    fn the_next_frame_is_told_to_a_millisecond() {
        assert_eq!(next_frame(Duration::ZERO), "drawn without pause");
        assert_eq!(next_frame(Duration::MAX), "not drawn again by itself");
        let nearly = Duration::from_micros(499_998);
        assert_eq!(next_frame(nearly), "drawn again after 500 ms");
    }
}
