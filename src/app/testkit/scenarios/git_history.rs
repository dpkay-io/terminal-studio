//! The git panel's commits and what it shows of them: committing, pushing,
//! the diff views, changes made outside the app and the workspace cards' git
//! state.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use super::git_steps::{back_to, commit, dialog_button, open_git, read, record_the_flash};
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Git,
        &[
            ("committing_and_amending", committing_and_amending),
            ("a_commit_a_hook_refuses", a_commit_a_hook_refuses),
            ("pushing", pushing),
            ("the_diff_views", the_diff_views),
            ("changes_made_outside", changes_made_outside),
            ("the_workspace_cards", the_workspace_cards),
        ],
    )
}

const REFRESH: &str = "\u{21bb}";
const PREVIOUS_CHANGE: &str = "\u{2191}";
const NEXT_CHANGE: &str = "\u{2193}";
/// How long after a click the diff of a file opens.
const DOUBLE_CLICK: Duration = Duration::from_millis(350);
/// Longer than a workspace card keeps what it read of its repository.
const CARD_IS_STALE: Duration = Duration::from_secs(31);

/// A repository in alpha, one file in it changed since its commit.
fn a_change(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.write_file("alpha/kept.txt", "changed\n");
}

/// A repository in alpha and one it was pushed to, as `origin`.
fn an_origin(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    // In a folder named `.git`: what git writes there is not recorded.
    h.git(".", &["init", "-q", "--bare", "origin/.git"]);
    h.git("alpha", &["remote", "add", "origin", "../origin/.git"]);
    h.git("alpha", &["push", "-q", "origin", "main"]);
}

/// Clicks a changed file and waits out the pause in which a second click
/// would open the file itself. The pane that then opens is named in the
/// title bar a frame late, and nothing asks for that frame: see
/// docs/restructure/bugs.md. Time passing here draws it.
fn open_diff(h: &mut Harness, name: &str) {
    let at = h.in_panel(name);
    h.click(at, PointerButton::Primary);
    h.advance(DOUBLE_CLICK);
    h.frame();
}

/// The last commit's subject, in the repository in `folder`.
fn last_commit(h: &mut Harness, folder: &str) -> String {
    h.probe();
    h.git(folder, &["log", "-1", "--format=%s", "main"])
}

fn committing_and_amending(h: &mut Harness) {
    an_origin(h);
    h.write_file("alpha/kept.txt", "changed\n");
    h.git("alpha", &["add", "."]);
    open_git(h);

    h.click_text("Commit");
    h.record("asked for a message");
    h.key(Modifiers::COMMAND, Key::Enter);
    assert!(h.probe().dialog("commit"), "not without a message");
    h.type_text("second");
    h.click_text("Cancel");
    assert!(!h.probe().dialog("commit"));
    assert_eq!(last_commit(h, "alpha"), "first");
    h.click_text("Commit");
    h.type_text("second");
    dialog_button(h, "Commit");
    record_the_flash(h, "committed, and flashed");
    h.settle("committed", |p| p.shows("Committed (1)"));
    assert_eq!(last_commit(h, "alpha"), "second");
    h.record("committed");

    h.write_file("alpha/more.txt", "more\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    h.click_text("Amend last commit");
    // "second" also stands under Committed: the box is what is filled.
    h.settle("the last message", |p| !p.shows("Commit message..."));
    let boxed = h.texts("second");
    assert_eq!(boxed.len(), 2, "in the list and in the box: {boxed:#?}");
    h.record("amending, with the last message");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("amended", |p| !p.shows("Staged (1)"));
    assert_eq!(last_commit(h, "alpha"), "second");
    assert_eq!(h.git("alpha", &["rev-list", "--count", "HEAD"]), "2");
    let files = h.git("alpha", &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files, "kept.txt\nmore.txt");
    h.record("amended");

    h.write_file("alpha/third.txt", "third\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.write_file("alpha/.git/index.lock", "");
    h.click_text("Commit");
    h.type_text("refused");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "a commit that fails");
    assert_eq!(last_commit(h, "alpha"), "second");
    h.click_text("Commit");
    h.click_text("Amend last commit");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "an amend that fails");
    assert_eq!(h.git("alpha", &["rev-list", "--count", "HEAD"]), "2");
}

/// The message typed is gone with the dialog, and nothing says why git
/// refused it: see docs/restructure/bugs.md.
fn a_commit_a_hook_refuses(h: &mut Harness) {
    a_change(h);
    h.git("alpha", &["add", "."]);
    let hook = h.write_file("alpha/.git/hooks/pre-commit", "#!/bin/sh\nexit 1\n");
    // Windows runs a hook by its first line and needs no permission for it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let runnable = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&hook, runnable).expect("made runnable");
    }
    #[cfg(not(unix))]
    let _ = hook;
    open_git(h);

    h.click_text("Commit");
    h.type_text("a long explanation");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "refused by the hook");
    assert_eq!(last_commit(h, "alpha"), "first");
    assert_eq!(read(h, "kept.txt").as_deref(), Some("changed\n"));
    let staged = h.git("alpha", &["diff", "--cached", "--name-status"]);
    assert_eq!(staged, "M\tkept.txt", "still staged");
    h.click_text("Commit");
    assert!(h.probe().shows("Commit message..."), "the box is empty");
    assert!(!h.probe().shows("a long explanation"));
    h.record("the message is gone");
}

/// Opens the dialog of the panel's Push button.
fn ask_to_push(h: &mut Harness) {
    h.click_text("Push");
    assert!(h.probe().dialog("push"));
}

