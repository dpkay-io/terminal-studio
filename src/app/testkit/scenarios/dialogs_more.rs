//! What the switcher lists for each kind of tab, and what the workspace,
//! close and quit dialogs say in the cases their buttons alone don't reach.

use egui::{Key, Modifiers, PointerButton};

use super::git_steps::{stopped_merge, PROBLEM_FILE};
use super::saving_more::OPEN_IN_PANE;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Dialogs,
        &[
            (
                "the_switcher_names_every_kind",
                the_switcher_names_every_kind,
            ),
            (
                "a_tab_outside_every_workspace_in_the_switcher",
                a_tab_outside_every_workspace,
            ),
            (
                "more_tabs_than_the_switcher_has_letters",
                more_tabs_than_letters,
            ),
            (
                "saving_a_workspace_under_a_taken_name",
                saving_under_a_taken_name,
            ),
            (
                "renaming_a_workspace_with_a_window",
                renaming_a_workspace_with_a_window,
            ),
            (
                "closing_and_quitting_with_every_kind",
                closing_and_quitting_with_every_kind,
            ),
            (
                "quitting_when_edits_will_be_lost",
                quitting_when_edits_will_be_lost,
            ),
            (
                "quitting_as_the_last_shell_exits",
                quitting_as_the_last_shell_exits,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

fn switcher(h: &mut Harness) {
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    assert!(h.dialog_open("switcher"));
}

/// A conflicted file, a file and the note of alpha, each in a tab of its own.
fn a_tab_of_each_kind(h: &mut Harness) {
    h.write_file("alpha/plan.txt", "a plan\n");
    stopped_merge(h);
    let conflicted = h.in_panel(PROBLEM_FILE);
    h.click(conflicted, PointerButton::Primary);
    h.settle("the resolver", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::RightTabDirectory);
    let plan = h.in_panel("\u{2261} plan.txt");
    h.click(plan, PointerButton::Primary);
    h.settle("the editor", |p| p.panes.len() == 3);
    let notes = h.in_panel(OPEN_IN_PANE);
    h.click(notes, PointerButton::Primary);
    h.settle("the notes", |p| p.panes.len() == 4);
}

fn the_switcher_names_every_kind(h: &mut Harness) {
    a_tab_of_each_kind(h);
    // A terminal that calls itself nothing.
    h.open_terminal();
    h.shell_prints(2, b"\x1b]0;\x07");
    h.settle("no title", |p| p.sessions[1].title.is_empty());
    switcher(h);
    for text in [
        "Conflicts: story.txt",
        "plan.txt",
        "Notes \u{b7} alpha",
        "Session 2",
    ] {
        assert!(!h.texts(text).is_empty(), "{text}: {:#?}", h.probe().texts);
    }
    h.record("a tab of every kind");
}

/// A terminal started before any workspace was chosen is listed under Other.
fn a_tab_outside_every_workspace(h: &mut Harness) {
    h.workspace("alpha");
    h.start();
    let card = h.in_cards("alpha");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal in alpha", |p| p.sessions.len() == 2);
    // On Windows a tab is named by its shell's whole path, which holds the
    // letters searched for below.
    h.shell_prints(2, b"\x1b]0;plan\x07");
    h.settle("its name", |p| p.shows("plan"));

    // By the workspace's name the other column is gone; by "other" its own is.
    switcher(h);
    let named = h.texts("alpha").len();
    h.key(Modifiers::NONE, Key::Slash);
    h.type_text("other");
    assert!(h.texts("alpha").len() < named, "alpha's column is gone");
    h.record("searched by the name of no workspace");
    h.enter();
    let p = h.probe();
    assert!(!p.dialog("switcher"));
    let shown = p.focused_pane.and_then(|id| p.pane(id));
    assert_eq!(shown.and_then(|p| p.session), Some(1));

    switcher(h);
    h.key(Modifiers::NONE, Key::Num2);
    h.shell_exits(1);
    h.settle("its tab gone", |p| p.panes.len() == 1);
    h.key(Modifiers::NONE, Key::A);
    assert!(h.dialog_open("switcher"), "the column chosen is gone");
    h.record("a letter for a column that went");
}

fn more_tabs_than_letters(h: &mut Harness) {
    h.start_in_alpha();
    for _ in 0..26 {
        h.press_shortcut(AppAction::NewFile);
    }
    assert_eq!(h.probe().panes.len(), 27);
    switcher(h);
    h.record("a column of twenty-six, one tab left out");
}

fn saving_under_a_taken_name(h: &mut Harness) {
    let project = h.work().join("project");
    std::fs::create_dir_all(&project).expect("a folder");
    h.start_in_alpha();
    h.change_folder(1, &project);
    let plus = h.in_panel("+");
    h.click(plus, PointerButton::Primary);
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("alpha");
    assert!(h.probe().shows("A workspace with this name already exists"));
    h.enter();
    assert!(h.dialog_open("new workspace"), "Enter does not save it");
    assert_eq!(h.probe().workspaces, ["alpha"]);
    h.record("a name that is taken");
    // bugs.md ("Enter on a name that is taken"): the box lost the keyboard
    // to that Enter, so what is typed next goes nowhere.
    h.type_text(" two");
    assert!(!h.probe().shows("alpha two"));
    assert!(h.typed(1).is_empty(), "nor to the terminal behind");
    h.record("typed after the Enter that saved nothing");
    let box_of_name = h.in_dialog("alpha");
    h.click(box_of_name, PointerButton::Primary);
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("alpha two");
    h.enter();
    assert!(!h.dialog_open("new workspace"));
    assert_eq!(h.probe().workspaces, ["alpha", "alpha two"]);
    h.record("saved by Enter under another");
}

fn renaming_a_workspace_with_a_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window", |p| p.windows.len() == 2);
    h.focus_window(1);
    let gear = h.gear("beta");
    h.click(gear, PointerButton::Primary);
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("gamma");
    h.enter();
    assert_eq!(h.probe().workspaces, ["alpha", "gamma"]);
    let title = h.probe().windows[1].clone();
    assert!(title.contains("gamma"), "{title}");
    h.record("its window goes by the new name");
}

fn closing_and_quitting_with_every_kind(h: &mut Harness) {
    a_tab_of_each_kind(h);
    let p = h.probe();
    let plan = p
        .panes
        .iter()
        .find(|p| p.label == "plan.txt")
        .expect("open")
        .id;
    let row = h.in_list("plan.txt");
    h.click(row, PointerButton::Primary);
    let end = h.find_text("a plan").right_center();
    h.click(end, PointerButton::Primary);
    h.type_text("!");
    assert!(h.probe().pane(plan).is_some_and(|p| p.unsaved));

    h.close_window();
    assert!(h.dialog_open("quit"));
    h.record("asked, with a conflict, a file and a note open");
    h.escape();

    let more = h.in_list("\u{22ef}");
    h.choose(more, "Close All");
    assert!(h
        .probe()
        .shows("1 file has unsaved changes that will be lost."));
    h.record("asked about closing them all");
    h.enter();
    h.settle("all closed", |p| p.panes.is_empty());
}

fn quitting_when_edits_will_be_lost(h: &mut Harness) {
    h.setting("restore_last_session", false);
    h.start_in_alpha();
    h.press_shortcut(AppAction::NewFile);
    h.type_text("kept nowhere");
    let name = h.name_of(1);
    let row = h.in_list(&name);
    h.click(row, PointerButton::Secondary);
    h.click_text("Close");
    h.settle("only the file", |p| p.panes.len() == 1);
    h.close_window();
    assert!(h.probe().shows("1 file open."), "{:#?}", h.probe().texts);
    assert!(h.probe().shows("will be lost"));
    h.record("asked, with no terminal and edits not kept");
    h.key(Modifiers::NONE, Key::Escape);
    assert!(!h.dialog_open("quit"));
}

/// The shell ends while the question about quitting is up.
fn quitting_as_the_last_shell_exits(h: &mut Harness) {
    h.start_in_alpha();
    h.close_window();
    assert!(h.dialog_open("quit"));
    h.shell_exits(1);
    h.settle("no tab", |p| p.panes.is_empty());
    assert!(h.dialog_open("quit"));
    h.record("asked with nothing left open");
    h.click_text("Cancel");
    assert!(h.probe().running);
    h.key(CHORD, Key::N);
    h.settle("a terminal", |p| p.sessions.len() == 1);
}
