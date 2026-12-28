//! What the panes do beside showing their text: finding in a note and in a
//! diff, the preview of a notes pane, and filters that leave splits empty.

use egui::{vec2, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use super::git_steps::{open_diff, open_git};
use super::saving_more::OPEN_IN_PANE;
use super::session_list::open_filter;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Splits,
        &[
            ("finding_in_a_notes_pane", finding_in_a_notes_pane),
            ("finding_in_a_diff", finding_in_a_diff),
            (
                "finding_in_the_middle_of_a_file",
                finding_in_the_middle_of_a_file,
            ),
            (
                "filters_that_leave_splits_empty",
                filters_that_leave_splits_empty,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// A text with "needle" on its first and last line, too long for a pane.
fn long_text() -> String {
    let filler: String = (1..=80).map(|n| format!("line {n}\n")).collect();
    format!("a needle\n{filler}the last needle\n")
}

/// Whether `text` is drawn in the pane, which is left of the right panel.
fn in_the_pane(h: &mut Harness, text: &str) -> bool {
    h.texts(text)
        .iter()
        .any(|r| r.min.x > 180.0 && r.max.x < 1100.0)
}

/// Turns the wheel over the pane, further into its text.
fn scroll_down(h: &mut Harness) {
    h.scroll(
        Pos2::new(600.0, 400.0),
        vec2(0.0, -600.0),
        MouseWheelUnit::Point,
    );
}

fn finding_in_a_notes_pane(h: &mut Harness) {
    h.data_file("notes/alpha.md", &long_text());
    h.start_in_alpha();
    let open = h.in_panel(OPEN_IN_PANE);
    h.click(open, PointerButton::Primary);
    h.settle("the notes", |p| p.panes.len() == 2);
    h.click(Pos2::new(600.0, 300.0), PointerButton::Primary);
    h.press_shortcut(AppAction::SearchTerminal);
    assert!(h.dialog_open("find in text"));
    h.type_text("needle");
    assert_eq!(h.texts("1/2").len(), 1);
    h.record("the first of two, the second out of view");
    h.enter();
    assert_eq!(h.texts("2/2").len(), 1);
    h.record("scrolled to the second");
    h.escape();

    // The pane's eye: the side panel has one of its own.
    let eyes = h.texts("\u{1f441}");
    let eye = eyes.iter().find(|r| r.max.x < 1100.0).expect("the pane's");
    let eye = eye.center();
    h.click(eye, PointerButton::Primary);
    let notes = h.probe().panes[1].id;
    h.record("the pane shows the Markdown");
    // Find works on the text, which shows while it is open.
    h.press_shortcut(AppAction::SearchTerminal);
    assert_eq!(h.probe().focused_pane, Some(notes));
    h.type_text("needle");
    assert_eq!(h.texts("1/2").len(), 1);
    h.record("the text again while finding in it");
    h.escape();
}

fn finding_in_a_diff(h: &mut Harness) {
    let before = long_text();
    let after = before.replace("line 2\n", "needle two\n");
    h.repository("alpha", &[("long.txt", &before)]);
    h.write_file("alpha/long.txt", &after);
    open_git(h);
    open_diff(h, "long.txt");
    h.settle("the diff", |p| p.panes.len() == 2);
    scroll_down(h);
    assert!(!in_the_pane(h, "needle two"), "scrolled away");
    h.press_shortcut(AppAction::SearchTerminal);
    assert!(h.dialog_open("find in text"));
    // On that line only, and not the whole of it, which the find box would
    // then show as well.
    h.type_text("two");
    assert!(!h.texts("1/1").is_empty());
    assert!(in_the_pane(h, "needle two"), "scrolled back to it");
    h.record("scrolled to what was found");
    scroll_down(h);
    assert!(
        !in_the_pane(h, "needle two"),
        "the view is free to leave it"
    );
    h.record("scrolled away with find open");
    h.escape();
    assert!(!h.dialog_open("find in text"));
}

/// The view goes to what was found in the middle of a long text, and can be
/// scrolled away from it while find is open.
fn finding_in_the_middle_of_a_file(h: &mut Harness) {
    let text: String = (1..=200)
        .map(|n| match n {
            100 => "a needle\n".to_string(),
            n => format!("line {n}\n"),
        })
        .collect();
    h.write_file("alpha/stack.txt", &text);
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} stack.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("needle");
    assert_eq!(h.texts("1/1").len(), 1, "found");
    assert!(in_the_pane(h, "a needle"), "scrolled to it");
    h.record("scrolled to what was found");
    scroll_down(h);
    assert!(!in_the_pane(h, "a needle"), "the view is free to leave it");
    h.record("scrolled away with find open");
}

/// Picks `entry` in the menu open under the filter: the tabs are named like
/// their workspaces here, and the menu is drawn over their rows.
fn pick(h: &mut Harness, entry: &str) {
    let at = h.in_dialog(entry);
    h.click(at, PointerButton::Primary);
}

/// The second and third terminal go to `folder`, one after the other: which
/// of their two answers is read first decides which split is seen alone.
fn move_both(h: &mut Harness, folder: &std::path::Path, workspace: &str) {
    for (session, pane) in [(2, 1), (3, 2)] {
        h.change_folder(session, folder);
        h.settle("it moved", |p| {
            p.panes[pane].workspace.as_deref() == Some(workspace)
        });
    }
}

/// Three splits, the second and third of them in beta.
fn filters_that_leave_splits_empty(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    h.key(CHORD, Key::Backslash);
    h.settle("a split", |p| p.sessions.len() == 2);
    h.key(CHORD, Key::Minus);
    h.settle("a third", |p| p.sessions.len() == 3);
    let beta = h.work().join("beta");
    move_both(h, &beta, "beta");
    h.record("one split in alpha, two in beta");

    open_filter(h, "All Workspaces");
    pick(h, "alpha");
    h.record("only alpha: its split fills the window");
    open_filter(h, "alpha");
    pick(h, "beta");
    h.record("only beta: its two");
    // The filtered workspace loses its last tabs to a `cd`.
    let alpha = h.work().join("alpha");
    move_both(h, &alpha, "alpha");
    h.record("nothing to show");
    move_both(h, &beta, "beta");

    // A zoomed split the filter hides is let go.
    open_filter(h, "beta");
    h.record("the menu from beta");
    pick(h, "All Workspaces");
    h.press_shortcut(AppAction::ZoomPane);
    let zoomed = h.probe().zoomed;
    assert!(zoomed.is_some());
    open_filter(h, "All Workspaces");
    let shown = h.probe().focused_pane;
    let other = if shown == Some(h.probe().panes[0].id) {
        "beta"
    } else {
        "alpha"
    };
    pick(h, other);
    assert_eq!(h.probe().zoomed, None, "the zoom is off");
    h.record("the zoomed split was filtered away");

    // And one that leaves no split anything to show.
    open_filter(h, other);
    pick(h, "All Workspaces");
    h.press_shortcut(AppAction::ZoomPane);
    assert!(h.probe().zoomed.is_some());
    open_filter(h, "All Workspaces");
    pick(h, "gamma");
    assert_eq!(h.probe().zoomed, None, "the zoom is off");
    h.record("a workspace with no tab at all");
}
