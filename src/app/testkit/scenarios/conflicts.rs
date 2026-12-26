//! Merge, rebase and cherry-pick conflicts: resolving them in the app,
//! continuing and aborting, and what goes wrong on the way.

use egui::PointerButton;

use super::git_steps::{
    back_to, commit, open_git, read, record_the_flash, widen, PANEL_EDGE, WIDE_PANEL_EDGE,
};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Conflicts,
        &[
            ("revealing_a_conflicted_file", revealing_a_conflicted_file),
            ("resolving_a_merge", resolving_a_merge),
            ("taking_both_and_all", taking_both_and_all),
            ("staging_all_during_a_merge", staging_all_during_a_merge),
            ("continue_and_abort_that_fail", continue_and_abort_that_fail),
            (
                "a_file_changed_while_resolving",
                a_file_changed_while_resolving,
            ),
            ("rebasing", rebasing),
            ("cherry_picking", cherry_picking),
            ("files_renamed_on_both_sides", files_renamed_on_both_sides),
            (
                "markers_with_the_base_in_them",
                markers_with_the_base_in_them,
            ),
        ],
    )
}

const STORY: &str = "story.txt";
/// The panel's list of files ends above this.
const LIST_BOTTOM: f32 = 500.0;
/// A story with two places far enough apart to conflict on their own.
fn story(one: &str, two: &str) -> String {
    format!("title\n\n{one}\n\na\nb\nc\nd\ne\n\n{two}\n\nend\n")
}

/// The branches `main` (checked out) and `feature`, which changed the same
/// lines of each file of `files`: its name, and it before, on main and on
/// feature.
fn diverged(h: &mut Harness, files: &[(&str, String, String, String)]) {
    let base: Vec<_> = files.iter().map(|f| (f.0, f.1.as_str())).collect();
    h.repository("alpha", &base);
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    for (name, _, _, theirs) in files {
        commit(h, name, theirs, &format!("{name} on feature"));
    }
    h.git("alpha", &["checkout", "-q", "main"]);
    for (name, _, ours, _) in files {
        commit(h, name, ours, &format!("{name} on main"));
    }
}

/// [`diverged`] by the story alone, both places of it.
fn two_stories(h: &mut Harness) {
    let base = story("one", "two");
    let ours = story("one of main", "two of main");
    let theirs = story("one of feature", "two of feature");
    diverged(h, &[(STORY, base, ours, theirs)]);
}

/// Puts the panel back: beside a wide one the resolver's buttons are out of
/// sight, see docs/restructure/bugs.md.
fn narrow(h: &mut Harness) {
    h.drag(WIDE_PANEL_EDGE, PANEL_EDGE);
}

/// Clicks a file of the panel: its name stands lower down as well.
fn pick(h: &mut Harness, name: &str) {
    let found = h.texts(name);
    let first = found.iter().find(|r| r.max.y < LIST_BOTTOM);
    let first = first.unwrap_or_else(|| panic!("{name:?} is not listed: {found:#?}"));
    h.click(first.center(), PointerButton::Primary);
}

/// Opens the resolver of a conflicted file.
fn resolve(h: &mut Harness, name: &str) {
    pick(h, name);
    h.settle("the resolver", |p| p.shows("resolved"));
}

/// Clicks the first button that reads `button`, that of the first conflict
/// still open.
fn take(h: &mut Harness, button: &str) {
    let found = h.texts(button);
    let first = found.first().unwrap_or_else(|| panic!("no {button:?}"));
    h.click(first.center(), PointerButton::Primary);
}

fn log(h: &mut Harness, format: &str) -> String {
    h.probe();
    h.git("alpha", &["log", "-1", &format!("--format={format}")])
}

/// Stages a file as a terminal would, and waits until the panel shows it.
fn stage_outside(h: &mut Harness, name: &str) {
    h.git("alpha", &["add", name]);
    h.settle("no conflict left", |p| !p.shows("Conflicts ("));
}

