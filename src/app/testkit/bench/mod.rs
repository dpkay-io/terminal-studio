//! How long a whole frame of the app takes (`tests/frame_bench.rs`), so that
//! a change to how the app is put together shows whether it made it slower.
//!
//! The app is driven as in a scenario: each case ([`cases`]) runs in a
//! process of its own with fake shells and a scratch folder ([`play`]).
//! `scripts/compare-bench.sh` compares two builds, and [`judge`] decides.

mod cases;
mod figures;
mod judge;
mod play;

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use super::meter::{self, AllocationCounter};
use super::{child, fake_shell, runner};
use cases::{Case, CASES};
pub(super) use play::Frames;

/// Set for the process of one case: its name, how many frames to play, and
/// where to write what they took.
const CASE_VAR: &str = "TS_BENCH_CASE";
const FRAMES_VAR: &str = "TS_BENCH_FRAMES";
const RESULT_VAR: &str = "TS_BENCH_RESULT";
/// Begins the one line a case's result is, for [`judge`] to find.
const LINE_START: &str = "frame_bench";
/// Before a case's name in the name of its scratch folder: no scenario's
/// begins like this.
const SCRATCH_PREFIX: &str = "frame_bench_";
const RUN_WITH: &str =
    "cargo test --release --features testkit --test frame_bench -- --bench [case...]";

#[derive(Debug, PartialEq)]
struct Options {
    /// Only cases whose name contains one of these; all of them if none.
    filters: Vec<String>,
    frames: Frames,
}

impl Options {
    /// `--bench`, as `cargo bench` passes it too, measures; without it each
    /// case plays a few frames only, to show that it still works.
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
        let mut options = Options {
            filters: Vec::new(),
            frames: Frames::CHECK,
        };
        for arg in args {
            match arg.as_str() {
                "--bench" => options.frames = Frames::MEASURE,
                flag if flag.starts_with('-') => {
                    return Err(format!("unknown option {flag}; there is {RUN_WITH}"));
                }
                _ => options.filters.push(arg),
            }
        }
        Ok(options)
    }
}

/// The benchmark program: a shell, one case, a comparison or all the cases,
/// by how it was started. `work` is a folder for this build's own output.
pub fn main(work: &Path, counter: AllocationCounter) -> ExitCode {
    meter::count_with(counter);
    if let Some(code) = fake_shell::run_if_started_as_one() {
        return code;
    }
    let mut args = std::env::args().skip(1).peekable();
    let done = if let Ok(name) = std::env::var(CASE_VAR) {
        child::exit_with_the_parent();
        play::run(&name)
    } else if args.next_if(|arg| arg == judge::FLAG).is_some() {
        return judge::main(args);
    } else {
        measure_all(&work.join(LINE_START), args)
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the cases asked for, one after another so that none slows another,
/// and prints each one's result.
fn measure_all(work: &Path, args: impl Iterator<Item = String>) -> Result<(), String> {
    let options = Options::parse(args)?;
    let name = |case: &Case| case.name.to_owned();
    let chosen = runner::choose(&options.filters, CASES, name, "case")?;
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let mut failed = Vec::new();
    for case in chosen {
        match measure(work, case, options.frames) {
            Ok(line) => println!("{line}"),
            Err(why) => {
                println!("FAILED {}: {why}", case.name);
                failed.push(case.name);
            }
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("failed: {}", failed.join(", ")))
    }
}

/// One case, in a process of its own: its result's line.
fn measure(work: &Path, case: &Case, frames: Frames) -> Result<String, String> {
    let result = work.join(format!("{}.result", case.name));
    let said = result.with_extension("log");
    std::fs::write(&result, "").map_err(|e| format!("{}: {e}", result.display()))?;
    let vars = [
        (CASE_VAR, OsString::from(case.name)),
        (FRAMES_VAR, frames.to_string().into()),
        (RESULT_VAR, result.clone().into()),
    ];
    let scratch = runner::run_in_scratch(&format!("{SCRATCH_PREFIX}{}", case.name), &vars, &said)?;
    scratch.remove().map_err(|e| format!("its folder: {e}"))?;
    match std::fs::read_to_string(&result) {
        Ok(line) if !line.is_empty() => Ok(line),
        _ => Err(format!("it left no result; see {}", said.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn only_bench_measures() {
        let quick = parse(&[]).unwrap();
        assert_eq!(quick.frames, Frames::CHECK);
        let full = parse(&["idle", "--bench"]).unwrap();
        assert_eq!(
            (full.filters, full.frames),
            (vec!["idle".into()], Frames::MEASURE)
        );
        assert!(parse(&["--benhc"]).unwrap_err().contains("--benhc"));
    }

    #[test]
    fn a_case_is_chosen_by_part_of_its_name() {
        let name = |case: &Case| case.name.to_owned();
        let chosen = |filter: &str| {
            let filters = [filter.to_owned()];
            let chosen = runner::choose(&filters, CASES, name, "case")?;
            Ok::<_, String>(chosen.iter().map(|c| c.name).collect::<Vec<_>>())
        };
        assert_eq!(chosen("tab"), Ok(vec!["fifty_tabs"]));
        assert!(chosen("nothing").unwrap_err().contains("no case"));
    }
}
