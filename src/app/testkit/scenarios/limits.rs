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

    h.bring_back_shells();
    h.advance(WINDOW);
    ask(h);
    h.settle("a terminal again", |p| p.panes.len() == 2);
    h.record("the shells back");
}

/// A restart on a machine where the shells are gone. The tabs are dropped,
/// and the next save forgets them with their output: see
/// docs/restructure/bugs.md.
fn restored_cannot_start(h: &mut Harness) {
    h.start_in_alpha();
    h.show(1, "kept from before\r\n");
    h.open_terminal();
    h.break_shells();
    h.restart();
    h.settle("no tab is left", |p| p.panes.is_empty());
    h.record("after the restart");
    h.restart();
    assert!(h.probe().panes.is_empty());
    let saved = h.data_file_text("session.json").expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    assert_eq!(saved["panes"], serde_json::json!([]));
    h.record("after another restart, the saved tabs and output are gone");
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
