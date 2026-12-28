//! What one run of one case says: the line it prints and the judge reads.

use super::LINE_START;
use crate::app::testkit::meter::Cost;
use crate::bench_support::median_p95;

const MILLIS_PER_SECOND: f64 = 1e3;
const COUNT: usize = 5;
const NAMES: [&str; COUNT] = ["median_ms", "mean_ms", "p95_ms", "allocations", "bytes"];

/// Of one frame: the times in milliseconds, then what the main thread
/// allocated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Figures {
    pub(super) median_ms: f64,
    /// And these two, for a cost that only some frames have.
    pub(super) mean_ms: f64,
    pub(super) p95_ms: f64,
    /// The median frame's.
    pub(super) allocations: f64,
    pub(super) bytes: f64,
}

impl Figures {
    fn values(self) -> [f64; COUNT] {
        [
            self.median_ms,
            self.mean_ms,
            self.p95_ms,
            self.allocations,
            self.bytes,
        ]
    }

    fn of_values([median_ms, mean_ms, p95_ms, allocations, bytes]: [f64; COUNT]) -> Figures {
        Figures {
            median_ms,
            mean_ms,
            p95_ms,
            allocations,
            bytes,
        }
    }

    /// Of the frames that cost `frames`, which are not empty.
    pub(super) fn of_frames(frames: &[Cost]) -> Figures {
        let of = |figure: fn(&Cost) -> f64| frames.iter().map(figure).collect::<Vec<_>>();
        let times = of(|c| c.time.as_secs_f64() * MILLIS_PER_SECOND);
        let mean_ms = times.iter().sum::<f64>() / times.len() as f64;
        let (median_ms, p95_ms) = median_p95(times);
        Figures {
            median_ms,
            mean_ms,
            p95_ms,
            allocations: median_p95(of(|c| c.allocations.count as f64)).0,
            bytes: median_p95(of(|c| c.allocations.bytes as f64)).0,
        }
    }

    /// Each figure's median over `runs`, which are not empty.
    pub(super) fn median_of(runs: &[Figures]) -> Figures {
        Figures::of_values(std::array::from_fn(|i| {
            median_p95(runs.iter().map(|run| run.values()[i]).collect()).0
        }))
    }

    pub(super) fn line(self, case: &str) -> String {
        let mut line = format!("{LINE_START} {case}");
        for (name, value) in NAMES.iter().zip(self.values()) {
            line += &format!(" {name} {value:.4}");
        }
        line
    }

    /// The case and its figures; `None` for a line that is no result. A
    /// figure that nothing can be compared with is an error: not a number,
    /// endless, or not above nought.
    pub(super) fn parse(line: &str) -> Option<Result<(&str, Figures), String>> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [LINE_START, case, figures @ ..] = words.as_slice() else {
            return None;
        };
        let wrong = || format!("not a result: {line:?}");
        let values = || -> Option<[f64; COUNT]> {
            let (pairs, rest) = figures.as_chunks::<2>();
            let pairs: &[[&str; 2]; COUNT] = pairs.try_into().ok()?;
            let mut values = [0.0; COUNT];
            for ((value, [name, text]), expected) in values.iter_mut().zip(pairs).zip(NAMES) {
                *value = text.parse().ok().filter(|v: &f64| v.is_finite())?;
                if *name != expected || *value <= 0.0 {
                    return None;
                }
            }
            rest.is_empty().then_some(values)
        };
        Some(
            values()
                .ok_or_else(wrong)
                .map(|v| (*case, Figures::of_values(v))),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::app::testkit::meter::Allocations;

    fn frame(millis: u64, count: u64) -> Cost {
        Cost {
            time: Duration::from_millis(millis),
            allocations: Allocations {
                count,
                bytes: count * 10,
            },
        }
    }

    #[test]
    fn the_mean_shows_what_only_some_frames_cost() {
        let mut frames = vec![frame(1, 5); 99];
        frames.push(frame(101, 105));
        let figures = Figures::of_frames(&frames);
        assert_eq!((figures.median_ms, figures.p95_ms), (1.0, 1.0));
        assert_eq!(figures.mean_ms, 2.0);
        assert_eq!((figures.allocations, figures.bytes), (5.0, 50.0));
    }

    #[test]
    fn a_line_is_read_as_it_was_written() {
        let figures = Figures::of_values([0.5, 0.75, 1.0, 12.0, 340.0]);
        let line = figures.line("idle");
        assert_eq!(Figures::parse(&line), Some(Ok(("idle", figures))));
        assert_eq!(Figures::parse("round 1 of 5"), None);
    }

    #[test]
    fn a_figure_nothing_compares_with_is_refused() {
        let line = Figures::of_values([0.5, 0.75, 1.0, 12.0, 340.0]).line("idle");
        for right in ["0.5000", "0.7500", "1.0000", "12.0000", "340.0000"] {
            for wrong in ["nan", "inf", "-1", "0", "x"] {
                let line = line.replacen(right, wrong, 1);
                let read = Figures::parse(&line).expect("still a result's line");
                assert!(read.is_err(), "{line}");
            }
        }
        for line in [
            line.replace(" bytes 340.0000", ""),
            line.replace("mean_ms", "average_ms"),
            line.clone() + " more 1",
        ] {
            assert!(Figures::parse(&line).expect("a result").is_err(), "{line}");
        }
    }

    #[test]
    fn each_figure_has_its_own_median_over_the_runs() {
        let runs = [
            Figures::of_values([1.0, 9.0, 1.0, 2.0, 7.0]),
            Figures::of_values([2.0, 1.0, 9.0, 3.0, 5.0]),
            Figures::of_values([9.0, 2.0, 2.0, 1.0, 6.0]),
        ];
        let expected = Figures::of_values([2.0, 2.0, 2.0, 2.0, 6.0]);
        assert_eq!(Figures::median_of(&runs), expected);
    }
}
