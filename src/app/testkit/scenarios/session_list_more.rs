//! The session list's menus and header buttons, the hover texts on its rows
//! and what becomes of a filter whose workspace goes.

use egui::{Key, Modifiers, PointerButton, Pos2};
use serde_json::json;

use super::across_windows::delete_workspace;
use super::session_list::{open_filter, pick_under};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::pty::default_shell;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::SessionList,
        &[
            ("the_header_of_a_wide_list", the_header_of_a_wide_list),
            ("a_narrow_list_with_one_tab", a_narrow_list_with_one_tab),
            ("a_rows_menu", a_rows_menu),
            ("the_new_menu_without_a_chord", the_new_menu_without_a_chord),
            ("a_filtered_workspace_deleted", a_filtered_workspace_deleted),
            (
                "unsplitting_all_from_a_heading",
                unsplitting_all_from_a_heading,
            ),
            ("what_a_rows_labels_say", what_a_rows_labels_say),
            (
                "search_results_gone_through_by_key",
                search_results_gone_through_by_key,
            ),
            ("a_heading_cut_off", a_heading_cut_off),
            ("two_headings_cut_off", two_headings_cut_off),
            #[cfg(unix)]
            ("duplicating_what_runs", duplicating_what_runs),
            #[cfg(unix)]
            ("duplicating_claude", duplicating_claude),
            #[cfg(unix)]
            (
                "duplicating_claude_run_by_another_program",
                duplicating_claude_run_by_node,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
/// A place outside the list and its hover texts.
const AWAY: Pos2 = Pos2::new(600.0, 400.0);
/// The left panel's right edge at its usual width, and a wider one.
const PANEL_EDGE: Pos2 = Pos2::new(180.0, 400.0);
const WIDE_EDGE: Pos2 = Pos2::new(380.0, 400.0);
const NARROW_EDGE: Pos2 = Pos2::new(80.0, 400.0);
/// A workspace name no heading has room for.
const LONG_NAME: &str = "a-workspace-with-a-name-far-too-long-for-its-heading";

/// Rests the pointer on `at` until its hover text shows.
fn hover(h: &mut Harness, at: Pos2) {
    h.move_to(at);
    h.advance(std::time::Duration::from_secs(1));
}

fn the_header_of_a_wide_list(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.drag(PANEL_EDGE, WIDE_EDGE);
    assert!(h.texts("\u{22ef}").is_empty(), "there is room for both");
    let close_all = h.find_text("Close All").center();
    hover(h, close_all);
    assert!(h.probe().shows("Close all visible sessions"));
    h.record("Close All beside the title, and what it says");
    h.click(close_all, PointerButton::Primary);
    assert!(h.dialog_open("close all"));
    h.record("asked about both tabs");
}

/// Too narrow for the title, with one tab and so nothing to put away.
fn a_narrow_list_with_one_tab(h: &mut Harness) {
    h.start_in_alpha();
    h.drag(PANEL_EDGE, NARROW_EDGE);
    assert!(h.texts("\u{22ef}").is_empty(), "no menu of nothing");
    h.record("the header");
}

fn a_rows_menu(h: &mut Harness) {
    h.start_in_alpha();
    let name = h.name_of(1);
    h.rename_tab(&name, "apple");
    let row = h.in_list("apple");
    h.click(row, PointerButton::Secondary);
    h.record("the menu of a row");
    h.click_text("Copy path");
    let alpha = h.work().join("alpha");
    assert_eq!(h.clipboard(), alpha.display().to_string());
    h.record("its folder on the clipboard");

    let row = h.in_list("apple");
    h.click(row, PointerButton::Secondary);
    let reveal = h.find_text(crate::util::REVEAL_IN_FILE_MANAGER_LABEL);
    h.click(reveal.center(), PointerButton::Primary);
    let asked = h.asked();
    assert!(asked.iter().any(|a| a.contains("alpha")), "{asked:?}");
    h.record("its folder asked of the file manager");

    let row = h.in_list("apple");
    h.click(row, PointerButton::Secondary);
    h.click_text("Duplicate");
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    h.record("another terminal beside it");

    h.shell_prints(2, super::NO_FOLDER);
    h.settle("no folder", |p| p.sessions[1].cwd.is_empty());
    let second = h.name_of(2);
    let row = h.last_in_list(&second);
    h.click(row, PointerButton::Secondary);
    assert!(h.texts("Copy path").is_empty(), "it is in no folder");
    assert_eq!(h.texts("Duplicate").len(), 1);
    h.record("the menu of a terminal in no folder");
}

/// The new-terminal chord is given to another action, so the menu's first
/// entry is the shell alone.
fn the_new_menu_without_a_chord(h: &mut Harness) {
    let taken = json!([{
        "action": "command_palette", "ctrl": true, "shift": true, "alt": false, "key": "N"
    }]);
    h.data_file("keybindings.json", &taken.to_string());
    h.start_in_alpha();
    let shell = default_shell().display_name().to_owned();
    h.click_text("+ New \u{25be}");
    assert_eq!(h.texts(&shell).len(), 1, "no chord after it");
    h.record("the menu");
    h.click_text(&shell);
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    h.click_text("+ New \u{25be}");
    let new_file = h.on_screen_starting("New File");
    h.click(new_file, PointerButton::Primary);
    h.settle("a new file", |p| p.panes.len() == 3);
    assert_eq!(h.probe().panes[2].kind, "editor");
    h.record("a terminal and a file from it");
}

fn a_filtered_workspace_deleted(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let field = open_filter(h, "All Workspaces");
    pick_under(h, field, "beta");
    assert!(h.texts("All Workspaces").is_empty());
    delete_workspace(h, "beta");
    h.settle("beta gone", |p| p.workspaces == ["alpha"]);
    h.move_to(AWAY);
    assert_eq!(h.texts("All Workspaces").len(), 1, "the filter is off");
    let name = h.name_of(1);
    h.in_list(&name);
    h.record("every tab is listed again");
}

fn unsplitting_all_from_a_heading(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    h.settle("a split", |p| p.splits.len() == 2);
    h.key(CHORD, Key::Minus);
    h.settle("a third", |p| p.splits.len() == 3);
    let heading = h.in_list_starting("Split 1");
    h.click(heading, PointerButton::Secondary);
    h.record("the menu of a split's heading");
    h.click_text("Unsplit All");
    h.settle("one split", |p| p.splits.len() == 1);
    assert_eq!(h.probe().panes.len(), 3, "nothing closed");
    h.record("every tab in one split");
}

fn what_a_rows_labels_say(h: &mut Harness) {
    h.start_in_alpha();
    let name = h.name_of(1);
    h.rename_tab(&name, "apple");
    let row = h.in_list("apple");
    h.click(row, PointerButton::Secondary);
    h.click_text("Labels");
    for label in [
        "Todo",
        "\u{25b6} In Progress",
        "\u{2713} Done",
        "\u{2298} Blocked",
        "\u{21a9} Read Later",
    ] {
        h.click_text(label);
    }
    h.click(AWAY, PointerButton::Primary);

    let row = h.in_list("apple");
    let more = h
        .texts("\u{2026}")
        .into_iter()
        .find(|r| r.max.x < PANEL_EDGE.x && (r.center().y - row.y).abs() < 6.0)
        .expect("more labels than fit");
    hover(h, more.center());
    assert!(h.probe().shows("Read Later"), "the ones left out");
    h.record("the labels there was no room for");
    let first = h
        .texts("\u{2610}")
        .into_iter()
        .find(|r| r.max.x < PANEL_EDGE.x && (r.center().y - row.y).abs() < 6.0)
        .expect("the first label's icon");
    hover(h, first.center());
    assert_eq!(h.texts("Todo").len(), 1);
    h.record("the name of one label");

    h.click_text("Filter sessions\u{2026}");
    h.type_text("progress");
    h.move_to(AWAY);
    h.in_list("apple");
    h.record("found by the name of a label");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("progressx");
    h.move_to(AWAY);
    assert!(h.rows_of(&["apple"]).is_empty());
    h.key(Modifiers::NONE, Key::Escape);

    let field = open_filter(h, "All Labels");
    pick_under(h, field, "\u{2713} Done");
    assert!(h.texts("All Labels").is_empty());
    let field = open_filter(h, "\u{2713} Done");
    pick_under(h, field, "All Labels");
    h.move_to(AWAY);
    assert_eq!(h.texts("All Labels").len(), 1);
    h.record("the label filter taken off again");
}

fn search_results_gone_through_by_key(h: &mut Harness) {
    h.start_in_alpha();
    h.show(1, "needle one\r\nneedle two\r\n");
    h.open_terminal();
    h.show(2, "needle three\r\n");
    h.key(CHORD, Key::T);
    h.type_text("needle");
    h.settle("all three", |p| p.shows("3 matches"));
    h.record("two lines under the first session's name");
    h.key(Modifiers::NONE, Key::ArrowDown);
    h.key(Modifiers::NONE, Key::ArrowDown);
    h.record("the third chosen");
    h.key(Modifiers::NONE, Key::ArrowUp);
    h.record("back to the second");
    h.key(Modifiers::NONE, Key::Enter);
    let p = h.probe();
    assert_eq!(p.focused_pane, Some(p.panes[0].id), "the first session's");
}

fn a_heading_cut_off(h: &mut Harness) {
    h.start_in_alpha_beside(&[LONG_NAME]);
    let name = h.name_of(1);
    h.rename_tab(&name, "apple");
    let card = h.on_screen_starting("a-work");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal for it", |p| p.sessions.len() == 2);
    let menu = h.in_list("\u{21c5}");
    h.choose(menu, "Workspace");
    let heading = h.in_list_starting("a-work");
    h.move_to(AWAY);
    let before = h.texts(LONG_NAME).len();
    hover(h, heading);
    assert_eq!(h.texts(LONG_NAME).len(), before + 1, "whole, over it");
    h.record("the whole heading");

    // A list sorted by workspace takes no dropped row.
    let row = h.in_list("apple");
    h.drag_and_hold(row, heading + egui::vec2(0.0, 20.0));
    h.record("a row dragged over a sorted list");
    h.button(PointerButton::Primary, false);
    assert_eq!(h.probe().splits.len(), 1);
    assert_eq!(h.probe().panes.len(), 2);
}

/// The bug: to egui the headings of this sort were one and the same, so the
/// first told nothing and the last told both names.
fn two_headings_cut_off(h: &mut Harness) {
    let names = [LONG_NAME.to_owned(), LONG_NAME.replacen('a', "b", 1)];
    h.start_in_alpha_beside(&[&names[0], &names[1]]);
    for (start, sessions) in [("a-work", 2), ("b-work", 3)] {
        let card = h.on_screen_starting(start);
        h.click(card, PointerButton::Primary);
        h.settle("a terminal for it", |p| p.sessions.len() == sessions);
    }
    let menu = h.in_list("\u{21c5}");
    h.choose(menu, "Workspace");
    let headings = ["a-work", "b-work"].map(|start| h.in_list_starting(start));
    let told = |h: &mut Harness| [0, 1].map(|n| h.texts(&names[n]).len());
    h.move_to(AWAY);
    let at_rest = told(h);
    for (n, heading) in headings.into_iter().enumerate() {
        hover(h, heading);
        let mut one_more = at_rest;
        one_more[n] += 1;
        assert_eq!(told(h), one_more, "the one pointed at");
        h.record(["the first tells its name", "the second its own"][n]);
    }
}

/// What runs in a terminal can be started again beside it.
#[cfg(unix)]
fn duplicating_what_runs(h: &mut Harness) {
    h.start_in_alpha();
    h.drag(PANEL_EDGE, WIDE_EDGE);
    h.program_runs(1, "vim");
    h.settle("the program seen", |p| p.shows("Duplicate"));
    let button = h.find_text("Duplicate").center();
    hover(h, button);
    assert!(h.probe().shows("Duplicate: vim"));
    h.record("what the button says");
    h.click(button, PointerButton::Primary);
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    assert!(h.typed(2).starts_with(b"vim"), "it is started there");
    h.record("started again in a new terminal");
}

/// Claude is started again by its own name, not with the arguments it has.
#[cfg(unix)]
fn duplicating_claude(h: &mut Harness) {
    h.start_in_alpha();
    h.drag(PANEL_EDGE, WIDE_EDGE);
    h.program_runs(1, "claude");
    h.settle("the program seen", |p| p.shows("Duplicate"));
    let button = h.find_text("Duplicate").center();
    h.click(button, PointerButton::Primary);
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    assert!(h.typed(2).starts_with(b"claude"), "it is started there");
    h.record("claude started again in a new terminal");
}

/// Installed through npm, Claude is `node` with Claude among its arguments.
#[cfg(unix)]
fn duplicating_claude_run_by_node(h: &mut Harness) {
    h.start_in_alpha();
    h.drag(PANEL_EDGE, WIDE_EDGE);
    h.program_runs(1, "/opt/claude/node");
    h.settle("the program seen", |p| p.shows("Duplicate"));
    let button = h.find_text("Duplicate").center();
    h.click(button, PointerButton::Primary);
    h.settle("a second terminal", |p| p.sessions.len() == 2);
    assert!(h.typed(2).starts_with(b"claude"), "{:?}", h.typed(2));
    h.record("claude, not node, started in a new terminal");
}
