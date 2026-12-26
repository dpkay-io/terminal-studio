//! What keeps terminals from being started: too many at once, too many in
//! all, a shell that can't be run. And which shell is started.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Failures,
        &[
            ("terminals_opened_too_fast", opened_too_fast),
            ("no_more_than_thirty_terminals", thirty_terminals),
            ("a_shell_that_cannot_start", shell_cannot_start),
            (
                "restored_terminals_that_cannot_start",
                restored_cannot_start,
            ),
            ("restored_terminals_opened_quickly", restored_quickly),
            ("a_restored_terminal_beside_thirty", restored_beside_thirty),
            ("a_save_right_after_a_restart", saved_right_after_a_restart),
            ("the_shell_of_the_settings", shell_of_the_settings),
            (
                "a_shell_of_the_settings_that_is_not_there",
                shell_that_is_not_there,
            ),
        ],
    )
}

const NEW_TERMINAL: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
/// How many may start within [`WINDOW`], and how long that is.
const AT_ONCE: usize = 5;
const WINDOW: Duration = Duration::from_secs(5);

/// Asks for a terminal, with next to no time going by.
fn ask(h: &mut Harness) {
    h.key_now(NEW_TERMINAL, Key::N);
}

fn terminals(h: &mut Harness) -> usize {
    h.probe().sessions.len()
}

/// Five start within five seconds and no more; refused over and over, window
/// after window, none starts again until the app is restarted.
fn opened_too_fast(h: &mut Harness) {
    h.start_in_alpha();
    for _ in 1..AT_ONCE {
        ask(h);
    }
    assert_eq!(terminals(h), AT_ONCE);
    h.advance(WINDOW - Duration::from_millis(2500));
    ask(h);
    h.wait_for("the refusal", |_| true);
    h.record_frame("the sixth in five seconds is refused");
    assert_eq!(terminals(h), AT_ONCE);

    // Kept up: a refusal in each of three windows, never a quiet one.
    for window in 2..=3 {
        h.advance(Duration::from_millis(500));
        for _ in 0..AT_ONCE {
            ask(h);
        }
        assert_eq!(terminals(h), AT_ONCE * window, "window {window}");
        // Refused at once, which is no new strike, and again a window on.
        ask(h);
        h.advance(Duration::from_millis(2500));
        ask(h);
        assert_eq!(terminals(h), AT_ONCE * window);
    }
    h.advance(WINDOW * 3);
    ask(h);
    assert_eq!(terminals(h), AT_ONCE * 3, "none until a restart");
}

fn thirty_terminals(h: &mut Harness) {
    h.start_in_alpha();
    for n in 1..30 {
        if n % AT_ONCE == 0 {
            h.advance(WINDOW);
        }
        ask(h);
    }
    assert_eq!(terminals(h), 30);
    h.advance(WINDOW);
    ask(h);
    h.wait_for("the refusal", |_| true);
    h.record_frame("the thirty-first is refused");
    assert_eq!(terminals(h), 30);
}

fn shell_cannot_start(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.open_terminal();
    let second = h.name_of(2);
    let row = h.last_in_list(&second);
    h.rename_row(row, "closed before");
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::W);
    h.settle("one tab", |p| p.sessions.len() == 1);
    h.break_shells();
    ask(h);
    h.wait_for("the failure", |_| true);
    h.record_frame("no terminal, and a flash");
    assert_eq!(terminals(h), 1);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    assert_eq!(h.probe().splits.len(), 1, "no split without its terminal");
    assert_eq!(h.probe().panes.len(), 1);
    h.type_text("still here");
    assert_eq!(h.typed(1), b"still here");

    // Nor for a workspace gone to, nor for a tab brought back.
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    assert_eq!(terminals(h), 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    let entry = h.in_dialog("closed before");
    h.click(entry, PointerButton::Primary);
    assert_eq!(terminals(h), 1);
    h.record("nothing was started");
}

/// A tab named `name` whose terminal printed the name.
fn named_tab(h: &mut Harness, session: u32, name: &str) {
    h.shell_prints(session, format!("printed in {name}\r\n").as_bytes());
    h.shell_prints(session, format!("\x1b]0;{name}\x07").as_bytes());
    h.settle("its name", |p| p.shows(name));
}