fn pushing(h: &mut Harness) {
    an_origin(h);
    h.write_file("alpha/kept.txt", "changed\n");
    h.git("alpha", &["commit", "-qam", "second"]);
    open_git(h);
    h.record("a commit not yet pushed");

    ask_to_push(h);
    h.record("asked before pushing");
    h.click_text("Cancel");
    assert_eq!(last_commit(h, "origin/.git"), "first");
    ask_to_push(h);
    dialog_button(h, "Push");
    h.record_frame("pushing");
    record_the_flash(h, "pushed, and flashed");
    h.settle("pushed", |p| !p.shows("Committed ("));
    assert_eq!(last_commit(h, "origin/.git"), "second");
    h.record("pushed");

    h.git("alpha", &["commit", "-q", "--amend", "-m", "rewritten"]);
    h.settle("to be pushed", |p| p.shows("rewritten"));
    ask_to_push(h);
    h.key(Modifiers::NONE, Key::Enter);
    // Not recorded: git's advice differs from one version to the next.
    h.settle("refused", |p| p.shows("Push failed"));
    assert_eq!(last_commit(h, "origin/.git"), "second");
    ask_to_push(h);
    h.click_text("Force push");
    h.record("asked before forcing it");
    h.click_text("Force Push");
    h.settle("pushed", |p| !p.shows("Committed ("));
    assert_eq!(last_commit(h, "origin/.git"), "rewritten");

    h.git("alpha", &["remote", "set-url", "origin", "../nowhere"]);
    commit(h, "kept.txt", "changed again\n", "third");
    h.settle("to be pushed", |p| p.shows("third"));
    ask_to_push(h);
    h.key(Modifiers::NONE, Key::Enter);
    h.settle("the failure", |p| p.shows("Push failed"));
    h.record("a push that fails");
}

/// Numbered lines, long enough that two changes are a screen apart.
fn numbered(changed: &[usize]) -> String {
    let line = |n| match changed.contains(&n) {
        true => format!("line {n}, changed\n"),
        false => format!("line {n}\n"),
    };
    (1..=90).map(line).collect()
}

fn the_diff_views(h: &mut Harness) {
    h.repository(
        "alpha",
        &[("data.bin", "text\n"), ("kept.txt", &numbered(&[]))],
    );
    let binary = h.work().join("alpha/data.bin");
    std::fs::write(&binary, [0xff, 0x00, 0xfe]).expect("written");
    h.write_file("alpha/kept.txt", &numbered(&[3, 80]));
    h.write_file("alpha/new.txt", "all of it\nis new\n");
    open_git(h);

    let kept = h.in_panel("kept.txt");
    open_diff(h, "kept.txt");
    h.settle("its diff", |p| p.shows("line 3, changed"));
    assert_eq!(h.probe().panes[1].kind, "diff");
    h.record("the changes of a file, inline");
    h.click_text(NEXT_CHANGE);
    assert!(h.probe().shows("2/2") && h.probe().shows("line 80, changed"));
    h.record("at the second change");
    h.click_text(PREVIOUS_CHANGE);
    assert!(h.probe().shows("1/2") && h.probe().shows("line 3, changed"));
    h.record("back at the first");
    h.click_text(NEXT_CHANGE);
    h.click_text("Side by Side");
    h.record("side by side");

    back_to(h, 0);
    open_diff(h, "kept.txt");
    assert_eq!(h.probe().focused_pane, Some(1), "it is open already");
    assert_eq!(h.probe().panes.len(), 2);
    h.record("its diff to the front again");
    open_diff(h, "new.txt");
    h.settle("the new file", |p| p.shows("all of it"));
    h.record("a new file, all of it added");

    // A diff stays as it was read: see docs/restructure/bugs.md.
    h.write_file("alpha/new.txt", "written again\n");
    back_to(h, 1);
    open_diff(h, "new.txt");
    assert_eq!(h.probe().focused_pane, Some(2));
    assert!(h.probe().shows("all of it") && !h.probe().shows("written again"));
    h.record("still as it was first read");

    h.double_click(kept);
    h.settle("an editor", |p| p.panes.len() == 4);
    assert_eq!(h.probe().panes[3].kind, "editor");

    // A file that is no longer text is shown as unchanged: see
    // docs/restructure/bugs.md.
    open_diff(h, "data.bin");
    h.settle("its diff", |p| p.panes.len() == 5);
    assert!(h.probe().shows("No changes"));
    h.record("a changed file that is not text");
}

fn changes_made_outside(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    open_git(h);
    h.record("nothing changed");

    h.write_file("alpha/kept.txt", "changed\n");
    h.settle("the change", |p| p.shows("Changes (1)"));
    h.record("a file changed by another program");

    let refresh = h.in_panel(REFRESH);
    h.click(refresh, PointerButton::Primary);
    h.record_frame("asked to look again");
    h.settle("looked", |p| !p.shows("Refreshing\u{2026}"));
    assert!(h.probe().shows("Changes (1)"));

    // Git fails, and the panel calls that clean: see docs/restructure/bugs.md.
    h.write_file("alpha/.git/index", "not an index");
    h.settle("no list", |p| p.shows("Working tree is clean"));
    h.record("git can't read its index");
}

fn the_workspace_cards(h: &mut Harness) {
    a_change(h);
    h.start_in_alpha_beside(&["beta"]);
    h.settle("the card's repository", |p| p.shows("1 changed"));
    h.record("a branch and what changed on the card");

    h.git("alpha", &["checkout", "-q", "-b", "side"]);
    h.git("alpha", &["commit", "-qam", "second"]);
    h.advance(CARD_IS_STALE);
    h.settle("the card read again", |p| {
        p.shows("side") && !p.shows("1 changed")
    });
    h.record("read again after a while");
}
