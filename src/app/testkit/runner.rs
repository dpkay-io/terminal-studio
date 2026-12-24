//! The parent process: runs each scenario in a process of its own, several
//! at once, and compares what they recorded with the checked-in recordings.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use super::child::{RECORDING_VAR, SCENARIO_VAR};
use super::scratch::Scratch;
use super::{diff, scenarios, Scenario};

const EXTENSION: &str = "txt";
const HOW_TO_RECORD: &str = "cargo test --features testkit --test scenarios -- <name> --record";

/// A scenario has its own limits; this one is for a process that hangs.
const HANG_LIMIT: Duration = Duration::from_secs(300);
const LOOK_AGAIN: Duration = Duration::from_millis(5);

#[derive(Debug, PartialEq)]
struct Options {
    /// Only scenarios whose `<area>/<name>` contains this.
    filter: Option<String>,
    /// Keep what is recorded as the new recordings.
    record: bool,
    /// Run each scenario this often; every run must record the same.
    repeat: usize,
}

impl Options {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
        let mut options = Options {
            filter: None,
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
                        "unknown option {flag}; there are [filter] [--record] [--repeat N]"
                    ));
                }
                _ if options.filter.is_some() => return Err("only one filter".into()),
                filter => options.filter = Some(filter.into()),
            }
        }
        Ok(options)
    }
}

/// Runs what the command line asks for. `recordings` is this system's folder
/// of recordings, `work` where to put what this run records.
pub(super) fn run(recordings: &Path, work: &Path) -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let started = Instant::now();
    let all = scenarios::all();
    let chosen: Vec<&Scenario> = all
        .iter()
        .filter(|s| options.filter.as_ref().is_none_or(|f| s.id().contains(f)))
        .collect();
    let runner = Runner {
        recordings,
        actual: &work.join(super::OS_FOLDER),
        options: &options,
    };
    let mut failed = runner.play_all(&chosen);
    if options.filter.is_none() {
        for orphan in orphans(recordings, &all) {
            println!("FAILED {orphan}: this recording has no scenario; delete it");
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
    /// Plays them on half the processors: each also has the app's threads
    /// and its shells. How many failed.
    fn play_all(&self, scenarios: &[&Scenario]) -> usize {
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
        let jobs = (processors / 2).clamp(1, scenarios.len().max(1));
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
        let said = actual.with_extension("log");
        let failed = |e: std::io::Error| format!("could not start it: {e}");

        let program = std::env::current_exe().map_err(failed)?;
        let scratch = Scratch::prepare(scenario.name, &program).map_err(failed)?;
        let output = File::create(&said).map_err(failed)?;
        let mut child = Command::new(&program)
            .env_clear()
            .envs(scratch.env())
            .env(SCENARIO_VAR, scenario.id())
            .env(RECORDING_VAR, &actual)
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
            let said = std::fs::read(&said).unwrap_or_default();
            return Err(format!("{status}\n{}", String::from_utf8_lossy(&said)));
        }
        // A failed one's folder stays, to look into.
        scratch.remove().map_err(|e| format!("its folder: {e}"))?;
        std::fs::read_to_string(&actual).map_err(|e| e.to_string())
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
        let options = |filter: Option<&str>, record, repeat| Options {
            filter: filter.map(Into::into),
            record,
            repeat,
        };
        assert_eq!(parse(&[]), Ok(options(None, false, 1)));
        assert_eq!(
            parse(&["smoke/", "--repeat", "20", "--record"]),
            Ok(options(Some("smoke/"), true, 20))
        );
        for wrong in [
            &["--repeat"][..],
            &["--repeat", "0"],
            &["--repeat", "x"],
            &["--recrod"],
            &["a", "b"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_recording_without_its_scenario_is_found() {
        let temp = tempfile::tempdir().unwrap();
        let kept = Scenario {
            name: "kept",
            area: Area::Smoke,
            run: |_| {},
        };
        write(&temp.path().join("smoke/kept.txt"), "").unwrap();
        assert!(orphans(temp.path(), std::slice::from_ref(&kept)).is_empty());
        write(&temp.path().join("smoke/gone.txt"), "").unwrap();
        let found = orphans(temp.path(), &[kept]);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("gone.txt"), "{found:?}");
        assert!(orphans(&temp.path().join("none"), &[]).is_empty());
    }
}
