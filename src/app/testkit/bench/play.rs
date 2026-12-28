//! One case, played frame by frame: what is timed is one whole frame as
//! eframe runs it, with the tessellation of every window.

use std::fmt;
use std::hint::black_box;
use std::str::FromStr;

use super::cases::{Case, CASES};
use super::figures::Figures;
use super::{FRAMES_VAR, RESULT_VAR};
use crate::app::testkit::child;
use crate::app::testkit::harness::{Harness, FRAME};
use crate::app::testkit::meter::{self, Cost};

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
    let (costs, _) = child::run_to_the_end(harness, |h| time(h, case, frames));
    let figures = Figures::of_frames(&costs?);
    // A frame always allocates: a count of nought is no count.
    if figures.allocations == 0.0 {
        return Err("no allocations were counted".into());
    }
    std::fs::write(result, figures.line(name)).map_err(|e| e.to_string())
}

/// What each timed frame of `case` cost.
fn time(h: &mut Harness, case: &Case, frames: Frames) -> Vec<Cost> {
    let mut between = (case.set_up)(h);
    let mut costs = Vec::with_capacity(frames.timed);
    for frame in 0..frames.warm_up + frames.timed {
        between(h, frame);
        let cost = h.timed_frame();
        if frame >= frames.warm_up {
            costs.push(cost);
        }
    }
    (case.check)(h, frames.warm_up + frames.timed);
    costs
}

impl Harness {
    /// Draws the next frame and says what the app and the tessellation of
    /// what it drew cost. Nothing else is measured, and nothing looks at the
    /// frame: a case's `between` has had all there was to wait for.
    fn timed_frame(&mut self) -> Cost {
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
        let ((), tessellation) = meter::measure(|| {
            for shapes in drawn {
                black_box(self.ctx().tessellate(shapes, pixels_per_point));
            }
        });
        app + tessellation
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
