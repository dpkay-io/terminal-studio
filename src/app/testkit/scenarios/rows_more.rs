//! What a row of the session list does with its tab: a rename overtaken by events, and a copy of a tab with no folder.

use egui::PointerButton;
use serde_json::json;

use super::saved_by_hand::{folder, terminal};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::SessionList,
        &[
            ("a_tab_gone_while_renamed", gone_while_renamed),
            ("naming_a_terminal_not_started_yet", naming_an_unstarted_one),
            ("a_copy_of_a_tab_without_a_folder", copy_without_a_folder),
            ("a_tab_of_another_window", gone_to_in_another_window),
            ("duplicating_from_another_rows_menu", copy_from_another_row),
            ("a_copy_with_no_shell_to_start", copy_with_no_shell_to_start),
            (
                "a_copy_from_a_window_with_no_tab",
                copy_with_nothing_in_front,
            ),
        ],
    )
}

fn row_menu(h: &mut Harness, row: &str, entry: &str) {
    let at = h.in_list(row);
    h.click(at, PointerButton::Secondary);
    h.click_text(entry);
}

fn gone_while_renamed(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.shell_prints(2, b"\x1b]0;second\x07");
    h.settle("its name", |p| p.shows("second"));
    row_menu(h, "second", "Rename");
    h.type_text("half");
    h.shell_exits(2);
    h.settle("one tab", |p| p.panes.len() == 1);
    assert!(!h.probe().shows("half"));
    h.record("its shell ended as it was being named");

    // With no tab left at all, a new file still has a split to open in.
    let first = h.name_of(1);
    let row = h.in_list(&first);
    h.click(row, PointerButton::Middle);
    h.press_shortcut(AppAction::NewFile);
    h.settle("a new file", |p| p.shows("Untitled-1"));
    h.record("a new file after the last terminal was closed");
}

fn naming_an_unstarted_one(h: &mut Harness) {
    h.workspace("alpha");
    let alpha = folder(h, "alpha");
    let saved = json!({
        "sessions": [
            { "cwd": alpha, "title": "one", "title_pinned": true },
            { "cwd": alpha, "title": "two", "title_pinned": true },
            { "cwd": alpha, "title": "three", "title_pinned": true },
        ],
        "panes": [terminal(0), terminal(1), terminal(2)],
        "active_pane_index": 0,
        "active_group": 1,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("the first", |p| p.sessions.len() == 1);
    h.rename_tab("two", "later");
    assert_eq!(h.probe().sessions.len(), 1, "naming starts nothing");
    h.record("named before it has a shell");
    row_menu(h, "three", "Rename");
    h.key(egui::Modifiers::COMMAND, egui::Key::A);
    h.key(egui::Modifiers::NONE, egui::Key::Backspace);
    h.enter();
    assert!(!h.probe().shows("three"));
    assert_eq!(h.probe().sessions.len(), 1);
    h.record("and one whose name was taken away");
    let row = h.in_list("later");
    h.click(row, PointerButton::Primary);
    h.settle("it started", |p| p.sessions.len() == 2);
    assert!(h.probe().shows("later"));
    h.record("started under that name");
}

fn copy_without_a_folder(h: &mut Harness) {
    h.workspace("alpha");
    h.start();
    // The notes of no workspace have no folder of their own.
    let notes = h.in_panel("\u{2b1c}");
    h.click(notes, PointerButton::Primary);
    h.settle("a notes pane", |p| p.panes.len() == 2);
    let card = h.in_cards("alpha");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal in alpha", |p| p.sessions.len() == 2);
    let row = h.in_list("Notes \u{b7} Other");
    h.click(row, PointerButton::Primary);
    row_menu(h, "Notes \u{b7} Other", "Duplicate");
    h.settle("another terminal", |p| p.sessions.len() == 3);
    h.record("a copy made from a tab without a folder");

    // A shell that says it is in no folder at all leaves the workspace's.
    h.shell_prints(2, super::NO_FOLDER);
    let terminal = h.name_of(2);
    let row = h.in_list(&terminal);
    h.click(row, PointerButton::Primary);
    row_menu(h, &terminal, "Duplicate");
    h.settle("one more", |p| p.sessions.len() == 4);
    h.record("copied from a terminal that names no folder");
}

/// "Duplicate" in a row's menu copies the tab in front, whichever row the
/// menu was opened on (docs/restructure/bugs.md, task 7b).
fn copy_from_another_row(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal in beta", |p| p.sessions.len() == 2);
    h.shell_prints(1, b"\x1b]0;first\x07");
    h.settle("its name", |p| p.shows("first"));
    row_menu(h, "first", "Duplicate");
    h.settle("another terminal", |p| p.sessions.len() == 3);
    let p = h.probe();
    assert!(
        p.sessions[2].cwd.ends_with("beta"),
        "{:?}",
        p.sessions[2].cwd
    );
    h.record("asked on alpha's row, copied from beta's");
}

/// A tab picked in the switcher that another window holds.
fn gone_to_in_another_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(
        egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
        egui::Key::N,
    );
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.shell_prints(2, b"needle\r\n");
    h.shell_prints(2, b"\x1b]0;bee\x07");
    h.settle("its name", |p| p.shows("bee"));
    h.focus_window(1);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    h.key(egui::Modifiers::NONE, egui::Key::Slash);
    h.type_text("bee");
    h.enter();
    assert!(!h.dialog_open("switcher"));
    h.record("the other window comes forward");

    // What the search through every terminal finds there leads there too.
    h.focus_window(1);
    h.key(
        egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
        egui::Key::T,
    );
    h.type_text("needle");
    h.settle("the line found", |p| p.shows("1 match"));
    h.enter();
    h.record("and so does a line found there");
}

fn copy_with_no_shell_to_start(h: &mut Harness) {
    h.start_in_alpha();
    h.break_shells();
    let terminal = h.name_of(1);
    row_menu(h, &terminal, "Duplicate");
    assert_eq!(h.probe().sessions.len(), 1);
    h.record("nothing is added when no shell starts");
    h.bring_back_shells();
}

/// A further window of a workspace without tabs has none in front, while the
/// app has tabs.
fn copy_with_nothing_in_front(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    assert_eq!(h.probe().extra_windows[0].1, None, "no tab in front");
    // Its chord is the terminal's, and there is none here: the palette.
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("Duplicate session");
    h.enter();
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    let cwd = h.probe().sessions[1].cwd.clone();
    assert!(cwd.ends_with("beta"), "{cwd}");
    h.record("a terminal in the window's workspace");
}
