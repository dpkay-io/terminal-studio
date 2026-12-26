//! Two things done before one frame, as after a slow one: a tab closed in the
//! frame that types in it, saves it or chooses in it.

use std::time::Duration;

use egui::{vec2, Event, Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("a_file_typed_into_as_its_tab_closes", typed_into_a_file),
            (
                "a_new_file_pasted_into_as_its_tab_closes",
                pasted_into_a_new_file,
            ),
            ("a_note_typed_into_as_its_pane_closes", typed_into_a_note),
            ("a_save_asked_as_its_tab_closes", saved_as_it_closes),
            ("enter_pressed_as_a_tab_closes", enter_as_it_closes),
            ("a_save_that_asks_as_its_tab_closes", asked_as_it_closes),
            ("a_conflict_settled_as_its_tab_closes", settled_as_it_closes),
            ("typing_as_a_click_closes_the_tab", clicked_away),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const NEW_FILE: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
/// Longer than a note waits to be saved after the last key.
const SAVED_AFTER: Duration = Duration::from_secs(1);
const OPEN_IN_PANE: &str = "\u{2b1c}";

/// Closes the focused tab in the frame that brings whatever was sent.
fn close_at_once(h: &mut Harness) {
    h.keys_at_once(&[(CHORD, Key::W)]);
}

/// A click whose press and release are left for the next frame.
fn click_unseen(h: &mut Harness, at: Pos2) {
    h.move_to(at);
    press_unseen(h);
}

/// The same where the pointer is: moving it draws a frame.
fn press_unseen(h: &mut Harness) {
    h.send_button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
}

/// Alpha with `name`, holding "kept", in an editor that has the keyboard.
fn editing(h: &mut Harness, name: &str) {
    h.write_file(&format!("alpha/{name}"), "kept\n");
    h.start_in_alpha();
    let entry = h.in_panel(&format!("\u{2261} {name}"));
    h.click(entry, PointerButton::Primary);
    h.settle("the file", |p| p.shows("kept"));
    let line = h.find_text("kept").right_center();
    h.click(line, PointerButton::Primary);
}

fn on_disk(h: &Harness, name: &str) -> String {
    std::fs::read_to_string(h.work().join("alpha").join(name)).expect("it is there")
}

fn asked(h: &mut Harness, typed: &str) {
    let p = h.probe();
    assert!(p.dialog("save changes"), "no question: {:?}", p.dialogs);
    assert_eq!(p.panes.len(), 2, "still open");
    assert!(p.shows(typed));
}

fn typed_into_a_file(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    close_at_once(h);
    asked(h, "kept and typed");
    h.record("asked, with the typed text there");
    h.click_text("Save");
    h.settle("closed", |p| p.panes.len() == 1);
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
}

fn pasted_into_a_new_file(h: &mut Harness) {
    h.start_in_alpha();
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.send(Event::Paste("pasted".into()));
    close_at_once(h);
    asked(h, "pasted");
    h.record("asked, with the pasted text there");
}

fn typed_into_a_note(h: &mut Harness) {
    h.data_file("notes/alpha.md", "from before");
    h.start_in_alpha();
    let open = h.in_panel(OPEN_IN_PANE);
    h.click(open, PointerButton::Primary);
    // The pane's text stands left of the panel's.
    let line = h.texts("from before");
    let in_pane = line.iter().min_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let in_pane = in_pane.expect("the note is shown").right_center();
    h.click(in_pane + vec2(20.0, 0.0), PointerButton::Primary);
    h.send(Event::Text(" and typed".into()));
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed: a note saves itself");
    h.advance(SAVED_AFTER);
    h.probe();
    let kept = h.data_file_text("notes/alpha.md");
    assert_eq!(kept.as_deref(), Some("from before and typed"));
    h.record("the typed text is in the note");
}

fn saved_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    let p = h.probe();
    assert_eq!((p.panes.len(), p.dialogs.len()), (1, 0), "saved, so closed");
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
    h.record("saved and closed");
}

/// Enter was typed for the text: it is no answer to a question nobody had
/// seen.
fn enter_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    h.keys_at_once(&[(CHORD, Key::W), (Modifiers::NONE, Key::Enter)]);
    asked(h, "kept and typed");
    assert_eq!(on_disk(h, "story.txt"), "kept\n", "not saved yet");
    h.record("asked, and not answered");
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().panes.len(), 1, "that one is an answer");
    assert!(on_disk(h, "story.txt").starts_with("kept and typed\n"));
}

/// The file was changed by another program: one question, and the tab closes
/// once it is answered.
fn asked_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.type_text(" and typed");
    h.write_file("alpha/story.txt", "changed elsewhere\n");
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    let p = h.probe();
    assert_eq!((p.panes.len(), p.dialogs.len()), (2, 1), "{:?}", p.dialogs);
    h.record("asked once");
    h.click_text("Replace File");
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
}

fn settled_as_it_closes(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "one\n")]);
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    for (branch, text) in [("feature", "of feature\n"), ("main", "of main\n")] {
        h.git("alpha", &["checkout", "-q", branch]);
        h.write_file("alpha/story.txt", text);
        h.git("alpha", &["commit", "-qam", branch]);
    }
    h.git_stops("alpha", &["merge", "feature"]);
    super::git_steps::open_git(h);
    let listed = h.in_panel("story.txt");
    h.click(listed, PointerButton::Primary);
    h.settle("the resolver", |p| p.shows("resolved"));
    let take = h.texts("Ours")[0].center();
    click_unseen(h, take);
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h, "story.txt"), "of main\n");
    h.record("the choice is in the file");
}

/// The \u{2716} on the split's bar, and the \u{d7} in the session list.
fn clicked_away(h: &mut Harness) {
    editing(h, "story.txt");
    let cross = h.texts("\u{2716}")[0].center();
    h.move_to(cross);
    h.send(Event::Text(" one".into()));
    press_unseen(h);
    h.frame();
    asked(h, "kept one");
    h.record("asked by a click on the bar");
    h.click_text("Cancel");

    let row = h.in_list("* story.txt");
    h.key(Modifiers::COMMAND, Key::S);
    h.settle("saved", |p| !p.panes[1].unsaved);
    let line = h.find_text("kept one").right_center();
    h.click(line, PointerButton::Primary);
    h.move_to(row);
    let cross = h.texts("\u{d7}");
    let cross = cross.iter().find(|c| (c.center().y - row.y).abs() < 8.0);
    let cross = cross.expect("the row's own").center();
    h.move_to(cross);
    h.send(Event::Text(" two".into()));
    press_unseen(h);
    h.frame();
    asked(h, "two");
    h.record("asked by a click in the list");
}
