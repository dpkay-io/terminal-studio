//! What is written, read again or given up on in the less usual places: a
//! note typed into in a pane of its own, a new file of no workspace, a file
//! that stops being text, and conflicts whose file can't be read or written.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use super::git_steps::{open_git, record_the_flash};
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Editor,
        &[
            ("a_note_typed_in_its_pane", a_note_in_its_pane),
            ("a_new_file_of_no_workspace", a_new_file_of_no_workspace),
            ("a_new_file_with_no_folder", a_new_file_with_no_folder),
            (
                "a_file_rewritten_as_something_else_than_text",
                rewritten_as_bytes,
            ),
            ("conflicts_that_cannot_be_read_or_written", broken_conflicts),
        ],
    )
}

const NEW_FILE: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
/// Longer than a note waits to be saved after the last key.
const SAVED_AFTER: Duration = Duration::from_secs(1);
const OPEN_IN_PANE: &str = "\u{2b1c}";
const PROBLEM_FILE: &str = "story.txt";

fn a_note_in_its_pane(h: &mut Harness) {
    h.data_file("notes/alpha.md", "from before");
    h.start_in_alpha();
    let open = h.in_panel(OPEN_IN_PANE);
    h.click(open, PointerButton::Primary);
    assert_eq!(h.probe().panes[1].label, "Notes \u{b7} alpha");
    // The pane's text stands left of the panel's.
    let line = h.texts("from before");
    let in_pane = line.iter().min_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let in_pane = in_pane.expect("the note is shown").right_center();
    h.click(in_pane + egui::vec2(20.0, 0.0), PointerButton::Primary);
    h.type_text(" and in the pane");
    h.advance(SAVED_AFTER);
    h.probe();
    let kept = h.data_file_text("notes/alpha.md");
    assert_eq!(kept.as_deref(), Some("from before and in the pane"));
    h.record("typed in the pane, saved, shown in the panel too");
}

/// A new file made where the terminal reports no folder is nowhere until
/// saved: the dialog starts in the active workspace's folder.
fn a_new_file_with_no_folder(h: &mut Harness) {
    h.start_in_alpha();
    let filter = h.find_text("All Workspaces").center();
    h.choose(filter, "Other");
    h.shell_prints(1, b"\x1b]7;file://\x07");
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.type_text("kept");
    let target = h.work().join("alpha/named.txt");
    h.answer_picker(std::slice::from_ref(&target));
    h.key(Modifiers::COMMAND, Key::S);
    h.settle("saved", |p| p.panes[1].label == "named.txt");
    let asked = h.asked();
    assert!(asked[0].contains("alpha"), "{asked:?}");
    h.record("saved from the active workspace's folder");
}

/// A new file made while the list is filtered to "Other" belongs to no
/// workspace, so the dialog that asks where to save it starts in the folder of
/// the one that is active.
fn a_new_file_of_no_workspace(h: &mut Harness) {
    h.start_in_alpha();
    let filter = h.find_text("All Workspaces").center();
    h.choose(filter, "Other");
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    // Listed under the active workspace, so the filter meant to keep it in
    // view hides it: see docs/restructure/bugs.md.
    assert!(h.probe().shows("No sessions match the current filter"));
    h.record("hidden by the filter it was made under");
    let filter = h.find_text("Other").center();
    h.choose(filter, "All Workspaces");
    // The box below the split's bar.
    h.click(egui::pos2(400.0, 200.0), PointerButton::Primary);
    h.type_text("kept");
    let target = h.work().join("alpha/named.txt");
    h.answer_picker(std::slice::from_ref(&target));
    h.key(Modifiers::COMMAND, Key::S);
    h.settle("saved", |p| p.panes[1].label == "named.txt");
    let asked = h.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("alpha"), "{asked:?}");
    assert_eq!(std::fs::read(target).expect("written"), b"kept");
    h.record("saved from the active workspace's folder");
}

fn rewritten_as_bytes(h: &mut Harness) {
    let file = h.write_file("alpha/was.txt", "text so far\n");
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} was.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("text so far"));
    std::fs::write(&file, [b'n', b'o', b'w', b' ', 0xff, 0xfe, b'\n']).expect("written");
    h.settle("read again", |p| p.shows("now \u{fffd}\u{fffd}"));
    h.record("what is not text shows as question marks");
}

fn story(one: &str) -> String {
    format!("title\n\n{one}\n\nend\n")
}

/// Alpha in a merge stopped on `story.txt`, the git tab open.
fn stopped_merge(h: &mut Harness) {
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

fn click_listed(h: &mut Harness) {
    let at = h.in_panel(PROBLEM_FILE);
    h.click(at, PointerButton::Primary);
}

fn broken_conflicts(h: &mut Harness) {
    stopped_merge(h);
    let file = h.work().join("alpha").join(PROBLEM_FILE);
    let conflicted = std::fs::read(&file).expect("there");

    std::fs::write(&file, story("settled by hand")).expect("written");
    click_listed(h);
    record_the_flash(h, "no markers left: nothing to resolve");
    assert_eq!(h.probe().panes.len(), 1, "no resolver");

    std::fs::write(&file, [0xff, 0xfe, b'\n']).expect("written");
    click_listed(h);
    record_the_flash(h, "not text: the flash of a failure");
    assert_eq!(h.probe().panes.len(), 1, "no resolver");

    std::fs::write(&file, conflicted).expect("written");
    click_listed(h);
    h.settle("the resolver", |p| p.shows("resolved"));
    // A folder where the file was: the choice can't be written.
    std::fs::remove_file(&file).expect("removed");
    std::fs::create_dir(&file).expect("made");
    let take = h.texts("Ours")[0].center();
    h.click(take, PointerButton::Primary);
    record_the_flash(h, "the choice could not be written");
    assert!(file.is_dir(), "left as it is");
}