/// The palette's "Reveal file in explorer" shows the file of a resolver, and
/// from a terminal does nothing.
fn revealing_a_conflicted_file(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    h.press_shortcut(AppAction::ToggleRightSidebar);
    reveal(h);
    assert!(!h.probe().right_panel, "a terminal has no file to show");
    h.press_shortcut(AppAction::ToggleRightSidebar);
    widen(h);
    narrow(h);
    resolve(h, STORY);
    h.press_shortcut(AppAction::ToggleRightSidebar);
    reveal(h);
    let p = h.probe();
    assert!(
        p.right_panel && p.right_tab == "Directory",
        "{}",
        p.right_tab
    );
    h.record("the file of the resolver in the tree");
}

fn reveal(h: &mut Harness) {
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("Reveal file");
    h.enter();
}

fn resolving_a_merge(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    // The message's first line stands where the branch's name should: see
    // docs/restructure/bugs.md.
    assert!(h.probe().shows("Merging branch 'Merge branch 'feature''"));
    assert!(!h.probe().shows("Abort"), "pushed out of the panel");
    h.record("a merge with a conflict");
    widen(h);
    h.record("the panel widened to reach the buttons");
    h.click_text("Continue");
    // A button that did something would have git answer with a flash.
    record_the_flash(h, "Continue, greyed out, does nothing");
    assert!(h.probe().shows("Conflicts (1)"));
    narrow(h);

    resolve(h, STORY);
    h.record("both conflicts, inline");
    take(h, "Ours");
    let half = read(h, STORY).expect("there");
    assert!(half.starts_with("title\n\none of main\n"));
    assert!(half.contains("<<<<<<< HEAD\ntwo of main\n=======\ntwo of feature\n>>>>>>> feature\n"));
    h.record("one taken from main");
    h.click_text("Side by Side");
    h.record("side by side");
    take(h, "Theirs");
    assert_eq!(read(h, STORY), Some(story("one of main", "two of feature")));
    h.record("the other from the branch");

    // Nothing in the panel stages it: see docs/restructure/bugs.md.
    assert!(h.probe().shows("Conflicts (1)") && h.texts("+").is_empty());
    stage_outside(h, STORY);
    widen(h);
    h.record("staged from outside, it can continue");
    h.click_text("Continue");
    record_the_flash(h, "continued, and flashed");
    h.settle("merged", |p| !p.shows("Merging"));
    assert_eq!(log(h, "%s"), "Merge branch 'feature'");
    assert_eq!(log(h, "%P").split(' ').count(), 2);
    h.record("merged");
}

fn taking_both_and_all(h: &mut Harness) {
    let base = story("one", "two");
    let ours = story("one of main", "two of main");
    let theirs = story("one of feature", "two of feature");
    let crlf = |text: &str| text.replace('\n', "\r\n");
    diverged(
        h,
        &[
            (STORY, base.clone(), ours.clone(), theirs.clone()),
            ("windows.txt", crlf(&base), crlf(&ours), crlf(&theirs)),
        ],
    );
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);

    resolve(h, STORY);
    take(h, "Both");
    take(h, "All Theirs");
    let both = "one of main\none of feature";
    assert_eq!(read(h, STORY), Some(story(both, "two of feature")));
    h.record("both, then all the rest from the branch");

    resolve(h, "windows.txt");
    take(h, "All Ours");
    // The file's line endings are gone: see docs/restructure/bugs.md.
    assert_eq!(read(h, "windows.txt"), Some(ours));
    h.record("all from main");
}

/// Stage All marks what is still in conflict as resolved, markers and all:
/// see docs/restructure/bugs.md.
fn staging_all_during_a_merge(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    h.write_file("alpha/notes.txt", "not part of the merge\n");
    open_git(h);
    // The banner pushes the header's button out of the panel as well.
    widen(h);
    let plus = h.texts("+");
    assert_eq!(plus.len(), 2, "Stage All and the one file: {plus:#?}");
    let all = plus.iter().min_by(|a, b| a.min.y.total_cmp(&b.min.y));
    let all = all.expect("two of them").center();
    h.click(all, PointerButton::Primary);
    h.settle("no conflict left", |p| !p.shows("Conflicts ("));
    h.record("the conflict counts as resolved");
    h.click_text("Continue");
    h.settle("merged", |p| !p.shows("Merging"));
    let committed = h.git("alpha", &["show", &format!("HEAD:{STORY}")]);
    assert!(committed.contains("<<<<<<< HEAD"), "{committed}");
    h.record("the markers are committed");
}

