//! One scenario, in a process of its own: the app's clock, desktop and
//! thread-wide hooks can be replaced only once in a process.

use std::io::Read as _;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use super::fake_desktop::FakeDesktop;
use super::harness::Harness;
use super::{panics, scenarios, scratch, Play, Scenario, RUNNING};
use crate::clock;

/// Which scenario to run, and where to write its recording. Only the parent
/// process ([`super::runner`]) sets them.
pub(super) const SCENARIO_VAR: &str = "TS_SCENARIO";
pub(super) const RECORDING_VAR: &str = "TS_SCENARIO_RECORDING";
/// The extension of the file beside a recording that names the features its
/// scenario had.
pub(super) const FEATURES: &str = "features";
pub(super) const THE_END: &str = "== the end\n";

/// 1 January 2100, midnight UTC: when every scenario starts. In the future,
/// so the updater, which goes by the real clock, has nothing to do.
const START: Duration = Duration::from_secs(4_102_444_800);

pub(super) fn scenario_asked_for() -> Option<String> {
    std::env::var(SCENARIO_VAR).ok()
}

pub(super) fn run(id: &str) -> ExitCode {
    exit_with_the_parent();
    let result = match scenarios::all().into_iter().find(|s| s.id() == id) {
        Some(scenario) => play(&scenario),
        None => Err(format!("there is no scenario {id}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// The parent never writes to this process, so its input ends only when the
/// parent is gone.
pub(super) fn exit_with_the_parent() {
    std::thread::spawn(|| {
        let mut nothing = Vec::new();
        std::io::stdin().read_to_end(&mut nothing).ok();
        std::process::exit(1);
    });
}

/// Makes this process one the app can run in, and gives what runs it: only
/// its own scratch folder, a held clock and a made-up desktop.
pub(super) fn set_up_app() -> Result<Harness, String> {
    let places = scratch::verify().map_err(|why| format!("refusing to start: {why}"))?;
    panics::note_them();
    hold_the_clock()?;
    let desktop = FakeDesktop::install();
    RUNNING.store(true, Ordering::Release);
    Harness::new(places, desktop).map_err(|e| e.to_string())
}

/// What `steps` gave with `harness`, which is dropped here: a failure also
/// when any thread panicked, up to the app's end.
pub(super) fn run_to_the_end<T>(
    mut harness: Harness,
    steps: impl FnOnce(&mut Harness) -> T,
) -> (Result<T, String>, String) {
    let done = std::panic::catch_unwind(AssertUnwindSafe(|| steps(&mut harness)));
    let recorded = harness.recording().to_owned();
    drop(harness);
    let result = done
        .map_err(|_| "it failed".to_owned()) // the panic has said why
        .and_then(|done| match panics::so_far().as_slice() {
            [] => Ok(done),
            panics => Err(panics.join("\n")),
        });
    (result, recorded)
}

fn play(scenario: &Scenario) -> Result<(), String> {
    let Play::App(steps) = scenario.run else {
        return Err("it is played without the app, by the runner".into());
    };
    let recording = std::env::var_os(RECORDING_VAR).ok_or("no place for the recording")?;
    let harness = set_up_app()?;
    let (result, mut text) = run_to_the_end(harness, steps);
    if result.is_ok() {
        text.push_str(THE_END);
    }
    // Also what a failed one got to: it shows how far that was.
    let recording = PathBuf::from(recording);
    let features = recording.with_extension(FEATURES);
    std::fs::write(features, super::features::noted()).map_err(|e| e.to_string())?;
    std::fs::write(recording, text).map_err(|e| e.to_string())?;
    result
}

/// Stops the app's clock, and proves that the app reads this one: a clock
/// that went on would change recordings now and then, at random.
fn hold_the_clock() -> Result<(), String> {
    const REAL_TIME: Duration = Duration::from_millis(2);
    const STEP: Duration = Duration::from_millis(1500);
    let start = SystemTime::UNIX_EPOCH + START;
    clock::hold(start);
    let (now, system) = (clock::now(), clock::system_now());
    std::thread::sleep(REAL_TIME);
    if clock::now() != now {
        return Err("`clock::now()` goes on while it is held".into());
    }
    if clock::system_now() != system || system != start {
        return Err("`clock::system_now()` goes on while it is held".into());
    }
    clock::advance(STEP);
    if clock::now() != now + STEP || clock::system_now() != system + STEP {
        return Err("the clock does not move by what `advance` says".into());
    }
    Ok(())
}
