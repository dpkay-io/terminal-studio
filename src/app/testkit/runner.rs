//! The parent process: runs each scenario in a process of its own, several
//! at once, and compares what they recorded with the checked-in recordings.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::child::{FEATURES, RECORDING_VAR, SCENARIO_VAR, THE_END};
use super::scenarios::coverage_of_features;
use super::scratch::Scratch;
use super::{diff, scenarios, Play, Scenario};

const EXTENSION: &str = "txt";
const HOW_TO_RECORD: &str = "cargo test --features testkit --test scenarios -- <name> --record";

/// A scenario has its own limits; this one is for a process that hangs.
const HANG_LIMIT: Duration = Duration::from_secs(300);
const LOOK_AGAIN: Duration = Duration::from_millis(5);

#[derive(Debug, PartialEq)]
struct Options {
    /// Only scenarios whose `<area>/<name>` contains one of these; all of
    /// them if there is none.
    filters: Vec<String>,
    /// Keep what is recorded as the new recordings.
    record: bool,
    /// Run each scenario this often; every run must record the same.
    repeat: usize,
}

impl Options {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
        let mut options = Options {
            filters: Vec::new(),
            record: false,
            repeat: 1,
        };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--record" => options.record = true,
                "--repeat" => {
                    let times = args.next().and_then(|n| n.parse().ok());
                    options.repeat = times
                        .filter(|&n| n > 0)
                        .ok_or("--repeat needs a number from 1")?;
                }
                flag if flag.starts_with('-') => {
                    return Err(format!(
                        "unknown option {flag}; there are [filter...] [--record] [--repeat N]"
                    ));
                }
                filter => options.filters.push(filter.into()),
            }
        }
        Ok(options)
    }

    /// The scenarios asked for.
    fn choose<'a>(&self, all: &'a [Scenario]) -> Result<Vec<&'a Scenario>, String> {
        choose(&self.filters, all, Scenario::id, "scenario")
    }
}

/// Those of `all` (each a `what`, with a name) that one of `filters` is part
/// of the name of, or all without filters. An error if there is none, or none
/// for one of the filters: nothing tested is no success.
pub(super) fn choose<'a, T>(
    filters: &[String],
    all: &'a [T],
    name: impl Fn(&T) -> String,
    what: &str,
) -> Result<Vec<&'a T>, String> {
    let finds = |filter: &String| all.iter().any(|one| name(one).contains(filter));
    if let Some(wrong) = filters.iter().find(|filter| !finds(filter)) {
        return Err(format!("no {what} has {wrong:?} in its name"));
    }
    let asked = |one: &&T| filters.is_empty() || filters.iter().any(|f| name(one).contains(f));
    let chosen: Vec<&T> = all.iter().filter(asked).collect();
    if chosen.is_empty() {
        return Err(format!("there are no {what}s"));
    }
    Ok(chosen)
}

