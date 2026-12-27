//! Notes: typed and saved, one for each workspace, linked to a file of the
//! user's own, merged and unlinked, and what another program does to them.

use egui::{Key, Modifiers, PointerButton};

use super::git_steps::back_to;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::app::ui::note_preview::NOTES_PLACEHOLDER;
use crate::shortcuts::AppAction;
use crate::util::REVEAL_IN_FILE_MANAGER_LABEL;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Notes,
        &[
            ("typing_and_saving", typing_and_saving),
            ("each_workspace_its_own", each_workspace_its_own),
            ("linking_and_unlinking", linking_and_unlinking),
            ("a_new_linked_file", a_new_linked_file),
            (
                "note_changed_by_another_program",
                changed_by_another_program,
            ),
            ("saving_that_fails", saving_that_fails),
            ("undo_after_an_outside_change", undo_after_an_outside_change),
            ("hidden_and_shown_by_key", hidden_and_shown_by_key),
        ],
    )
}

const FILE_BUTTON: &str = "\u{2699}";
const PROBLEM: &str = "\u{26a0}";
const PREVIEW: &str = "\u{1f441}";
const OPEN_IN_PANE: &str = "\u{2b1c}";
const CHOOSE: &str = "Choose a File\u{2026}";
const CREATE: &str = "Create a New File\u{2026}";
/// Longer than a note waits to be saved after the last key.
const SAVED_AFTER: std::time::Duration = std::time::Duration::from_secs(1);
/// Longer than a save that failed waits to be tried again.
const RETRIED_AFTER: std::time::Duration = std::time::Duration::from_secs(6);
/// How far right of the middle of a short line a click lands after its end.
const PAST_THE_LINE: f32 = 60.0;

/// Puts the cursor at the end of the line of the panel's note that begins
/// with `line`, a short one.
fn end_of_line(h: &mut Harness, line: &str) {
    let at = h.in_panel_starting(line) + egui::vec2(PAST_THE_LINE, 0.0);
    h.click(at, PointerButton::Primary);
}

/// Opens the menu of the panel's notes file.
fn file_menu(h: &mut Harness) {
    let at = h.in_panel(FILE_BUTTON);
    h.click(at, PointerButton::Primary);
}

/// Asks for a file to link, the picker answering `picked` (cancelled with
/// none).
fn link(h: &mut Harness, entry: &str, picked: &[std::path::PathBuf]) {
    file_menu(h);
    h.answer_picker(picked);
    h.click_text(entry);
}

/// What the app keeps of the note `name` in its notes folder.
fn kept(h: &mut Harness, name: &str) -> Option<String> {
    h.probe(); // at rest, so what was due is written
    h.data_file_text(&format!("notes/{name}"))
}

