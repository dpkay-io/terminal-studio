//! What a row of the session list does with its tab: its folder copied or
//! shown, a rename overtaken by events, and a copy of a tab with no folder.

use egui::PointerButton;
use serde_json::json;

use super::saved_by_hand::{folder, terminal};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;
use crate::util::REVEAL_IN_FILE_MANAGER_LABEL;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::SessionList,
        &[
            ("where_a_rows_tab_is", where_it_is),
            ("a_tab_gone_while_renamed", gone_while_renamed),
            ("naming_a_terminal_not_started_yet", naming_an_unstarted_one),
            ("a_copy_of_a_tab_without_a_folder", copy_without_a_folder),
        ],
    )
}

fn row_menu(h: &mut Harness, row: &str, entry: &str) {
    let at = h.in_list(row);
    h.click(at, PointerButton::Secondary);
    h.click_text(entry);
}

fn where_it_is(h: &mut Harness) {
    h.start_in_alpha();
    let terminal = h.name_of(1);
    row_menu(h, &terminal, "Copy path");
    let copied = h.clipboard();
    assert!(copied.ends_with("alpha"), "{copied}");
    h.record("its folder copied");
    row_menu(h, &terminal, REVEAL_IN_FILE_MANAGER_LABEL);
    let asked = h.asked();
    assert!(asked.iter().any(|a| a.contains("alpha")), "{asked:?}");
    h.record("its folder shown");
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
        ],
        "panes": [terminal(0), terminal(1)],
        "active_pane_index": 0,
        "active_group": 1,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("the first", |p| p.sessions.len() == 1);
    h.rename_tab("two", "later");
    assert_eq!(h.probe().sessions.len(), 1, "naming starts nothing");
    h.record("named before it has a shell");
    let row = h.in_list("later");
    h.click(row, PointerButton::Primary);
    h.settle("it started", |p| p.sessions.len() == 2);
    assert!(h.probe().shows("later"));
    h.record("started under that name");
}

fn copy_without_a_folder(h: &mut Harness) {
    h.start_in_alpha();
    h.click_text("\u{2b1c}");
    h.settle("a notes pane", |p| p.panes.len() == 2);
    row_menu(h, "Notes \u{b7} alpha", "Duplicate");
    h.settle("another terminal", |p| p.sessions.len() == 2);
    h.record("the copy is a terminal in the workspace's folder");
}