fn continue_and_abort_that_fail(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    widen(h);
    let lock = h.write_file("alpha/.git/index.lock", "");
    h.settle("still merging", |p| p.shows("Merging"));
    h.click_text("Abort");
    record_the_flash(h, "an abort that fails");
    assert!(h.probe().shows("Merging"));

    std::fs::remove_file(&lock).expect("removed");
    h.click_text("Abort");
    record_the_flash(h, "aborted, and flashed");
    h.settle("aborted", |p| !p.shows("Merging"));
    assert_eq!(read(h, STORY), Some(story("one of main", "two of main")));
    h.record("aborted");

    h.git_stops("alpha", &["merge", "feature"]);
    h.settle("merging again", |p| p.shows("Merging"));
    h.write_file("alpha/story.txt", "settled\n");
    stage_outside(h, STORY);
    h.write_file("alpha/.git/index.lock", "");
    h.settle("still staged", |p| p.shows("Staged (1)"));
    h.click_text("Continue");
    record_the_flash(h, "a continue that fails");
    assert!(h.probe().shows("Merging"));
    std::fs::remove_file(&lock).expect("removed");
    h.click_text("Continue");
    h.settle("merged", |p| !p.shows("Merging"));
    assert_eq!(log(h, "%s"), "Merge branch 'feature'");
}

/// The resolver writes what it read when it was opened, over whatever the
/// file holds by then: see docs/restructure/bugs.md.
fn a_file_changed_while_resolving(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    h.write_file("alpha/story.txt", "settled in another editor\n");
    take(h, "Ours");
    let written = read(h, STORY).expect("there");
    assert!(written.starts_with("title\n\none of main\n"));
    assert!(!written.contains("another editor"), "the edit is gone");
    h.record("the other editor's text is gone");

    widen(h);
    h.click_text("Abort");
    h.settle("aborted", |p| !p.shows("Merging"));
    assert_eq!(read(h, STORY), Some(story("one of main", "two of main")));
    narrow(h);
    take(h, "Theirs");
    assert_eq!(read(h, STORY), Some(story("one of main", "two of feature")));
    h.record("and the aborted merge is written back");
}

/// `topic` changed the same line twice and is rebased onto a `main` that
/// changed it too: keeping main's in the first step makes the second conflict.
fn rebasing(h: &mut Harness) {
    h.repository("alpha", &[(STORY, &story("one", "two"))]);
    h.git("alpha", &["checkout", "-q", "-b", "topic"]);
    commit(h, STORY, &story("one of topic", "two"), "topic once");
    commit(
        h,
        STORY,
        &story("one of topic, again", "two"),
        "topic twice",
    );
    h.git("alpha", &["checkout", "-q", "main"]);
    commit(h, STORY, &story("one of main", "two"), "main");
    h.git("alpha", &["checkout", "-q", "topic"]);
    h.git_stops("alpha", &["rebase", "main"]);
    open_git(h);
    // The commit's whole id stands where a branch's name should: see
    // docs/restructure/bugs.md.
    h.record("the first of two steps");
    widen(h);
    let lock = h.write_file("alpha/.git/index.lock", "");
    h.settle("still rebasing", |p| p.shows("Rebasing"));
    h.click_text("Abort");
    record_the_flash(h, "an abort that fails");
    assert!(h.probe().shows("Rebasing"));
    std::fs::remove_file(&lock).expect("removed");

    h.click_text("Abort");
    h.settle("aborted", |p| !p.shows("Rebasing"));
    assert_eq!(log(h, "%s"), "topic twice");
    h.record("aborted");

    narrow(h);
    h.git_stops("alpha", &["rebase", "main"]);
    h.settle("rebasing again", |p| p.shows("step 1/2"));
    resolve(h, STORY);
    take(h, "Ours");
    stage_outside(h, STORY);
    // Keeping what main has leaves nothing to commit: give it something.
    h.write_file("alpha/story.txt", &story("one of main, kept", "two"));
    stage_outside(h, STORY);
    widen(h);
    h.click_text("Continue");
    // Git ends with an error when the next step conflicts, and the app
    // flashes it as one: see docs/restructure/bugs.md.
    record_the_flash(h, "stopped at the next conflict");
    h.settle("the second step", |p| p.shows("step 2/2"));
    h.record("the second step conflicts too");

    // The pane of the first step comes back, with that step's text: see
    // docs/restructure/bugs.md.
    narrow(h);
    back_to(h, 0);
    pick(h, STORY);
    assert_eq!(h.probe().focused_pane, Some(1), "the pane it had");
    assert!(h.probe().shows("1/1 resolved"));
    h.record("the first step's pane, to the front");
    h.write_file("alpha/story.txt", &story("one of both", "two"));
    stage_outside(h, STORY);
    widen(h);
    h.click_text("Continue");
    h.settle("rebased", |p| !p.shows("Rebasing"));
    assert_eq!(log(h, "%s"), "topic twice");
    assert_eq!(read(h, STORY), Some(story("one of both", "two")));
    h.record("rebased");
}

