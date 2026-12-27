//! What the git, the conflict and the notes scenarios share.

use std::time::Duration;

use egui::{PointerButton, Pos2};

use crate::app::testkit::Harness;
use crate::shortcuts::AppAction;

/// Where the right panel begins, at the width it starts with.
const PANEL: f32 = PANEL_EDGE.x;

/// Where the right panel's edge is, and where it is dragged to: far enough
/// for the longest banner and its buttons.
pub(super) const PANEL_EDGE: Pos2 = Pos2::new(1100.0, 400.0);
pub(super) const WIDE_PANEL_EDGE: Pos2 = Pos2::new(700.0, 400.0);

/// Widens the right panel by its edge. At its usual width the banner of a
/// merge or a rebase pushes Continue and Abort out of it: see
/// docs/restructure/bugs.md.
pub(super) fn widen(h: &mut Harness) {
    h.drag(PANEL_EDGE, WIDE_PANEL_EDGE);
    assert!(h.probe().shows("Abort"), "the buttons are in view");
}

/// Starts in alpha with the git tab showing.
pub(super) fn open_git(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::RightTabGitDiff);
    assert_eq!(h.probe().right_tab, "GitDiff");
}

/// What git did is drawn now, the clock still standing where it was: the
/// flash that says how it went has only begun.
pub(super) fn record_the_flash(h: &mut Harness, step: &str) {
    h.wait_for("git to be done", |_| true);
    h.record_frame(step);
}

/// What is in a file of alpha, once the app has done what was due. `None`
/// when it can't be read as text.
pub(super) fn read(h: &mut Harness, name: &str) -> Option<String> {
    h.probe();
    std::fs::read_to_string(h.work().join("alpha").join(name)).ok()
}

/// Commits `text` as the file `name` of alpha, on the branch checked out.
pub(super) fn commit(h: &mut Harness, name: &str, text: &str, message: &str) {
    h.write_file(&format!("alpha/{name}"), text);
    h.git("alpha", &["add", name]);
    h.git("alpha", &["commit", "-qm", message]);
}

/// Goes back to the tab that had the keyboard before, and sees it is `pane`.
pub(super) fn back_to(h: &mut Harness, pane: u32) {
    h.press_shortcut(AppAction::SwitchToLastSession);
    assert_eq!(h.probe().focused_pane, Some(pane));
}

/// Clicks the button `label` of a dialog: the panel behind it has buttons
/// that read the same, and so may the dialog's title, higher up.
pub(super) fn dialog_button(h: &mut Harness, label: &str) {
    let found = h.texts(label);
    let button = found
        .iter()
        .filter(|r| r.max.x < PANEL)
        .max_by(|a, b| a.min.y.total_cmp(&b.min.y));
    let button = button.unwrap_or_else(|| panic!("no {label:?} in a dialog: {found:#?}"));
    h.click(button.center(), PointerButton::Primary);
}

/// How long after a click the diff of a file opens.
pub(super) const DOUBLE_CLICK: Duration = Duration::from_millis(350);

/// Clicks a changed file and waits out the pause in which a second click
/// would open the file itself. The pane that then opens is named in the
/// title bar a frame late, and nothing asks for that frame: see
/// docs/restructure/bugs.md. Time passing here draws it.
pub(super) fn open_diff(h: &mut Harness, name: &str) {
    let at = h.in_panel(name);
    h.click(at, PointerButton::Primary);
    h.advance(DOUBLE_CLICK);
    h.frame();
}

/// The file [`stopped_merge`] leaves in conflict.
pub(super) const PROBLEM_FILE: &str = "story.txt";

pub(super) fn story(one: &str) -> String {
    format!("title\n\n{one}\n\nend\n")
}

/// Alpha in a merge stopped on `story.txt`, the git tab open.
pub(super) fn stopped_merge(h: &mut Harness) {
    h.repository("alpha", &[(PROBLEM_FILE, &story("one"))]);
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    commit_story(h, "one of feature");
    h.git("alpha", &["checkout", "-q", "main"]);
    commit_story(h, "one of main");
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
}

fn commit_story(h: &mut Harness, one: &str) {
    h.write_file("alpha/story.txt", &story(one));
    h.git("alpha", &["add", PROBLEM_FILE]);
    h.git("alpha", &["commit", "-qm", one]);
}
