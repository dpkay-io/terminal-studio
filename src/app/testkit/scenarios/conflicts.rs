//! Merge, rebase and cherry-pick conflicts: resolving them in the app,
//! continuing and aborting, and what goes wrong on the way.

use egui::PointerButton;

use super::git_steps::{back_to, commit, open_git, read, record_the_flash};
use super::same_frame::send_click;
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
            ("two_choices_before_a_frame_is_drawn", two_choices_at_once),
            (
                "a_double_click_on_all_ours_in_a_changed_file",
                all_ours_double_clicked,
            ),
            (
                "a_choice_made_twice_as_its_conflict_is_gone",
                chosen_twice_as_it_is_gone,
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
    // On two lines, for the panel is narrow.
    assert!(h.probe().shows("Merging branch ") && h.probe().shows("'feature'"));
    h.record("a merge with a conflict");
    h.click_text("Continue");
    // A button that did something would have git answer with a flash.
    record_the_flash(h, "Continue, greyed out, does nothing");
    assert!(h.probe().shows("Conflicts (1)"));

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

    take(h, "+");
    h.settle("no conflict left", |p| !p.shows("Conflicts ("));
    h.record("marked as resolved, it can continue");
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
    assert_eq!(read(h, "windows.txt"), Some(crlf(&ours)));
    h.record("all from main");
}

/// Stage All leaves alone what is still in conflict, and marking such a file
/// as resolved is refused.
fn staging_all_during_a_merge(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    h.write_file("alpha/notes.txt", "not part of the merge\n");
    open_git(h);
    let plus = h.texts("+");
    assert_eq!(
        plus.len(),
        3,
        "the conflict, Stage All, the file: {plus:#?}"
    );
    h.click(plus[1].center(), PointerButton::Primary);
    h.settle("the file staged", |p| p.shows("Staged (1)"));
    assert!(h.probe().shows("Conflicts (1)"));
    h.record("all but the conflict staged");
    take(h, "+");
    h.settle("refused", |p| p.shows("Can't stage story.txt"));
    assert!(h.probe().shows("Conflicts (1)"));
    h.record("not with markers in it");
    // The file may show markers as an example.
    h.click_text("Mark as Resolved Anyway");
    h.settle("taken at the user's word", |p| p.shows("Staged (2)"));
    assert!(!h.probe().shows("Can't stage story.txt"));
    h.record("marked as resolved anyway");
}