fn cherry_picking(h: &mut Harness) {
    let base = story("one", "two");
    let ours = story("one of main", "two");
    let theirs = story("one of feature", "two");
    diverged(h, &[(STORY, base, ours.clone(), theirs.clone())]);
    h.git_stops("alpha", &["cherry-pick", "feature"]);
    open_git(h);
    h.record("a cherry-pick with a conflict");

    resolve(h, STORY);
    take(h, "Ours");
    stage_outside(h, STORY);
    // Nothing is left of the commit, and git says so to nobody.
    h.click_text("Continue");
    record_the_flash(h, "nothing left to commit");
    assert!(h.probe().shows("Cherry-picking"));
    // Something staged for the abort to take back.
    h.write_file("alpha/story.txt", &story("one, half done", "two"));
    h.git("alpha", &["add", STORY]);
    let lock = h.write_file("alpha/.git/index.lock", "");
    h.settle("still picking", |p| p.shows("Cherry-picking"));
    h.click_text("Abort");
    record_the_flash(h, "an abort that fails");
    assert!(h.probe().shows("Cherry-picking"));
    std::fs::remove_file(&lock).expect("removed");
    h.click_text("Abort");
    h.settle("aborted", |p| !p.shows("Cherry-picking"));
    assert_eq!(read(h, STORY), Some(ours.clone()));
    assert_eq!(log(h, "%s"), "story.txt on main");
    h.record("aborted");

    h.git_stops("alpha", &["cherry-pick", "feature"]);
    h.settle("picking again", |p| p.shows("Cherry-picking"));
    h.write_file("alpha/story.txt", &theirs);
    stage_outside(h, STORY);
    h.click_text("Continue");
    h.settle("picked", |p| !p.shows("Cherry-picking"));
    assert_eq!(log(h, "%s"), "story.txt on feature");
    assert_eq!(read(h, STORY), Some(theirs));
    h.record("picked");
}

fn files_renamed_on_both_sides(h: &mut Harness) {
    h.repository("alpha", &[(STORY, &story("one", "two"))]);
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    h.git("alpha", &["mv", STORY, "theirs.txt"]);
    h.git("alpha", &["commit", "-qm", "renamed on feature"]);
    h.git("alpha", &["checkout", "-q", "main"]);
    h.git("alpha", &["mv", STORY, "ours.txt"]);
    h.git("alpha", &["commit", "-qm", "renamed on main"]);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    // Git counts three conflicts and the panel none: see
    // docs/restructure/bugs.md.
    assert!(!h.probe().shows("Conflicts ("));
    h.record("no conflict listed, and Continue offered");
    widen(h);
    h.click_text("Continue");
    record_the_flash(h, "git will not");
    assert!(h.probe().shows("Merging"));
}

/// With `merge.conflictStyle = diff3` the text both sides started from is
/// marked too, and counts as part of "ours": see docs/restructure/bugs.md.
fn markers_with_the_base_in_them(h: &mut Harness) {
    let base = story("one", "two");
    let ours = story("one of main", "two");
    let theirs = story("one of feature", "two");
    diverged(h, &[(STORY, base, ours, theirs)]);
    h.git("alpha", &["config", "merge.conflictStyle", "diff3"]);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    h.record("the base shown as part of ours");
    take(h, "Ours");
    let written = read(h, STORY).expect("there");
    // The base commit's id is the same every time: its date is.
    let ours_with_the_base = "one of main\n||||||| 0878d4a\none";
    assert_eq!(written, story(ours_with_the_base, "two"));
    h.record("markers written into the resolved file");
}
