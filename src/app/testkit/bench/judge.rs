//! Whether one build is slower than another, from what each printed: the
//! decision of `scripts/compare-bench.sh`.
//!
//! `frame_bench --judge <runs> <variation> <base> <new> [<base> <new>]`: each
//! `base` and `new` is what `runs` runs printed. A case is slower when its
//! time, or its allocations, are higher in every pair given. Exits with 0,
//! with 1 and the slower cases named, or with 2 when the files do not allow a
//! judgement.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use super::figures::Figures;

pub(super) const FLAG: &str = "--judge";
const SLOWER: u8 = 1;
const NO_JUDGEMENT: u8 = 2;
/// Higher by less than this never counts, however little a case varies.
const LEAST_PERCENT: f64 = 5.0;
/// Nor do this many allocations more a frame, or fewer.
const LEAST_ALLOCATIONS: f64 = 10.0;
/// Worth a warning while the median is as it was: a cost that only some
/// frames have. Both vary more than the median does.
const MEAN_WARNING_PERCENT: f64 = 10.0;
const P95_WARNING_PERCENT: f64 = 25.0;

/// By how much a case may differ from itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Allowed {
    percent: f64,
    /// And by at least this much: for a case so short that the percentage
    /// is within the clock's and the system's noise.
    floor_ms: f64,
    allocation_percent: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Measure {
    Time,
    Allocations,
}

impl Measure {
    fn name(self) -> &'static str {
        match self {
            Measure::Time => "time",
            Measure::Allocations => "allocations",
        }
    }
}

/// Whether `new` is above `base` by more than `percent` (at least
/// [`LEAST_PERCENT`]) and by more than `floor`.
fn rose(base: f64, new: f64, percent: f64, floor: f64) -> bool {
    new > base * (1.0 + percent.max(LEAST_PERCENT) / 100.0) && new - base > floor
}

fn change(base: f64, new: f64) -> f64 {
    (new / base - 1.0) * 100.0
}

impl Allowed {
    /// In what `new` is slower than `base`.
    fn exceeded(self, base: Figures, new: Figures) -> Vec<Measure> {
        let time = rose(base.median_ms, new.median_ms, self.percent, self.floor_ms);
        let allocations = rose(
            base.allocations,
            new.allocations,
            self.allocation_percent,
            LEAST_ALLOCATIONS,
        );
        [(Measure::Time, time), (Measure::Allocations, allocations)]
            .into_iter()
            .filter_map(|(measure, more)| more.then_some(measure))
            .collect()
    }

    /// What rose by a lot although the median did not: no failure, but a
    /// reader should know.
    fn warnings(self, base: Figures, new: Figures) -> Vec<String> {
        if self.exceeded(base, new).contains(&Measure::Time) {
            return Vec::new();
        }
        [
            ("mean", base.mean_ms, new.mean_ms, MEAN_WARNING_PERCENT),
            (
                "95th percentile",
                base.p95_ms,
                new.p95_ms,
                P95_WARNING_PERCENT,
            ),
        ]
        .into_iter()
        .filter(|&(_, base, new, percent)| {
            rose(base, new, percent.max(self.percent), self.floor_ms)
        })
        .map(|(name, base, new, _)| {
            let change = change(base, new);
            format!("the {name} rose {change:.1} % while the median did not")
        })
        .collect()
    }
}

/// `<case> <percent> <floor in ms> <allocations percent>` a line; `#` begins
/// a comment.
fn variation(text: &str) -> Result<BTreeMap<String, Allowed>, String> {
    let mut all = BTreeMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        let number = |word: &str| {
            let number = word.parse::<f64>().ok();
            number.filter(|n| n.is_finite() && *n >= 0.0)
        };
        match words.as_slice() {
            [] => {}
            [case, percent, floor, allocations] => {
                let (Some(percent), Some(floor_ms), Some(allocation_percent)) =
                    (number(percent), number(floor), number(allocations))
                else {
                    return Err(format!("not three numbers of nought or more: {line:?}"));
                };
                let allowed = Allowed {
                    percent,
                    floor_ms,
                    allocation_percent,
                };
                all.insert((*case).to_owned(), allowed);
            }
            _ => {
                return Err(format!(
                    "not `case percent floor_ms allocation_percent`: {line:?}"
                ))
            }
        }
    }
    Ok(all)
}