/// A restart on a machine where the shells are gone, and come back later.
fn restored_cannot_start(h: &mut Harness) {
    h.start_in_alpha();
    named_tab(h, 1, "first");
    h.open_terminal();
    named_tab(h, 2, "second");
    let shells = h.break_shells();
    h.restart();
    h.settle("said so", |p| p.shows("could not be started"));
    let p = h.probe();
    assert_eq!((p.panes.len(), p.sessions.len()), (2, 0));
    h.record("after the restart");
    h.restart();
    h.settle("said so again", |p| p.shows("could not be started"));

    h.click_text("Try Again");
    let p = h.probe();
    assert_eq!((p.panes.len(), p.sessions.len()), (2, 0), "still gone");

    // Find has nothing to look in, and holds no key back unseen.
    h.key(Modifiers::COMMAND, Key::F);
    shells.bring_back();
    h.enter();
    h.settle("its output from before", |p| p.shows("printed in second"));
    let row = h.in_list("first");
    h.click(row, PointerButton::Primary);
    h.settle("that of the other", |p| p.shows("printed in first"));
    assert_eq!(h.probe().sessions.len(), 2);
    h.record("both as they were");
    h.key(Modifiers::NONE, Key::Tab);
    h.type_text("abc");
    let first = h.probe().sessions[1].id;
    assert_eq!(h.typed(first), b"\tabc", "all its keys");
}

/// The terminal in front starts with the app. A save before its output is
/// captured again names the file it came from, so a crash then loses nothing.
fn saved_right_after_a_restart(h: &mut Harness) {
    h.start_in_alpha();
    named_tab(h, 1, "kept");
    h.restart();
    h.rename_tab("kept", "renamed");
    let saved = h.data_file_text("session.json").expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    let file = saved["sessions"][0]["scrollback_file"].as_str();
    let file = file.expect("its output is named").to_owned();
    assert!(h
        .places
        .data()
        .join("active_scrollback")
        .join(file)
        .is_file());
    h.record("a save before the output settled");
}

/// Going through restored tabs one after the other: more than may be started
/// within five seconds. The others wait their turn.
fn restored_quickly(h: &mut Harness) {
    const TABS: usize = AT_ONCE + 2;
    h.start_in_alpha();
    named_tab(h, 1, "tab 1");
    for n in 2..=TABS {
        h.advance(WINDOW);
        h.open_terminal();
        named_tab(h, u32::try_from(n).expect("few"), &format!("tab {n}"));
    }
    h.restart();
    assert_eq!(terminals(h), 1);
    h.advance(WINDOW);
    for _ in 1..TABS {
        h.key_now(NEW_TERMINAL, Key::OpenBracket);
    }
    h.wait_for("the message", |p| p.shows("starts in a moment"));
    h.record_frame("one more than may start at once");
    h.advance(WINDOW);
    h.settle("it started by itself", |p| p.shows("printed in tab 1"));
    let p = h.probe();
    assert_eq!(p.panes.len(), TABS, "none is lost");
    assert_eq!(p.sessions.len(), TABS, "each was shown, and started");
}

/// Restored tabs beside as many terminals as may run.
fn restored_beside_thirty(h: &mut Harness) {
    h.start_in_alpha();
    named_tab(h, 1, "waits");
    h.open_terminal();
    h.restart();
    for n in 1..30 {
        if n % AT_ONCE == 0 {
            h.advance(WINDOW);
        }
        ask(h);
    }
    assert_eq!(terminals(h), 30);
    h.advance(WINDOW);
    // On from the last tab, which is to the first.
    h.key(NEW_TERMINAL, Key::CloseBracket);
    h.settle("the limit named", |p| p.shows("30 terminals are running"));
    h.type_text("to nobody");
    for session in h.probe().sessions.iter().map(|s| s.id).collect::<Vec<_>>() {
        assert_eq!(h.typed(session), b"", "session {session}");
    }
    h.record("the restored one waits for a place");

    let other = h.last_in_list("alpha");
    h.click(other, PointerButton::Middle);
    h.settle("it took the place", |p| p.shows("printed in waits"));
    assert_eq!(terminals(h), 30);
}

/// The shell the settings name.
fn shell_of_the_settings(h: &mut Harness) {
    h.setting("default_shell", "Bash");
    h.start_in_alpha();
    assert_eq!(h.probe().sessions[0].shell, "bash");
    h.record("the shell of the settings");
}

/// Settings naming a shell that is not there give the system's own.
fn shell_that_is_not_there(h: &mut Harness) {
    h.setting("default_shell", "No Such Shell");
    h.start_in_alpha();
    let system = if cfg!(target_os = "windows") {
        "powershell"
    } else {
        "zsh"
    };
    assert_eq!(h.probe().sessions[0].shell, system);
    h.record("the system's shell");
}
