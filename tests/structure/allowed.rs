//! The files that may do what is otherwise forbidden outright, a list for
//! each ban, each file with why. Everyone else starts threads with
//! `util::StartThread`, so the scenario tests notice the work, and makes
//! translucent colours with `theme::rgba_unmultiplied`.

/// Each ban's files.
pub struct Allowed<'a> {
    pub threads: &'a [(&'a str, &'a str)],
    pub premultiplied: &'a [(&'a str, &'a str)],
}

pub const ALLOWED: Allowed = Allowed {
    threads: PLAIN_THREADS,
    premultiplied: &[],
};

const WAITED_FOR: &str = "the caller waits for it";
const HANDS_NOTHING: &str = "it hands nothing to the app";
const HARNESS: &str = "the scenario tests' own threads";

const PLAIN_THREADS: &[(&str, &str)] = &[
    ("src/util.rs", "StartThread itself, which the others use"),
    ("src/app/git_cmd.rs", WAITED_FOR),
    ("src/app/scrollback_saver.rs", WAITED_FOR),
    (
        "src/app/fonts.rs",
        "the font lookup, started before there is an app to tell",
    ),
    (
        "src/sys_monitor.rs",
        "a worker that never ends, which the scenarios replace",
    ),
    (
        "src/updater/mod.rs",
        "a worker that never ends, which the scenarios replace",
    ),
    ("src/updater/macos/process.rs", HANDS_NOTHING),
    ("src/app/testkit/child.rs", HARNESS),
    ("src/app/testkit/fake_shell.rs", HARNESS),
    ("src/app/testkit/runner.rs", HARNESS),
    ("src/app/testkit/shell_link.rs", HARNESS),
];