/// Each case's figures: the median of its `runs` results in `printed`.
fn medians(printed: &str, runs: usize) -> Result<BTreeMap<String, Figures>, String> {
    let mut all: BTreeMap<String, Vec<Figures>> = BTreeMap::new();
    for result in printed.lines().filter_map(Figures::parse) {
        let (case, figures) = result?;
        all.entry(case.to_owned()).or_default().push(figures);
    }
    if all.is_empty() {
        return Err("there are no results".into());
    }
    if let Some((case, got)) = all.iter().find(|(_, got)| got.len() != runs) {
        let got = got.len();
        return Err(format!("{case} has {got} results, not {runs}"));
    }
    let median = |(case, runs): (String, Vec<Figures>)| (case, Figures::median_of(&runs));
    Ok(all.into_iter().map(median).collect())
}

fn row(case: &str, build: &str, figures: Figures) -> String {
    let Figures {
        median_ms,
        mean_ms,
        p95_ms,
        allocations,
        bytes,
    } = figures;
    format!(
        "{case:<16} {build:<6} {median_ms:>10.4} {mean_ms:>10.4} {p95_ms:>10.4} \
         {allocations:>12.0} {bytes:>10.0}\n"
    )
}

fn change_row(base: Figures, new: Figures, slower: &[Measure]) -> String {
    let percent = |base, new| format!("{:+.1}%", change(base, new));
    let mut verdict = String::new();
    if !slower.is_empty() {
        let names: Vec<_> = slower.iter().map(|measure| measure.name()).collect();
        verdict = format!("  SLOWER: {}", names.join(", "));
    }
    format!(
        "{:<16} {:<6} {:>10} {:>10} {:>10} {:>12} {:>10}{verdict}\n",
        "",
        "change",
        percent(base.median_ms, new.median_ms),
        percent(base.mean_ms, new.mean_ms),
        percent(base.p95_ms, new.p95_ms),
        percent(base.allocations, new.allocations),
        percent(base.bytes, new.bytes),
    )
}

/// The cases that are slower in every pair of `(base, new)` results, and a
/// table of the last pair with its warnings.
fn judge(
    allowed: &BTreeMap<String, Allowed>,
    runs: usize,
    pairs: &[(String, String)],
) -> Result<(Vec<String>, String), String> {
    let mut slower: Option<BTreeSet<(String, Measure)>> = None;
    let mut table = String::new();
    for (base, new) in pairs {
        let (base, new) = (medians(base, runs)?, medians(new, runs)?);
        if let Some(gone) = base.keys().find(|case| !new.contains_key(*case)) {
            return Err(format!("the new build has no result for {gone}"));
        }
        let mut before = slower.iter().flatten();
        if let Some((gone, _)) = before.find(|(case, _)| !base.contains_key(case)) {
            return Err(format!("{gone} was slower and was not measured again"));
        }
        table = format!(
            "{:<16} {:<6} {:>10} {:>10} {:>10} {:>12} {:>10}\n",
            "case", "build", "median ms", "mean ms", "p95 ms", "allocations", "bytes"
        );
        let mut warnings = String::new();
        let mut these = BTreeSet::new();
        for (case, &new) in &new {
            let Some(&base) = base.get(case) else {
                table += &row(case, "new", new);
                table += &format!("{:<16} not in the base\n", "");
                continue;
            };
            let limit = allowed.get(case).copied().unwrap_or_default();
            let exceeded = limit.exceeded(base, new);
            table += &row(case, "base", base);
            table += &row("", "new", new);
            table += &change_row(base, new, &exceeded);
            for warning in limit.warnings(base, new) {
                warnings += &format!("warning: {case}: {warning}\n");
            }
            these.extend(exceeded.into_iter().map(|measure| (case.clone(), measure)));
        }
        table += &warnings;
        if let Some(before) = slower {
            these.retain(|one| before.contains(one));
        }
        slower = Some(these);
    }
    let mut slower: Vec<String> = slower
        .ok_or("no results to compare")?
        .into_iter()
        .map(|(case, _)| case)
        .collect();
    slower.dedup();
    Ok((slower, table))
}