/// Runs what the command line asks for. `recordings` is this system's folder
/// of recordings, `work` where to put what this run records.
pub(super) fn run(recordings: &Path, work: &Path) -> ExitCode {
    let started = Instant::now();
    let all = scenarios::all();
    let options = Options::parse(std::env::args().skip(1));
    let asked_for = options.and_then(|options| {
        let chosen = options.choose(&all)?;
        Ok((options, chosen))
    });
    let (options, chosen) = match asked_for {
        Ok(asked_for) => asked_for,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let runner = Runner {
        recordings,
        actual: &work.join(super::OS_FOLDER),
        options: &options,
    };
    let mut failed = runner.play_all(&chosen);
    if options.filters.is_empty() {
        for orphan in orphans(recordings, &all) {
            println!("FAILED {orphan}: this recording has no scenario; delete it");
            failed += 1;
        }
        for missing in coverage_of_features::missing(&runner.features(&chosen)) {
            println!("FAILED coverage_of_features: {missing}");
            failed += 1;
        }
    }
    println!(
        "\nscenarios: {} run {} times each, {failed} failed, in {:.1} s",
        chosen.len(),
        options.repeat,
        started.elapsed().as_secs_f32()
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

struct Runner<'a> {
    recordings: &'a Path,
    actual: &'a Path,
    options: &'a Options,
}

impl Runner<'_> {
    /// Plays them on half the processors, rounded up: each also has the
    /// app's threads and its shells. How many failed.
    fn play_all(&self, scenarios: &[&Scenario]) -> usize {
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
        let jobs = processors.div_ceil(2).clamp(1, scenarios.len().max(1));
        let next = AtomicUsize::new(0);
        let failed = AtomicUsize::new(0);
        let printing = Mutex::new(());
        std::thread::scope(|scope| {
            for _ in 0..jobs {
                scope.spawn(|| {
                    while let Some(scenario) = scenarios.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let started = Instant::now();
                        let result = self.play(scenario);
                        let took = started.elapsed().as_secs_f32();
                        let _one_at_a_time = printing.lock();
                        let id = scenario.id();
                        match result {
                            Ok(done) => println!("{done} {id} ({took:.1} s)"),
                            Err(why) => {
                                failed.fetch_add(1, Ordering::Relaxed);
                                println!("FAILED {id} ({took:.1} s)\n{why}");
                            }
                        }
                    }
                });
            }
        });
        failed.into_inner()
    }

    /// What the scenarios that ran did, all together.
    fn features(&self, scenarios: &[&Scenario]) -> BTreeSet<String> {
        let file = |s: &&Scenario| self.actual.join(format!("{}.{FEATURES}", s.id()));
        let texts = scenarios
            .iter()
            .filter_map(|s| std::fs::read_to_string(file(s)).ok());
        texts
            .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
            .collect()
    }

    /// Plays one scenario as often as asked. What was done, or why it
    /// failed.
    fn play(&self, scenario: &Scenario) -> Result<&'static str, String> {
        let file = format!("{}.{EXTENSION}", scenario.id());
        let recorded = self.recordings.join(&file);
        let mut first: Option<String> = None;
        for run in 1..=self.options.repeat {
            let actual = self.play_once(scenario, &file)?;
            match &first {
                None => first = Some(actual),
                Some(first) if *first == actual => {}
                Some(first) => {
                    return Err(format!(
                        "run {run} recorded something else than run 1:\n{}",
                        diff::explain(first, &actual)
                    ));
                }
            }
        }
        let actual = first.unwrap_or_default();
        if self.options.record {
            write(&recorded, &actual)?;
            return Ok("recorded");
        }
        match std::fs::read_to_string(&recorded) {
            Ok(expected) if expected == actual => Ok("ok"),
            Ok(expected) => Err(format!(
                "it does not match its recording:\n{}\nrecording: {}\nnow:       {}\n\
                 If this is meant to change: {HOW_TO_RECORD}",
                diff::explain(&expected, &actual),
                recorded.display(),
                self.actual.join(&file).display()
            )),
            Err(e) => Err(format!(
                "no recording {}: {e}\nTo make it: {HOW_TO_RECORD}",
                recorded.display()
            )),
        }
    }

    fn play_once(&self, scenario: &Scenario, file: &str) -> Result<String, String> {
        let actual = self.actual.join(file);
        write(&actual, "")?;
        if let Play::Alone(record) = scenario.run {
            static LEFT_BEHIND: Mutex<bool> = Mutex::new(false);
            let recording = play_alone(scenario.name, record, HANG_LIMIT, &LEFT_BEHIND)?;
            write(&actual, &recording)?;
            return Ok(recording);
        }
        let said = actual.with_extension("log");

        let vars = [
            (SCENARIO_VAR, OsString::from(scenario.id())),
            (RECORDING_VAR, actual.clone().into()),
        ];
        let scratch = run_in_scratch(scenario.name, &vars, &said)?;
        // A failed one's folder stays, to look into.
        scratch.remove().map_err(|e| format!("its folder: {e}"))?;
        let text = std::fs::read_to_string(&actual).map_err(|e| e.to_string())?;
        let recording = finished(&text).map_err(|why| format!("{why}; see {}", said.display()))?;
        // As it is to be checked in.
        write(&actual, recording)?;
        Ok(recording.to_owned())
    }
}

/// What `record` gives, made by the runner itself: it starts no app. One at a
/// time, as the theme is one for the whole process. It is given `limit`, after
/// which its thread is `left_behind` for the runner's end to take: it may go on
/// changing the theme, so nothing is played after it.
fn play_alone(
    name: &'static str,
    record: fn(&'static str) -> String,
    limit: Duration,
    left_behind: &Mutex<bool>,
) -> Result<String, String> {
    let mut left_behind = left_behind.lock();
    if *left_behind {
        return Err("not played, as one before it hung".to_owned());
    }
    let (done, recording) = mpsc::channel();
    std::thread::spawn(move || done.send(record(name)));
    recording.recv_timeout(limit).map_err(|e| match e {
        RecvTimeoutError::Timeout => {
            *left_behind = true;
            "it hung".to_owned()
        }
        RecvTimeoutError::Disconnected => "it failed".to_owned(),
    })
}

/// Runs this program again, in an empty scratch folder called `name`, with
/// `vars` set and everything it says in `said`. The folder, which the caller
/// removes once all is well: a failed one's stays, to look into.
pub(super) fn run_in_scratch(
    name: &str,
    vars: &[(&str, OsString)],
    said: &Path,
) -> Result<Scratch, String> {
    let failed = |e: std::io::Error| format!("could not start it: {e}");
    let program = std::env::current_exe().map_err(failed)?;
    let scratch = Scratch::prepare(name, &program).map_err(failed)?;
    let output = File::create(said).map_err(failed)?;
    let mut child = Command::new(&program)
        .env_clear()
        .envs(scratch.env())
        .envs(vars.iter().map(|(name, value)| (name, value)))
        .current_dir(scratch.dir())
        .stdin(Stdio::piped())
        .stdout(output.try_clone().map_err(failed)?)
        .stderr(output)
        .spawn()
        .map_err(failed)?;
    let hung_at = Instant::now() + HANG_LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(failed)? {
            break status;
        }
        if Instant::now() >= hung_at {
            child.kill().ok();
            child.wait().ok();
            return Err(format!("it hung; see {}", said.display()));
        }
        std::thread::sleep(LOOK_AGAIN);
    };
    if !status.success() {
        let said = std::fs::read(said).unwrap_or_default();
        return Err(format!("{status}\n{}", String::from_utf8_lossy(&said)));
    }
    Ok(scratch)
}

