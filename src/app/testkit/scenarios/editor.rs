//! The file editor: typing and saving, a file another program changes, a
//! save that fails, Save As, the Markdown preview and the zoom.

use std::path::PathBuf;

use egui::{Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Editor,
        &[
            ("editing_and_saving", editing_and_saving),
            ("changed_by_another_program", changed_by_another_program),
            ("asked_before_replacing", asked_before_replacing),
            ("asked_when_closing", asked_when_closing),
            ("not_utf8", not_utf8),
            ("not_utf8_dropped", not_utf8_dropped),
            ("the_files_version_gone", the_files_version_gone),
            ("edits_kept_over_a_restart", edits_kept_over_a_restart),
            ("a_save_that_fails", a_save_that_fails),
            ("a_file_that_is_not_utf8", a_file_that_is_not_utf8),
            ("saving_a_new_file", saving_a_new_file),
            ("previewing_markdown", previewing_markdown),
            ("zooming_a_document", zooming_a_document),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const NEW_FILE: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
/// How far right of a short line a click lands after its end.
const PAST_THE_LINE: f32 = 60.0;
/// The session list ends left of here.
const LIST_EDGE: f32 = 180.0;

/// Opens `name` of alpha from the file panel.
fn open(h: &mut Harness, name: &str, first_line: &str) {
    let icon = if name.ends_with(".md") {
        "\u{1f4dd}"
    } else {
        "\u{2261}"
    };
    let entry = h.in_panel(&format!("{icon} {name}"));
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows(first_line));
}

/// Puts the cursor at the end of the line that reads `line`.
fn end_of(h: &mut Harness, line: &str) {
    let at = h.find_text(line).right_center() + egui::vec2(PAST_THE_LINE, 0.0);
    h.click(at, PointerButton::Primary);
}

fn save(h: &mut Harness) {
    h.key(Modifiers::COMMAND, Key::S);
}

/// The focused editor's name in the app, and whether it has unsaved edits.
fn editor(h: &mut Harness) -> (String, bool) {
    let p = h.probe();
    let pane = p.focused_pane.and_then(|id| p.pane(id));
    let pane = pane.expect("an editor in front");
    (pane.label.clone(), pane.unsaved)
}

fn on_disk(h: &mut Harness, name: &str) -> String {
    let path = h.work().join("alpha").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn editing_and_saving(h: &mut Harness) {
    h.write_file("alpha/notes.txt", "first line\nsecond line\n");
    h.start_in_alpha();
    open(h, "notes.txt", "first line");
    end_of(h, "second line");
    h.type_text("!");
    assert_eq!(editor(h), ("* notes.txt".to_owned(), true));
    assert_eq!(on_disk(h, "notes.txt"), "first line\nsecond line\n");
    h.record("an edit, not yet saved");

    h.key(Modifiers::NONE, Key::Backspace);
    assert_eq!(editor(h), ("notes.txt".to_owned(), false));
    h.record("taken back, nothing to save");

    h.type_text(" and more");
    save(h);
    assert_eq!(editor(h), ("notes.txt".to_owned(), false));
    assert_eq!(
        on_disk(h, "notes.txt"),
        "first line\nsecond line and more\n"
    );
    h.record("saved");
    assert!(h.typed(1).is_empty());
}

fn changed_by_another_program(h: &mut Harness) {
    h.write_file("alpha/shared.txt", "as it was\n");
    h.start_in_alpha();
    open(h, "shared.txt", "as it was");

    h.write_file("alpha/shared.txt", "as another program left it\n");
    h.settle("the new text", |p| p.shows("as another program left it"));
    assert!(!editor(h).1);
    h.record("read again");

    end_of(h, "as another program left it");
    h.type_text(", and me");
    // The other program's text is not read, and saving writes over it without
    // a word: see docs/restructure/bugs.md.
    h.write_file("alpha/shared.txt", "changed once more\n");
    h.settle("the edit kept", |p| !p.shows("changed once more"));
    assert!(h.probe().shows("as another program left it, and me"));
    assert_eq!(editor(h), ("* shared.txt".to_owned(), true));
    h.record("not read over edits of one's own");
}

/// A folder put where the file was: the save can't be written.
fn a_save_that_fails(h: &mut Harness) {
    h.write_file("alpha/held.txt", "text\n");
    h.start_in_alpha();
    open(h, "held.txt", "text");
    end_of(h, "text");
    h.type_text(" kept");
    let path = h.work().join("alpha").join("held.txt");
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("a folder in its place");
    save(h);
    assert_eq!(editor(h), ("! held.txt".to_owned(), true));
    assert!(h.probe().shows("text kept"), "the edit is still there");
    h.record("the save failed");

    std::fs::remove_dir(&path).expect("out of the way");
    save(h);
    assert_eq!(editor(h), ("held.txt".to_owned(), false));
    assert_eq!(on_disk(h, "held.txt"), "text kept\n");
    h.record("and worked once it could");
}

/// Saved without an edit, it is not what it was.
fn a_file_that_is_not_utf8(h: &mut Harness) {
    let path = h.write_file("alpha/latin.txt", "");
    std::fs::write(&path, b"caf\xe9\n").expect("written");
    h.start_in_alpha();
    open(h, "latin.txt", "caf\u{fffd}");
    assert_eq!(editor(h), ("latin.txt".to_owned(), false));
    h.record("a byte that is not UTF-8, drawn as a mark");
    end_of(h, "caf\u{fffd}");
    save(h);
    // The byte is gone for good: see docs/restructure/bugs.md.
    assert_eq!(std::fs::read(&path).expect("there"), b"caf\xef\xbf\xbd\n");
}

/// Asks for Save As, the picker answering `picked` (cancelled with none).
fn save_as(h: &mut Harness, picked: &[PathBuf]) {
    h.answer_picker(picked);
    save(h);
}

fn saving_a_new_file(h: &mut Harness) {
    h.start_in_alpha();
    h.key(NEW_FILE, Key::N);
    let (name, _) = editor(h);
    let box_at = h.find_text("1").right_center() + egui::vec2(PAST_THE_LINE, 0.0);
    h.click(box_at, PointerButton::Primary);
    h.type_text("# A title");
    assert_eq!(editor(h), (format!("* {name}"), true));
    h.record("a new file typed in");

    save_as(h, &[]);
    assert_eq!(h.asked().len(), 1, "the picker was asked");
    assert_eq!(editor(h), (format!("* {name}"), true), "cancelled");

    // No file system takes a name of 300 characters.
    let too_long = h.work().join("alpha").join("n".repeat(300));
    save_as(h, &[too_long]);
    let failed = format!("! {name}");
    h.settle("the failure", |p| p.panes[1].label == failed);
    h.record("a name too long to save under");

    let path = h.work().join("alpha").join("made.md");
    save_as(h, &[path]);
    h.settle("saved", |p| p.panes[1].label == "made.md");
    assert!(!editor(h).1);
    assert_eq!(on_disk(h, "made.md"), "# A title");
    h.record("saved as a Markdown file");
}

fn previewing_markdown(h: &mut Harness) {
    h.write_file("alpha/page.md", "# Heading\n\nSome **bold** words.\n");
    h.start_in_alpha();
    open(h, "page.md", "Heading");
    // The source keeps its marks; the preview draws what they mean.
    let shows_source = |h: &mut Harness| !h.texts("**").is_empty();
    let at_first = shows_source(h);
    h.record("a Markdown file opened");
    let toggle = |h: &mut Harness| {
        let eyes = h.texts("\u{1f441}");
        // The first is over the editor; the notes have their own.
        let eye = eyes.iter().find(|r| r.min.x < 1100.0).expect("its toggle");
        h.click(eye.center(), PointerButton::Primary);
    };
    toggle(h);
    assert_ne!(shows_source(h), at_first, "the other view");
    h.record("the other view");
    h.key(CHORD, Key::M);
    assert_eq!(shows_source(h), at_first);
    h.record("and back by key");
}

/// Turns the wheel with the command key held, over the document.
fn wheel(h: &mut Harness, at: Pos2, notches: f32) {
    h.hold(Modifiers::COMMAND);
    h.scroll(at, Vec2::new(0.0, notches), MouseWheelUnit::Line);
    h.hold(Modifiers::NONE);
}

fn zooming_a_document(h: &mut Harness) {
    h.write_file("alpha/big.txt", "read this\n");
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    h.settle("two splits", |p| p.splits.len() == 2);
    open(h, "big.txt", "read this");
    h.show(1, "beside\r\n");
    let height = |h: &mut Harness| h.find_text("read this").height();
    // The one in the pane, not the session list's last line of it.
    let terminal = |h: &mut Harness| {
        let found = h.texts("beside");
        let beside = found.iter().find(|r| r.min.x > LIST_EDGE);
        beside.expect("the terminal shows it").height()
    };
    let (at_first, beside) = (height(h), terminal(h));
    let document = h.find_text("read this").center();
    wheel(h, document, 3.0);
    let zoomed = height(h);
    assert!(zoomed > at_first, "larger");
    assert_eq!(terminal(h), beside, "only the document");
    h.record("zoomed in, saying by how much");

    // Past the second it takes to be saved.
    h.advance(std::time::Duration::from_secs(2));
    h.restart();
    h.settle("the file again", |p| p.shows("read this"));
    assert_eq!(height(h), zoomed);
    h.record("kept over a restart");
    let badge = h.probe().texts.into_iter().find(|t| t.ends_with('%'));
    let badge = h.find_text(&badge.expect("the badge")).center();
    h.click(badge, PointerButton::Primary);
    assert_eq!(height(h), at_first);
    h.record("back to 100 % by a click on it");
}

const ASKED: &str = "Replace \u{201c}shared.txt\u{201d}?";

fn press(h: &mut Harness, label: &str) {
    let at = h.find_text(label).center();
    h.click(at, PointerButton::Primary);
}

/// shared.txt with an edit, changed by another program behind it.
fn changed_behind_an_edit(h: &mut Harness) {
    h.write_file("alpha/shared.txt", "as it was\n");
    h.start_in_alpha();
    open(h, "shared.txt", "as it was");
    end_of(h, "as it was");
    h.type_text(", mine");
    h.write_file("alpha/shared.txt", "theirs\n");
    h.settle("the edit kept", |p| !p.shows("theirs"));
}

fn asked_before_replacing(h: &mut Harness) {
    changed_behind_an_edit(h);
    save(h);
    assert!(h.probe().shows(ASKED));
    assert_eq!(on_disk(h, "shared.txt"), "theirs\n");
    h.record("asked");
    h.key(Modifiers::NONE, Key::Enter);
    assert!(h.probe().shows(ASKED), "Enter answers nothing");
    press(h, "Cancel");
    assert!(!h.probe().shows(ASKED));
    assert_eq!(on_disk(h, "shared.txt"), "theirs\n");
    assert_eq!(editor(h), ("* shared.txt".to_owned(), true));

    save(h);
    press(h, "Use File's Version");
    h.settle("the file's text", |p| p.shows("theirs"));
    assert_eq!(editor(h), ("shared.txt".to_owned(), false));
    assert_eq!(on_disk(h, "shared.txt"), "theirs\n");
    h.record("the file's version");

    end_of(h, "theirs");
    h.type_text(" and mine");
    save(h);
    assert!(!h.probe().shows(ASKED), "that version was seen");
    assert_eq!(on_disk(h, "shared.txt"), "theirs and mine\n");

    h.type_text("!");
    h.write_file("alpha/shared.txt", "theirs again\n");
    save(h);
    press(h, "Replace File");
    assert_eq!(on_disk(h, "shared.txt"), "theirs and mine!\n");
    assert_eq!(editor(h), ("shared.txt".to_owned(), false));
    h.type_text("!");
    save(h);
    assert!(!h.probe().shows(ASKED));
    assert_eq!(on_disk(h, "shared.txt"), "theirs and mine!!\n");
}

fn asked_when_closing(h: &mut Harness) {
    changed_behind_an_edit(h);
    let close = |h: &mut Harness| {
        h.key(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::W);
        h.settle("asked to save", |p| p.shows("Don't Save"));
        press(h, "Save");
    };
    close(h);
    assert!(h.probe().shows(ASKED));
    press(h, "Cancel");
    assert_eq!(h.probe().panes.len(), 2, "still open");
    assert_eq!(on_disk(h, "shared.txt"), "theirs\n");
    close(h);
    press(h, "Replace File");
    assert_eq!(h.probe().panes.len(), 1, "saved and closed");
    assert_eq!(on_disk(h, "shared.txt"), "as it was, mine\n");
    h.record("saved and closed");
}

fn not_utf8(h: &mut Harness) {
    let bytes = b"caf\xe9 text\n";
    let path = h.write_file("alpha/shared.txt", "");
    std::fs::write(&path, bytes).unwrap();
    h.start_in_alpha();
    open(h, "shared.txt", "caf\u{fffd} text");
    save(h);
    assert!(!h.probe().shows(ASKED));
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "nothing to save");
    end_of(h, "caf\u{fffd} text");
    h.type_text("!");
    save(h);
    assert!(h.probe().shows(ASKED) && !h.probe().shows("Use File's Version"));
    h.record("asked");
    press(h, "Cancel");
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    save(h);
    press(h, "Replace File");
    assert_eq!(on_disk(h, "shared.txt"), "caf\u{fffd} text!\n");
}

fn edits_kept_over_a_restart(h: &mut Harness) {
    h.write_file("alpha/shared.txt", "as it was\n");
    h.start_in_alpha();
    open(h, "shared.txt", "as it was");
    end_of(h, "as it was");
    h.type_text(", mine");
    h.restart();
    h.settle("the edit", |p| p.shows("as it was, mine"));
    save(h);
    assert!(!h.probe().shows(ASKED), "nobody changed the file");
    assert_eq!(on_disk(h, "shared.txt"), "as it was, mine\n");

    end_of(h, "as it was, mine");
    h.type_text("!");
    h.restart();
    h.write_file("alpha/shared.txt", "theirs\n");
    h.settle("the edit", |p| p.shows("as it was, mine!"));
    save(h);
    assert!(h.probe().shows(ASKED));
    assert_eq!(on_disk(h, "shared.txt"), "theirs\n");
    h.record("asked after a restart");
}

fn not_utf8_dropped(h: &mut Harness) {
    let bytes = b"caf\xe9 text\n";
    let path = h.write_file("alpha/shared.txt", "");
    std::fs::write(&path, bytes).unwrap();
    h.start_in_alpha();
    let from = h.in_panel("\u{2261} shared.txt");
    h.drag(from, Pos2::new(600.0, 400.0));
    h.settle("its text", |p| p.shows("caf\u{fffd} text"));
    save(h);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    h.record("dropped on a pane");
}

fn the_files_version_gone(h: &mut Harness) {
    changed_behind_an_edit(h);
    save(h);
    assert!(h.probe().shows(ASKED));
    std::fs::remove_file(h.work().join("alpha").join("shared.txt")).unwrap();
    press(h, "Use File's Version");
    h.settle("the edits kept", |p| p.shows("as it was, mine"));
    assert_eq!(editor(h), ("! shared.txt".to_owned(), true));
    h.record("nothing to use");
    save(h);
    assert_eq!(on_disk(h, "shared.txt"), "as it was, mine\n");
}
