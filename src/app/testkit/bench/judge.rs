//! Whether one build is slower than another, from what each printed: the
//! decision of `scripts/compare-bench.sh`.
//!
//! `frame_bench --judge <variation> <base> <new> [<base> <new>]`: each `base`
//! and `new` is what several runs printed. A case is slower when it is in
//! every pair given. Exits with 0, with 1 and the slower cases named, or with
//! 2 when the files do not allow a judgement.

use std::collections::BTreeMap;
use std::process::ExitCode;

use super::LINE_START;
use crate::bench_support::median_p95;

pub(super) const FLAG: &str = "--judge";
const SLOWER: u8 = 1;
const NO_JUDGEMENT: u8 = 2;
/// Slower by less than this never counts, however little a case varies.
const LEAST_PERCENT: f64 = 5.0;

/// By how much a case may differ from itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Allowed {
    percent: f64,
    /// And by at least this much: for a case so short that the percentage
    /// is within the clock's and the system's noise.
    floor_ms: f64,
}

impl Allowed {
    fn exceeded(self, base: f64, new: f64) -> bool {
        let percent = self.percent.max(LEAST_PERCENT);
        new > base * (1.0 + percent / 100.0) && new - base > self.floor_ms
    }
}

/// `<case> <percent> <floor in ms>` a line; `#` begins a comment.
fn variation(text: &str) -> Result<BTreeMap<String, Allowed>, String> {
    let mut all = BTreeMap::new();
    for line in text.lines() {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        let number = |word: &str| word.parse::<f64>().ok();
        match words.as_slice() {
            [] => {}
            [case, percent, floor] => {
                let (Some(percent), Some(floor_ms)) = (number(percent), number(floor)) else {
                    return Err(format!("not two numbers: {line:?}"));
                };
                all.insert((*case).to_owned(), Allowed { percent, floor_ms });
            }
            _ => return Err(format!("not `case percent floor_ms`: {line:?}")),
        }
    }
    Ok(all)
}

/// Each case's median of the medians in what the runs printed.
fn medians(printed: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut runs: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for line in printed.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [LINE_START, case, "median_ms", median, ..] = words.as_slice() {
            let median = median.parse().map_err(|_| format!("no number: {line:?}"))?;
            runs.entry((*case).to_owned()).or_default().push(median);
        }
    }
    if runs.is_empty() {
        return Err("there are no results".into());
    }
    let median = |(case, runs)| (case, median_p95(runs).0);
    Ok(runs.into_iter().map(median).collect())
}

/// The cases that are slower in every pair of `(base, new)` results, and a
/// table of the last pair.
fn judge(
    allowed: &BTreeMap<String, Allowed>,
    pairs: &[(String, String)],
) -> Result<(Vec<String>, String), String> {
    let mut slower: Option<Vec<String>> = None;
    let mut table = String::new();
    for (base, new) in pairs {
        let (base, new) = (medians(base)?, medians(new)?);
        if let Some(gone) = base.keys().find(|case| !new.contains_key(*case)) {
            return Err(format!("the new build has no result for {gone}"));
        }
        table = format!(
            "{:<16} {:>10} {:>10} {:>8}\n",
            "case", "base ms", "new ms", "change"
        );
        let mut these = Vec::new();
        for (case, new) in &new {
            let Some(base) = base.get(case) else {
                table += &format!("{case:<16} {:>10} {new:>10.4}   not in the base\n", "-");
                continue;
            };
            let change = (new / base - 1.0) * 100.0;
            let limit = allowed.get(case).copied().unwrap_or_default();
            let mut verdict = "";
            if limit.exceeded(*base, *new) {
                verdict = "  SLOWER";
                these.push(case.clone());
            }
            table += &format!("{case:<16} {base:>10.4} {new:>10.4} {change:>+7.1}%{verdict}\n");
        }
        if let Some(before) = slower {
            these.retain(|case| before.contains(case));
        }
        slower = Some(these);
    }
    let slower = slower.ok_or("no results to compare")?;
    Ok((slower, table))
}

pub(super) fn main(args: impl Iterator<Item = String>) -> ExitCode {
    let read = |path: &String| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let judged = || {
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
        judge(&variation(&read(allowed)?)?, &pairs)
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

    fn printed(case: &str, medians: &[f64]) -> String {
        let line = |m| format!("{LINE_START} {case} median_ms {m} p95_ms 9\n");
        medians.iter().map(line).collect()
    }

    fn slower(percent: f64, floor_ms: f64, pairs: &[(&[f64], &[f64])]) -> Vec<String> {
        let allowed = BTreeMap::from([("idle".to_owned(), Allowed { percent, floor_ms })]);
        let pairs: Vec<_> = pairs
            .iter()
            .map(|(base, new)| (printed("idle", base), printed("idle", new)))
            .collect();
        judge(&allowed, &pairs).unwrap().0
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

    #[test]
    fn missing_results_are_no_judgement_and_a_new_case_is_only_shown() {
        let none = BTreeMap::new();
        let pair = |base: String, new: String| judge(&none, &[(base, new)]);
        let one = printed("idle", &[1.0]);
        assert!(pair(String::new(), one.clone()).is_err());
        assert!(pair(one.clone(), String::new()).is_err());
        let both = one.clone() + &printed("typing", &[1.0]);
        assert!(pair(both.clone(), one.clone())
            .unwrap_err()
            .contains("typing"));
        let (slower, table) = pair(one, both).unwrap();
        assert!(
            slower.is_empty() && table.contains("not in the base"),
            "{table}"
        );
    }

    #[test]
    fn the_variation_file_is_read_or_refused() {
        let read = variation("# note\n\nidle 7 0.01 # why\n").unwrap();
        let expected = Allowed {
            percent: 7.0,
            floor_ms: 0.01,
        };
        assert_eq!(read, BTreeMap::from([("idle".to_owned(), expected)]));
        assert!(variation("idle 7").is_err());
        assert!(variation("idle seven 0").is_err());
    }
}