/// What is in a file of the user's, once the app has done what was due.
fn read(h: &mut Harness, path: &std::path::Path) -> String {
    h.probe();
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn typing_and_saving(h: &mut Harness) {
    h.start_in_alpha();
    h.record("no notes yet");

    let placeholder = h.in_panel_starting(&NOTES_PLACEHOLDER[..9]);
    h.click(placeholder, PointerButton::Primary);
    h.type_text("# Plan");
    h.key(Modifiers::NONE, Key::Enter);
    h.type_text("tea \u{1f375} \u{8336} e\u{301} ");
    h.compose(&["\u{306b}", "\u{306b}\u{307b}"], "\u{65e5}\u{672c}");
    h.advance(SAVED_AFTER);
    let text = "# Plan\ntea \u{1f375} \u{8336} e\u{301} \u{65e5}\u{672c}";
    assert_eq!(kept(h, "alpha.md").as_deref(), Some(text));
    h.record("typed and composed, saved by itself");
    assert!(h.typed(1).is_empty(), "nothing went to the terminal");

    let eye = h.in_panel(PREVIEW);
    h.click(eye, PointerButton::Primary);
    assert!(!h.probe().shows("# Plan"), "the marks are gone");
    h.record("previewed");
    h.click(eye, PointerButton::Primary);
    assert!(h.probe().shows("# Plan"));

    end_of_line(h, "tea");
    h.type_text(".");
    h.restart();
    assert!(h.probe().shows("\u{65e5}\u{672c}."), "read again");
    h.record("there after a restart");

    end_of_line(h, "# Plan");
    h.key(Modifiers::COMMAND, Key::A);
    h.key(Modifiers::NONE, Key::Backspace);
    h.advance(SAVED_AFTER);
    assert_eq!(kept(h, "alpha.md"), None, "an emptied note has no file");
    h.record("emptied");
}

fn each_workspace_its_own(h: &mut Harness) {
    h.data_file("notes/alpha.md", "alpha plans\n");
    h.data_file("notes/beta.md", "beta plans\n");
    h.start_in_alpha_beside(&["beta"]);
    end_of_line(h, "alpha plans");
    h.type_text(" now");
    h.advance(SAVED_AFTER);
    assert_eq!(kept(h, "alpha.md").as_deref(), Some("alpha plans now\n"));

    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("beta's terminal", |p| p.sessions.len() == 2);
    assert!(h.probe().shows("beta plans"));
    h.record("the other workspace's notes");

    let open = h.in_panel(OPEN_IN_PANE);
    h.click(open, PointerButton::Primary);
    assert_eq!(h.probe().panes[2].label, "Notes \u{b7} beta");
    h.record("opened in a pane");
    back_to(h, 1);
    h.click(open, PointerButton::Primary);
    assert_eq!(h.probe().focused_pane, Some(2), "it is open already");
    assert_eq!(h.probe().panes.len(), 3);
    h.record("its pane to the front again");

    end_of_line(h, "beta plans");
    h.key(Modifiers::COMMAND, Key::Z);
    h.advance(SAVED_AFTER);
    assert_eq!(kept(h, "beta.md").as_deref(), Some("beta plans\n"));
    h.record("undo leaves this workspace's notes alone");

    // Another program's text is not taken back either.
    h.data_file("notes/beta.md", "beta plans, elsewhere\n");
    h.settle("the other text", |p| p.shows("beta plans, elsewhere"));
    h.key(Modifiers::COMMAND, Key::Z);
    h.advance(SAVED_AFTER);
    assert_eq!(
        kept(h, "beta.md").as_deref(),
        Some("beta plans, elsewhere\n")
    );
    // What is typed here is.
    h.type_text("!!");
    h.advance(SAVED_AFTER);
    assert!(kept(h, "beta.md").is_some_and(|text| text.contains("!!")));
    h.key(Modifiers::COMMAND, Key::Z);
    h.advance(SAVED_AFTER);
    assert_eq!(
        kept(h, "beta.md").as_deref(),
        Some("beta plans, elsewhere\n")
    );
}

fn linking_and_unlinking(h: &mut Harness) {
    let page = h.write_file("vault/page.md", "from the vault\n\nshared\n");
    h.data_file("notes/alpha.md", "mine\n\nshared\n");
    h.start_in_alpha();

    file_menu(h);
    h.record("the menu of the notes file");
    h.key(Modifiers::NONE, Key::Escape);
    link(h, CHOOSE, &[]);
    assert_eq!(h.asked().len(), 1, "the picker was asked");
    assert_eq!(h.data_file_text("notes/links.json"), None, "cancelled");

    link(h, CHOOSE, std::slice::from_ref(&page));
    h.settle("both texts", |p| p.shows("from the vault"));
    let merged = "from the vault\n\nshared\n\nmine\n";
    assert_eq!(read(h, &page), merged);
    assert_eq!(kept(h, "alpha.md"), None);
    assert_eq!(kept(h, "alpha.md.bak").as_deref(), Some("mine\n\nshared\n"));
    h.record("linked, both texts in the file");

    file_menu(h);
    h.click_text("Copy Path");
    // The app keeps the file's canonical path, which on Windows begins
    // with `\\?\`: see docs/restructure/bugs.md.
    let linked = std::fs::canonicalize(&page).expect("there");
    assert_eq!(h.clipboard(), linked.display().to_string());
    file_menu(h);
    h.click_text(REVEAL_IN_FILE_MANAGER_LABEL);
    let asked = format!("show in the file manager {}", linked.display());
    assert_eq!(h.asked(), [asked]);

    end_of_line(h, "mine");
    h.type_text(" typed");
    h.advance(SAVED_AFTER);
    let typed = "from the vault\n\nshared\n\nmine typed\n";
    assert_eq!(read(h, &page), typed);
    h.restart();
    assert!(h.probe().shows("mine typed"));
    h.record("still linked after a restart");

    file_menu(h);
    h.record("the menu of a linked file");
    h.click_text("Default");
    h.advance(SAVED_AFTER);
    assert_eq!(kept(h, "alpha.md").as_deref(), Some(typed));
    assert_eq!(read(h, &page), typed, "the file is left as it was");
    end_of_line(h, "mine typed");
    h.type_text("!");
    h.advance(SAVED_AFTER);
    assert_eq!(read(h, &page), typed, "and no longer written");
    h.record("unlinked");
}

fn a_new_linked_file(h: &mut Harness) {
    h.data_file("notes/alpha.md", "mine\n");
    let binary = h.write_file("vault/blob.md", "");
    std::fs::write(&binary, [0u8, 159, 146, 150]).expect("written");
    h.start_in_alpha();

    link(h, CHOOSE, std::slice::from_ref(&binary));
    h.settle("the failure", |p| p.shows(PROBLEM));
    assert!(h.probe().shows("mine"));
    let warning = h.in_panel(PROBLEM);
    h.move_to(warning);
    h.record("a file that is not text is not linked");
    assert_eq!(kept(h, "alpha.md").as_deref(), Some("mine\n"));

    let new = h.work().join("vault").join("new.md");
    link(h, CREATE, std::slice::from_ref(&new));
    h.settle("linked", |p| !p.shows(PROBLEM));
    assert_eq!(read(h, &new), "mine\n");
    assert_eq!(kept(h, "alpha.md"), None);
    h.record("moved into a new file");
}

fn changed_by_another_program(h: &mut Harness) {
    let page = h.write_file("vault/page.md", "as it was\n");
    h.data_file("notes/alpha.md", "own\n");
    h.start_in_alpha();

    h.data_file("notes/alpha.md", "own, changed outside\n");
    h.wait_for("the new text", |p| p.shows("own, changed outside"));
    h.record("its own file changed outside");

    link(h, CHOOSE, std::slice::from_ref(&page));
    h.settle("linked", |p| p.shows("as it was"));
    end_of_line(h, "as it was");
    h.type_text(" typed");
    // Before the pause after which it would be saved.
    std::fs::write(&page, "rewritten\n").expect("written");
    h.wait_for("both", |p| p.shows("rewritten"));
    assert!(h.probe().shows("typed"), "the edit is kept");
    h.advance(SAVED_AFTER);
    let merged = read(h, &page);
    assert_eq!(
        merged,
        "rewritten\n\nas it was typed\n\nown, changed outside\n"
    );
    h.record("an edit not yet saved, merged");

    std::fs::remove_file(&page).expect("removed");
    h.wait_for("the warning", |p| p.shows(PROBLEM));
    let warning = h.in_panel(PROBLEM);
    h.move_to(warning);
    h.record("the linked file is gone");
    end_of_line(h, "rewritten");
    h.type_text(" again");
    h.advance(SAVED_AFTER);
    h.wait_for("written", |p| !p.shows(PROBLEM));
    let again = merged.replacen("rewritten", "rewritten again", 1);
    assert_eq!(read(h, &page), again);
    h.record("written again by the next edit");
}

fn saving_that_fails(h: &mut Harness) {
    let page = h.write_file("vault/page.md", "kept\n");
    h.start_in_alpha();
    link(h, CHOOSE, std::slice::from_ref(&page));
    h.settle("linked", |p| p.shows("kept"));

    std::fs::remove_file(&page).expect("removed");
    std::fs::create_dir(&page).expect("a folder in its place");
    h.wait_for("the warning", |p| p.shows(PROBLEM));
    end_of_line(h, "kept");
    h.type_text(" safe");
    h.advance(SAVED_AFTER);
    assert!(h.probe().shows("kept safe"));
    let warning = h.in_panel(PROBLEM);
    h.move_to(warning);
    h.record("it can't be saved");

    std::fs::remove_dir(&page).expect("out of the way");
    h.advance(RETRIED_AFTER);
    h.wait_for("saved", |p| !p.shows(PROBLEM));
    assert_eq!(read(h, &page), "kept safe\n");
    h.record("saved once it could be");
}

/// Undo reaches behind what another program wrote, with nothing typed, and
/// the old text is saved over it: see docs/restructure/bugs.md.
fn undo_after_an_outside_change(h: &mut Harness) {
    h.data_file("notes/alpha.md", "as it was\n");
    h.start_in_alpha();
    end_of_line(h, "as it was");
    h.data_file("notes/alpha.md", "rewritten\n");
    h.wait_for("the new text", |p| p.shows("rewritten"));
    h.record("changed outside while its box has the keyboard");

    h.key(Modifiers::COMMAND, Key::Z);
    h.advance(SAVED_AFTER);
    assert_eq!(kept(h, "alpha.md").as_deref(), Some("as it was\n"));
    h.record("undo wrote the old text back");
}

/// The notes folded away and back by key, from the terminal and from the
/// notes' own box.
fn hidden_and_shown_by_key(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::ToggleNotes);
    assert!(!h.probe().shows("Notes for this"));
    h.record("the notes folded away");
    h.press_shortcut(AppAction::ToggleNotes);
    assert!(h.probe().shows("Notes for this"));

    h.click_text("Notes for this");
    h.type_text("kept");
    h.press_shortcut(AppAction::ToggleNotes);
    assert!(!h.probe().shows("kept"), "folded away");
    h.record("asked for from the notes' box");
}