pub(super) fn main(mut args: impl Iterator<Item = String>) -> ExitCode {
    let read = |path: &String| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let judged = || {
        let runs = args.next().and_then(|runs| runs.parse().ok());
        let runs = runs.ok_or("no number of runs")?;
        let paths: Vec<String> = args.collect();
        let [allowed, results @ ..] = paths.as_slice() else {
            return Err("no files".to_owned());
        };
        let (pairs, rest) = results.as_chunks::<2>();
        if !rest.is_empty() {
            return Err("results come in pairs: base and new".to_owned());
        }
        let pairs = pairs
            .iter()
            .map(|[base, new]| Ok((read(base)?, read(new)?)))
            .collect::<Result<Vec<_>, String>>()?;
        judge(&variation(&read(allowed)?)?, runs, &pairs)
    };
    match judged() {
        Ok((slower, table)) => {
            print!("{table}");
            if slower.is_empty() {
                ExitCode::SUCCESS
            } else {
                println!("slower: {}", slower.join(" "));
                ExitCode::from(SLOWER)
            }
        }
        Err(why) => {
            eprintln!("can't judge: {why}");
            ExitCode::from(NO_JUDGEMENT)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run's figures where median, mean and 95th percentile are one.
    fn flat(ms: f64) -> Figures {
        Figures {
            median_ms: ms,
            mean_ms: ms,
            p95_ms: ms,
            allocations: 1000.0,
            bytes: 5000.0,
        }
    }

    fn printed(case: &str, runs: &[Figures]) -> String {
        runs.iter().map(|run| run.line(case) + "\n").collect()
    }

    fn allowed(percent: f64, floor_ms: f64) -> Allowed {
        Allowed {
            percent,
            floor_ms,
            allocation_percent: 0.0,
        }
    }

    fn judged(allowed: Allowed, pairs: &[(&[Figures], &[Figures])]) -> (Vec<String>, String) {
        let runs = pairs[0].0.len();
        let allowed = BTreeMap::from([("idle".to_owned(), allowed)]);
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(base, new)| (printed("idle", base), printed("idle", new)))
            .collect();
        judge(&allowed, runs, &pairs).unwrap()
    }

    fn slower(percent: f64, floor_ms: f64, pairs: &[(&[f64], &[f64])]) -> Vec<String> {
        let flat = |times: &[f64]| times.iter().map(|&ms| flat(ms)).collect::<Vec<_>>();
        let pairs: Vec<_> = pairs.iter().map(|(b, n)| (flat(b), flat(n))).collect();
        let pairs: Vec<_> = pairs.iter().map(|(b, n)| (&b[..], &n[..])).collect();
        judged(allowed(percent, floor_ms), &pairs).0
    }

    #[test]
    fn the_median_of_the_runs_counts_not_one_outlier() {
        assert!(slower(0.0, 0.0, &[(&[1.0, 1.0, 1.0], &[1.0, 9.0, 1.0])]).is_empty());
        assert_eq!(
            slower(0.0, 0.0, &[(&[1.0, 1.0, 9.0], &[2.0, 2.0, 1.0])]),
            ["idle"]
        );
    }

    #[test]
    fn the_larger_of_five_percent_and_the_variation_is_allowed() {
        assert!(slower(1.0, 0.0, &[(&[1.0], &[1.04])]).is_empty());
        assert_eq!(slower(1.0, 0.0, &[(&[1.0], &[1.06])]), ["idle"]);
        assert!(slower(10.0, 0.0, &[(&[1.0], &[1.09])]).is_empty());
        assert_eq!(slower(10.0, 0.0, &[(&[1.0], &[1.11])]), ["idle"]);
    }

    #[test]
    fn under_the_floor_no_percentage_counts() {
        assert!(slower(0.0, 0.02, &[(&[0.05], &[0.06])]).is_empty());
        assert_eq!(slower(0.0, 0.02, &[(&[0.05], &[0.08])]), ["idle"]);
    }

    #[test]
    fn slower_twice_is_slower_once_is_not() {
        let (fast, slow): (&[f64], &[f64]) = (&[1.0], &[2.0]);
        assert_eq!(slower(0.0, 0.0, &[(fast, slow), (fast, slow)]), ["idle"]);
        assert!(slower(0.0, 0.0, &[(fast, slow), (fast, fast)]).is_empty());
        assert!(slower(0.0, 0.0, &[(fast, fast), (fast, slow)]).is_empty());
    }

    fn allocating(allocations: f64) -> Figures {
        Figures {
            allocations,
            ..flat(1.0)
        }
    }

    #[test]
    fn more_allocations_are_slower_though_the_time_is_the_same() {
        let verdict = |base: f64, new: f64| {
            let (base, new) = (&[allocating(base)], &[allocating(new)]);
            judged(allowed(0.0, 0.0), &[(base, new), (base, new)])
        };
        let (slower, table) = verdict(1000.0, 1060.0);
        assert_eq!(slower, ["idle"], "{table}");
        assert!(table.contains("SLOWER: allocations"), "{table}");
        assert!(verdict(1000.0, 1050.0).0.is_empty(), "within 5 %");
        assert!(verdict(100.0, 110.0).0.is_empty(), "under the floor");
        assert_eq!(verdict(100.0, 111.0).0, ["idle"]);
    }

    #[test]
    fn a_case_that_varies_in_its_allocations_is_allowed_that() {
        let varying = Allowed {
            allocation_percent: 8.0,
            ..allowed(0.0, 0.0)
        };
        let base = &[allocating(1000.0)];
        let (slower, _) = judged(varying, &[(base, &[allocating(1070.0)])]);
        assert!(slower.is_empty());
    }

    #[test]
    fn slower_in_one_thing_and_then_in_another_is_not_slower_twice() {
        let base = &[allocating(1000.0)];
        let more = &[allocating(2000.0)];
        let late = &[flat(2.0)];
        let (slower, _) = judged(allowed(0.0, 0.0), &[(base, more), (base, late)]);
        assert!(slower.is_empty());
    }

    #[test]
    fn a_cost_only_some_frames_have_is_warned_of() {
        let base = &[flat(1.0)];
        let warned = |new: Figures| judged(allowed(0.0, 0.0), &[(base, &[new])]);
        let (slower, table) = warned(Figures {
            mean_ms: 1.2,
            p95_ms: 2.0,
            ..flat(1.0)
        });
        assert!(slower.is_empty());
        assert!(
            table.contains("warning: idle: the mean rose 20.0 %"),
            "{table}"
        );
        assert!(
            table.contains("warning: idle: the 95th percentile rose 100.0 %"),
            "{table}"
        );
        let (_, table) = warned(Figures {
            mean_ms: 1.09,
            p95_ms: 1.2,
            ..flat(1.0)
        });
        assert!(!table.contains("warning"), "{table}");
        let (_, table) = warned(flat(2.0));
        assert!(
            !table.contains("warning"),
            "the median says it already: {table}"
        );
    }

    #[test]
    fn missing_results_are_no_judgement_and_a_new_case_is_only_shown() {
        let none = BTreeMap::new();
        let pair = |base: &str, new: &str| judge(&none, 1, &[(base.into(), new.into())]);
        let one = printed("idle", &[flat(1.0)]);
        assert!(pair("", &one).is_err());
        assert!(pair(&one, "").is_err());
        let both = one.clone() + &printed("typing", &[flat(1.0)]);
        assert!(pair(&both, &one).unwrap_err().contains("typing"));
        let (slower, table) = pair(&one, &both).unwrap();
        assert!(
            slower.is_empty() && table.contains("not in the base"),
            "{table}"
        );
        // Slower once, and not measured again.
        let slow = one.clone() + &printed("typing", &[flat(2.0)]);
        let refused = judge(&none, 1, &[(both, slow), (one.clone(), one)]);
        assert!(refused.unwrap_err().contains("typing"));
    }

    #[test]
    fn a_case_with_another_number_of_results_is_no_judgement() {
        let none = BTreeMap::new();
        let two = printed("idle", &[flat(1.0), flat(1.0)]);
        let one = printed("idle", &[flat(1.0)]);
        let three = two.clone() + &one;
        for (base, new) in [(&one, &two), (&two, &one), (&two, &three)] {
            let judged = judge(&none, 2, &[(base.clone(), new.clone())]);
            assert!(judged.unwrap_err().contains("idle has"));
        }
        assert!(judge(&none, 2, &[(two.clone(), two)]).is_ok());
    }

    #[test]
    fn a_number_that_is_not_finite_is_refused() {
        for wrong in [
            "idle 9 nan 0",
            "idle inf 0 0",
            "idle -1 0 0",
            "idle 9 -0.01 0",
        ] {
            assert!(variation(wrong).is_err(), "{wrong:?}");
        }
        for wrong in ["idle 9 0 nan", "idle 9 0 -1"] {
            assert!(variation(wrong).is_err(), "{wrong:?}");
        }
        for ms in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            assert!(medians(&printed("idle", &[flat(ms)]), 1).is_err(), "{ms}");
        }
    }

    #[test]
    fn the_variation_file_is_read_or_refused() {
        let read = variation("# note\n\nidle 7 0.01 2 # why\n").unwrap();
        let expected = Allowed {
            percent: 7.0,
            floor_ms: 0.01,
            allocation_percent: 2.0,
        };
        assert_eq!(read, BTreeMap::from([("idle".to_owned(), expected)]));
        assert!(variation("idle 7 0").is_err());
        assert!(variation("idle seven 0 0").is_err());
    }
}