/// What a scenario recorded, if it came to its end and recorded anything.
fn finished(text: &str) -> Result<&str, &'static str> {
    match text.strip_suffix(THE_END) {
        None => Err("it ended without coming to its end"),
        Some("") => Err("it recorded nothing"),
        Some(recording) => Ok(recording),
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    let folder = path.parent().unwrap_or(Path::new(""));
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(path, text))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Recordings no scenario makes.
fn orphans(recordings: &Path, scenarios: &[Scenario]) -> Vec<String> {
    let ids: Vec<String> = scenarios.iter().map(Scenario::id).collect();
    let mut orphans = Vec::new();
    for area in folder(recordings) {
        for file in folder(&area) {
            let id = file.strip_prefix(recordings).unwrap_or(&file);
            let id = id.with_extension("").to_string_lossy().replace('\\', "/");
            if !ids.contains(&id) {
                orphans.push(file.display().to_string());
            }
        }
    }
    orphans.sort_unstable();
    orphans
}

fn folder(path: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testkit::Area;

    fn parse(args: &[&str]) -> Result<Options, String> {
        Options::parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn the_command_line_is_understood() {
        let options = |filters: &[&str], record, repeat| Options {
            filters: filters.iter().map(ToString::to_string).collect(),
            record,
            repeat,
        };
        assert_eq!(parse(&[]), Ok(options(&[], false, 1)));
        assert_eq!(
            parse(&["smoke/", "--repeat", "20", "--record", "tabs/"]),
            Ok(options(&["smoke/", "tabs/"], true, 20))
        );
        for wrong in [
            &["--repeat"][..],
            &["--repeat", "0"],
            &["--repeat", "x"],
            &["--recrod"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }

    fn scenario(name: &'static str) -> Scenario {
        Scenario {
            name,
            area: Area::Smoke,
            run: Play::App(|_| {}),
        }
    }

    #[test]
    fn choosing_nothing_is_an_error() {
        let all = ["one", "two", "three"].map(scenario);
        let chosen = |args: &[&str]| -> Result<Vec<&str>, String> {
            let chosen = parse(args).unwrap().choose(&all)?;
            Ok(chosen.iter().map(|s| s.name).collect())
        };
        assert_eq!(chosen(&[]), Ok(vec!["one", "two", "three"]));
        assert_eq!(chosen(&["three", "e/one"]), Ok(vec!["one", "three"]));
        assert!(chosen(&["four"]).unwrap_err().contains("four"));
        assert!(chosen(&["one", "four"]).is_err());
        assert!(parse(&[]).unwrap().choose(&[]).is_err());
    }

    #[test]
    fn only_a_scenario_that_came_to_its_end_has_a_recording() {
        assert_eq!(
            finished("== 1. started\n== the end\n"),
            Ok("== 1. started\n")
        );
        assert!(finished("== 1. started\n").is_err());
        assert!(finished("").is_err());
        assert!(finished(THE_END).unwrap_err().contains("nothing"));
    }

    #[test]
    fn a_recording_without_its_scenario_is_found() {
        let temp = tempfile::tempdir().unwrap();
        let kept = scenario("kept");
        write(&temp.path().join("smoke/kept.txt"), "").unwrap();
        assert!(orphans(temp.path(), std::slice::from_ref(&kept)).is_empty());
        write(&temp.path().join("smoke/gone.txt"), "").unwrap();
        let found = orphans(temp.path(), &[kept]);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("gone.txt"), "{found:?}");
        assert!(orphans(&temp.path().join("none"), &[]).is_empty());
    }

    #[test]
    fn a_recording_made_by_the_runner_is_given_a_limit() {
        let left = Mutex::new(false);
        let play = |record, limit| play_alone("a", record, limit, &left);
        let made = |name: &'static str| name.to_owned();
        assert_eq!(play(made, HANG_LIMIT), Ok("a".to_owned()));
        let panics = |_: &'static str| -> String { panic!("as it must") };
        assert_eq!(play(panics, HANG_LIMIT), Err("it failed".to_owned()));
        assert_eq!(play(made, HANG_LIMIT), Ok("a".to_owned()));
        let hung = |_: &'static str| loop {
            std::thread::park();
        };
        let soon = Duration::from_millis(200);
        assert_eq!(play(hung, soon), Err("it hung".to_owned()));
        // The one left behind may still change the theme.
        assert!(play(made, HANG_LIMIT).unwrap_err().contains("not played"));
    }
}