fn continue_and_abort_that_fail(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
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

/// The resolver never writes over what another program wrote.
fn a_file_changed_while_resolving(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    let edited = read(h, STORY).expect("there").replace("title", "edited");
    h.write_file("alpha/story.txt", &edited);
    take(h, "Ours");
    assert_eq!(read(h, STORY), Some(edited), "the edit is kept");
    h.record("the file as it is now, and the pane says so");
    take(h, "Ours");
    let written = read(h, STORY).expect("there");
    assert!(written.starts_with("edited\n\none of main\n"));

    h.click_text("Abort");
    h.settle("aborted", |p| !p.shows("Merging"));
    let restored = Some(story("one of main", "two of main"));
    assert_eq!(read(h, STORY), restored);
    take(h, "Theirs");
    assert_eq!(read(h, STORY), restored);
    h.record("nothing left to resolve");
}

/// The bug: the second of two choices clicked before a frame was drawn was
/// lost, inline as side by side.
fn two_choices_at_once(h: &mut Harness) {
    two_stories(h);
    for side_by_side in [false, true] {
        h.git_stops("alpha", &["merge", "feature"]);
        if side_by_side {
            pick(h, STORY);
            h.settle("in conflict again", |p| p.shows("0/2 resolved"));
            h.click_text("Side by Side");
        } else {
            open_git(h);
            resolve(h, STORY);
        }
        let ours: Vec<_> = h.texts("Ours").iter().map(|r| r.center()).collect();
        assert_eq!(ours.len(), 2, "one for each conflict");
        for at in ours {
            h.send_move(at);
            send_click(h);
        }
        h.record(if side_by_side {
            "both chosen, side by side"
        } else {
            "both chosen, inline"
        });
        assert_eq!(read(h, STORY), Some(story("one of main", "two of main")));
        h.git("alpha", &["merge", "--abort"]);
        h.settle("aborted", |p| !p.shows("Merging"));
    }
}

/// Another program resolved the first conflict: the choice shows that, and
/// the click after it, aimed at the pane as it was, is not made for the
/// conflict that is the first one now.
fn chosen_twice_as_it_is_gone(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    let ours = h.texts("Ours").first().expect("two of them").center();
    let conflicts = read(h, STORY).expect("there");
    let first = "<<<<<<< HEAD\none of main\n=======\none of feature\n>>>>>>> feature\n";
    let edited = conflicts.replace(first, "one, elsewhere\n");
    assert_ne!(edited, conflicts);
    h.write_file("alpha/story.txt", &edited);
    h.move_to(ours);
    for _ in 0..2 {
        send_click(h);
        h.frame();
    }
    assert_eq!(read(h, STORY), Some(edited), "nothing is chosen");
    h.record("the one conflict left, and the pane says why");

    take(h, "Ours");
    let chosen = story("one, elsewhere", "two of main");
    assert_eq!(read(h, STORY), Some(chosen));
}

/// The bug: the first click showed what another program had written, the
/// second one decided every conflict in it.
fn all_ours_double_clicked(h: &mut Harness) {
    two_stories(h);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    let edited = read(h, STORY).expect("there").replace("title", "edited");
    let all_ours = h.find_text("All Ours").center();
    h.write_file("alpha/story.txt", &edited);
    h.click(all_ours, PointerButton::Primary);
    // The file is drawn as it is now before the second click of the two.
    h.frame();
    h.button(PointerButton::Primary, true);
    h.button(PointerButton::Primary, false);
    assert_eq!(read(h, STORY), Some(edited), "nothing is chosen");
    h.record("the file as it is now, nothing chosen in it");

    take(h, "All Ours");
    let chosen = story("one of main", "two of main").replace("title", "edited");
    assert_eq!(read(h, STORY), Some(chosen), "it was seen by now");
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
    h.record("the first of two steps");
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

    h.git_stops("alpha", &["rebase", "main"]);
    h.settle("rebasing again", |p| p.shows("step 1 of 2"));
    resolve(h, STORY);
    take(h, "Ours");
    stage_outside(h, STORY);
    // Keeping what main has leaves nothing to commit: give it something.
    h.write_file("alpha/story.txt", &story("one of main, kept", "two"));
    stage_outside(h, STORY);
    h.click_text("Continue");
    record_the_flash(h, "stopped at the next conflict");
    h.settle("the second step", |p| p.shows("step 2 of 2"));
    h.record("the second step conflicts too");

    back_to(h, 0);
    pick(h, STORY);
    assert_eq!(h.probe().focused_pane, Some(1), "the pane it had");
    assert!(h.probe().shows("0/1 resolved"));
    h.record("the same pane, with this step's conflict");
    h.write_file("alpha/story.txt", &story("one of both", "two"));
    stage_outside(h, STORY);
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
    h.click_text("Continue");
    record_the_flash(h, "nothing left to commit, and git's advice");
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
    assert!(h.probe().shows("Conflicts (3)"));
    h.record("each name of it is a conflict");
    pick(h, STORY);
    h.settle("why", |p| p.shows("Nothing to choose"));
    h.record("a name that is gone has nothing to choose from");
    for left in ["Conflicts (2)", "Conflicts (1)"] {
        take(h, "+");
        h.settle("one less", |p| p.shows(left));
    }
    take(h, "+");
    h.settle("none left", |p| !p.shows("Conflicts ("));
    h.click_text("Continue");
    h.settle("merged", |p| !p.shows("Merging"));
    assert_eq!(h.git("alpha", &["ls-files"]), "ours.txt\ntheirs.txt");
}

/// With `merge.conflictStyle = diff3` the text both sides started from is
/// marked too, and is part of neither.
fn markers_with_the_base_in_them(h: &mut Harness) {
    let base = story("one", "two");
    let ours = story("one of main", "two");
    let theirs = story("one of feature", "two");
    diverged(h, &[(STORY, base, ours, theirs)]);
    h.git("alpha", &["config", "merge.conflictStyle", "diff3"]);
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    resolve(h, STORY);
    h.record("the base is no part of ours");
    take(h, "Ours");
    let written = read(h, STORY).expect("there");
    assert_eq!(written, story("one of main", "two"));
}
