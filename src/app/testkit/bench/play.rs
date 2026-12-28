//! One case, played frame by frame: what is timed is one whole frame as
//! eframe runs it, with the tessellation of every window.

use std::fmt;
use std::hint::black_box;
use std::str::FromStr;
use std::time::{Duration, Instant};

use super::cases::{Case, CASES};
use super::{FRAMES_VAR, LINE_START, RESULT_VAR};
use crate::app::testkit::child;
use crate::app::testkit::harness::Harness;
use crate::bench_support::median_p95;

/// Between two frames, on the app's clock: 60 a second.
const FRAME: Duration = Duration::from_millis(16);
const MILLIS_PER_SECOND: f64 = 1e3;

/// How many frames to play: the first ones only to warm up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app::testkit) struct Frames {
    pub(super) warm_up: usize,
    pub(super) timed: usize,
}

impl Frames {
    pub(super) const MEASURE: Frames = Frames {
        warm_up: 60,
        timed: 300,
    };
    /// Enough to see that a case works.
    pub(super) const CHECK: Frames = Frames {
        warm_up: 2,
        timed: 3,
    };
}

impl fmt::Display for Frames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.warm_up, self.timed)
    }
}

impl FromStr for Frames {
    type Err = String;

    fn from_str(text: &str) -> Result<Frames, String> {
        let wrong = || format!("not a number of frames: {text:?}");
        let (warm_up, timed) = text.split_once(',').ok_or_else(wrong)?;
        let number = |n: &str| n.parse().map_err(|_| wrong());
        Ok(Frames {
            warm_up: number(warm_up)?,
            timed: number(timed)?,
        })
    }
}

/// Runs the case called `name` in this process and writes its result.
pub(super) fn run(name: &str) -> Result<(), String> {
    let case = CASES.iter().find(|case| case.name == name);
    let case = case.ok_or_else(|| format!("there is no case {name}"))?;
    let frames: Frames = std::env::var(FRAMES_VAR).unwrap_or_default().parse()?;
    let result = std::env::var_os(RESULT_VAR).ok_or("no place for the result")?;
    let harness = child::set_up_app()?;
    let (times, _) = child::run_to_the_end(harness, |h| time(h, case, frames));
    let (median, p95) = median_p95(times?);
    let line = format!("{LINE_START} {name} median_ms {median:.4} p95_ms {p95:.4}");
    std::fs::write(result, line).map_err(|e| e.to_string())
}

/// What each timed frame of `case` took, in milliseconds.
fn time(h: &mut Harness, case: &Case, frames: Frames) -> Vec<f64> {
    let mut between = (case.set_up)(h);
    let mut times = Vec::with_capacity(frames.timed);
    for frame in 0..frames.warm_up + frames.timed {
        between(h, frame);
        let took = h.timed_frame();
        if frame >= frames.warm_up {
            times.push(took.as_secs_f64() * MILLIS_PER_SECOND);
        }
    }
    (case.check)(h, frames.warm_up + frames.timed);
    times
}

impl Harness {
    /// Draws the next frame and says how long the app and the tessellation
    /// of what it drew took. Nothing else is timed, and nothing looks at the
    /// frame: a case's `between` has had all there was to wait for.
    fn timed_frame(&mut self) -> Duration {
        self.let_pass(FRAME);
        self.look_again();
        let app = self.app_frame().expect("the app is running");
        let pixels_per_point = self.ctx().pixels_per_point();
        // Copied first: the harness keeps the shapes, eframe hands them on.
        let drawn: Vec<_> = self
            .windows()
            .open
            .iter()
            .map(|window| window.drawn.shapes.clone())
            .collect();
        let started = Instant::now();
        for shapes in drawn {
            black_box(self.ctx().tessellate(shapes, pixels_per_point));
        }
        app + started.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_of_frames_crosses_to_the_cases_process() {
        for frames in [Frames::CHECK, Frames::MEASURE] {
            assert_eq!(frames.to_string().parse(), Ok(frames));
        }
        for wrong in ["", "3", "3,x", "x,3"] {
            assert!(wrong.parse::<Frames>().is_err(), "{wrong:?}");
        }
    }
}
