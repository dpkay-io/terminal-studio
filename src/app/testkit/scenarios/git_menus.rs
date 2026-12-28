//! What a conflicted file's menu offers, and the diff of a file that has no
//! highlighting and lost its first line.

use egui::PointerButton;

use super::git_steps::{open_diff, open_git, stopped_merge, PROBLEM_FILE};
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Git,
        &[
            ("the_menu_of_a_conflicted_file", conflicted_menu),
            ("a_plain_file_that_lost_its_first_line", plain_diff),
        ],
    )
}

fn menu(h: &mut Harness, entry: &str) {
    let at = h.texts(PROBLEM_FILE)[0].center();
    h.click(at, PointerButton::Secondary);
    h.click_text(entry);
}

fn conflicted_menu(h: &mut Harness) {
    stopped_merge(h);
    let at = h.texts(PROBLEM_FILE)[0].center();
    h.click(at, PointerButton::Secondary);
    h.record("the menu of a file in conflict");
    h.click_text("Resolve conflicts");
    h.settle("the resolver", |p| p.shows("resolved"));
    h.record("the resolver, from the menu");
    menu(h, "Delete file");
    h.record("asked for the file to be deleted");
}

fn plain_diff(h: &mut Harness) {
    let lines: String = (1..=80).map(|n| format!("line {n}\n")).collect();
    let before = format!("first of all\n{lines}");
    h.repository("alpha", &[("x.unheard", &before)]);
    h.write_file("alpha/x.unheard", &lines);
    open_git(h);
    open_diff(h, "x.unheard");
    h.settle("the diff", |p| p.shows("Side by Side"));
    h.record("the removed line, without colouring");
    h.click_text("Side by Side");
    h.record("side by side");
    let terminal = h.name_of(1);
    let row = h.in_list(&terminal);
    h.click(row, PointerButton::Primary);
    let in_front = |h: &mut Harness| {
        let p = h.probe();
        let pane = p.panes.iter().find(|pane| Some(pane.id) == p.focused_pane);
        pane.expect("a tab in front").kind
    };
    assert_eq!(in_front(h), "terminal");
    let listed = h.in_panel("x.unheard");
    h.click(listed, PointerButton::Secondary);
    h.click_text("View diff");
    assert_eq!(in_front(h), "diff");
    assert_eq!(h.probe().panes.len(), 2, "the diff already open");
    h.record("the diff asked for from the menu, over the terminal");
}
