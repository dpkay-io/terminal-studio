//! Every way out of every dialog: Escape, a click outside, its buttons by
//! mouse and by keyboard. What each does when it goes ahead is with the
//! feature it belongs to.

use egui::{Key, Modifiers, PointerButton, Pos2};

use super::git_steps::{dialog_button, open_git};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::app::ui::note_preview::NOTES_PLACEHOLDER;
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Dialogs,
        &[
            ("leaving_the_workspace_dialogs", workspace_dialogs),
            ("leaving_the_close_and_quit_dialogs", closing_dialogs),
            ("leaving_the_unsaved_changes_dialog", unsaved_changes),
            ("leaving_the_commit_dialog", commit),
            ("leaving_the_push_dialog", push),
            ("leaving_the_revert_dialog", revert),
            ("leaving_the_delete_dialog", delete),
            ("the_new_label_window", new_label_window),
            ("typing_on_after_a_dialog", typing_on),
        ],
    )
}

/// A point of the dimmed window outside every dialog.
const OUTSIDE: Pos2 = Pos2::new(40.0, 760.0);

/// A way of saying no.
#[derive(Clone, Copy, Debug)]
enum Way {
    Escape,
    ClickOutside,
    Button(&'static str),
    /// Shift+Tab this many times, then Space: the dialog's buttons are the
    /// last things drawn, so the first press reaches the last of them.
    Keyboard(usize),
}

fn take(h: &mut Harness, way: Way) {
    match way {
        Way::Escape => h.key(Modifiers::NONE, Key::Escape),
        Way::ClickOutside => h.click(OUTSIDE, PointerButton::Primary),
        Way::Button(label) => dialog_button(h, label),
        Way::Keyboard(back) => {
            for _ in 0..back {
                h.key(Modifiers::SHIFT, Key::Tab);
            }
            h.key(Modifiers::NONE, Key::Space);
        }
    }
}

/// Opens `dialog` with `ask` once for each of `ways`, leaves it that way and
/// sees that nothing came of it: `untouched` looks.
fn leave_every_way(
    h: &mut Harness,
    dialog: &str,
    ask: impl Fn(&mut Harness),
    ways: &[Way],
    untouched: impl Fn(&mut Harness),
) {
    for (at, &way) in ways.iter().enumerate() {
        ask(h);
        assert!(h.dialog_open(dialog), "{dialog} before {way:?}");
        if at == 0 {
            h.record(&format!("the {dialog} dialog"));
        }
        take(h, way);
        assert!(!h.dialog_open(dialog), "{dialog} after {way:?}");
        untouched(h);
    }
}

const PLAIN_WAYS: [Way; 4] = [
    Way::Escape,
    Way::ClickOutside,
    Way::Button("Cancel"),
    Way::Keyboard(1),
];

/// The bug: after a dialog was left, what was typed next went to the
/// terminal instead of the text box it was typed in before.
fn typing_on(h: &mut Harness) {
    h.start_in_alpha();
    let box_of_notes = h.in_panel_starting(&NOTES_PLACEHOLDER[..9]);
    h.click(box_of_notes, PointerButton::Primary);
    let mut typed = String::new();
    for way in PLAIN_WAYS {
        h.close_window();
        assert!(h.dialog_open("quit"));
        take(h, way);
        assert!(!h.dialog_open("quit"), "after {way:?}");
        h.type_text("on ");
        typed += "on ";
        assert!(h.probe().shows(typed.trim_end()), "after {way:?}");
    }
    h.record("the notes, typed in after each dialog");
    assert!(h.typed(1).is_empty(), "nothing went to the terminal");

    // Unless the terminal is what was asked for.
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("focus terminal");
    h.key(Modifiers::NONE, Key::Enter);
    assert!(!h.dialog_open("palette"));
    h.type_text("ls");
    assert_eq!(h.typed(1), b"ls");
}

fn workspace_names(h: &mut Harness) -> Vec<String> {
    h.probe().workspaces
}

fn workspace_dialogs(h: &mut Harness) {
    let project = h.work().join("project");
    std::fs::create_dir_all(&project).expect("a folder");
    h.start_in_alpha_beside(&["beta"]);
    h.change_folder(1, &project);
    let named = |h: &mut Harness| assert_eq!(workspace_names(h), ["alpha", "beta"]);

    let save = |h: &mut Harness| {
        let plus = h.in_panel("+");
        h.click(plus, PointerButton::Primary);
    };
    leave_every_way(
        h,
        "new workspace",
        save,
        &[Way::Escape, Way::ClickOutside],
        named,
    );
    save(h);
    dialog_button(h, "Cancel");
    assert!(!h.dialog_open("new workspace"));
    named(h);

    let edit = |h: &mut Harness| {
        let at = h.gear("beta");
        h.click(at, PointerButton::Primary);
        h.key(Modifiers::COMMAND, Key::A);
        h.type_text("not this");
    };
    leave_every_way(
        h,
        "edit workspace",
        edit,
        &[Way::Escape, Way::ClickOutside, Way::Button("Cancel")],
        named,
    );

    // The question about deleting is part of the workspace's settings.
    for way in [Way::Escape, Way::ClickOutside] {
        let at = h.gear("beta");
        h.click(at, PointerButton::Primary);
        h.click_text("Delete");
        take(h, way);
        assert!(!h.dialog_open("edit workspace"), "{way:?}");
        named(h);
    }
    let at = h.gear("beta");
    h.click(at, PointerButton::Primary);
    assert!(
        h.probe().shows("Save"),
        "the settings again, not the question"
    );
    take(h, Way::Escape);

    let new = h.find_text("+ New \u{25be}").center();
    let folders = |h: &mut Harness| {
        h.answer_picker(std::slice::from_ref(&project));
        h.choose(new, "Open Folder\u{2026}");
        h.settle("the dialog", |p| p.dialog("open folders"));
    };
    leave_every_way(
        h,
        "open folders",
        folders,
        &[Way::Escape, Way::ClickOutside, Way::Button("Cancel")],
        |h| {
            named(h);
            assert_eq!(h.probe().sessions.len(), 1, "no terminal opened");
        },
    );
    assert!(h.typed(1).is_empty());
}

fn closing_dialogs(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    let both = |h: &mut Harness| {
        let p = h.probe();
        assert_eq!((p.running, p.panes.len()), (true, 2));
    };
    let all = |h: &mut Harness| {
        let more = h.in_list("\u{22ef}");
        h.choose(more, "Close All");
    };
    leave_every_way(h, "close all", all, &PLAIN_WAYS, both);
    leave_every_way(h, "quit", |h| h.close_window(), &PLAIN_WAYS, both);
    assert!(h.typed(2).is_empty(), "no key of it reached the shell");

    all(h);
    h.key(Modifiers::NONE, Key::Enter);
    // Not recorded: the order the closed sessions are kept in differs from
    // run to run, see docs/restructure/bugs.md.
    h.settle("all closed", |p| p.panes.is_empty());

    // With no terminal left the window closes without asking.
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    h.settle("a terminal to ask about", |p| p.panes.len() == 1);
    h.close_window();
    assert!(h.dialog_open("quit"));
    h.key(Modifiers::NONE, Key::Enter);
    h.settle("gone", |p| !p.running);
}

fn on_disk(h: &mut Harness) -> String {
    h.probe();
    std::fs::read_to_string(h.work().join("alpha/notes.txt")).expect("the file")
}

fn unsaved_changes(h: &mut Harness) {
    h.write_file("alpha/notes.txt", "first\n");
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} notes.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("first"));
    let end = h.find_text("first").right_center() + egui::vec2(60.0, 0.0);
    h.click(end, PointerButton::Primary);
    h.type_text("!");

    // By the split's cross: the chord that closes a tab is Ctrl+Shift+W off
    // a Mac, which also deletes a word in the editor (bugs.md).
    let close = |h: &mut Harness| {
        let row = h.in_list("* notes.txt");
        h.click(row, PointerButton::Secondary);
        h.click_text("Close");
    };
    let kept = |h: &mut Harness| {
        assert_eq!(on_disk(h), "first\n");
        let p = h.probe();
        assert!(p.panes.len() == 2 && p.panes[1].unsaved, "still edited");
    };
    leave_every_way(h, "save changes", close, &PLAIN_WAYS, kept);

    // By keyboard, the button before Cancel, then the one before that.
    close(h);
    take(h, Way::Keyboard(2));
    assert!(!h.dialog_open("save changes"));
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h), "first\n", "without saving");

    let entry = h.in_panel("\u{2261} notes.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("first"));
    let end = h.find_text("first").right_center() + egui::vec2(60.0, 0.0);
    h.click(end, PointerButton::Primary);
    h.type_text("?");
    close(h);
    take(h, Way::Button("Save"));
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h), "first?\n", "and saved");

    let entry = h.in_panel("\u{2261} notes.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("first?"));
    let end = h.find_text("first?").right_center() + egui::vec2(60.0, 0.0);
    h.click(end, PointerButton::Primary);
    h.type_text(".");
    close(h);
    assert!(h.dialog_open("save changes"));
    h.key(Modifiers::NONE, Key::Enter);
    assert!(!h.dialog_open("save changes"));
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h), "first?.\n", "Enter saves");
}

/// What git has of the branch and of what is staged.
fn repository(h: &mut Harness) -> (String, String) {
    let log = h.git("alpha", &["log", "--format=%s"]);
    let staged = h.git("alpha", &["diff", "--cached", "--name-status"]);
    (log, staged)
}

/// A branch one commit ahead of what was pushed, a change of it staged.
fn ahead_and_staged(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.git(".", &["init", "-q", "--bare", "origin/.git"]);
    h.git("alpha", &["remote", "add", "origin", "../origin/.git"]);
    h.git("alpha", &["push", "-q", "-u", "origin", "main"]);
    h.write_file("alpha/kept.txt", "second\n");
    h.git("alpha", &["commit", "-qam", "second"]);
    h.write_file("alpha/kept.txt", "changed\n");
    h.git("alpha", &["add", "."]);
    open_git(h);
}

/// Nothing committed, staged or pushed since `before`.
fn as_it_was(h: &mut Harness, before: &(String, String)) {
    assert_eq!(&repository(h), before);
    let pushed = h.git("origin/.git", &["log", "--format=%s"]);
    assert_eq!(pushed, "first", "nothing pushed");
}

fn commit(h: &mut Harness) {
    ahead_and_staged(h);
    let before = repository(h);
    let ask = |h: &mut Harness| {
        h.click_text("Commit");
        h.type_text("never");
    };
    let ways = [Way::Escape, Way::ClickOutside, Way::Button("Cancel")];
    leave_every_way(h, "commit", ask, &ways, |h| as_it_was(h, &before));
    // Without a message there is nothing to commit with.
    h.click_text("Commit");
    dialog_button(h, "Commit");
    h.key(Modifiers::COMMAND, Key::Enter);
    assert!(h.dialog_open("commit"));
    as_it_was(h, &before);
    take(h, Way::Escape);
}

fn push(h: &mut Harness) {
    ahead_and_staged(h);
    let before = repository(h);
    let ask = |h: &mut Harness| h.click_text("Push");
    leave_every_way(h, "push", ask, &PLAIN_WAYS, |h| as_it_was(h, &before));
    ask(h);
    h.click_text("Force push");
    take(h, Way::Button("Cancel"));
    ask(h);
    assert!(!h.probe().shows("overwrite remote history"), "off again");
    as_it_was(h, &before);
}

/// A repository in alpha with a file changed and a new one.
fn two_changes(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.write_file("alpha/kept.txt", "changed\n");
    h.write_file("alpha/new.txt", "new\n");
    open_git(h);
}

fn read(h: &mut Harness, name: &str) -> Option<String> {
    super::git_steps::read(h, name)
}

fn revert(h: &mut Harness) {
    two_changes(h);
    let ask = |h: &mut Harness| {
        let at = h.on_line("kept.txt", "\u{21ba}");
        h.click(at, PointerButton::Primary);
    };
    let untouched = |h: &mut Harness| {
        assert_eq!(read(h, "kept.txt").as_deref(), Some("changed\n"));
    };
    let ways = [
        Way::Escape,
        Way::ClickOutside,
        Way::Button("No"),
        Way::Keyboard(1),
    ];
    leave_every_way(h, "revert file", ask, &ways, untouched);
    ask(h);
    h.key(Modifiers::NONE, Key::Enter);
    assert!(h.dialog_open("revert file"), "Enter does not answer it");
    untouched(h);
    take(h, Way::Keyboard(2));
    assert!(!h.dialog_open("revert file"));
    h.settle("reverted", |p| p.shows("Changes (1)"));
    assert_eq!(read(h, "kept.txt").as_deref(), Some("as committed\n"));
}

fn delete(h: &mut Harness) {
    two_changes(h);
    let ask = |h: &mut Harness| {
        let at = h.on_line("new.txt", "\u{2715}");
        h.click(at, PointerButton::Primary);
    };
    let kept = |h: &mut Harness| {
        assert_eq!(read(h, "new.txt").as_deref(), Some("new\n"));
    };
    leave_every_way(h, "delete file", ask, &PLAIN_WAYS, kept);
    ask(h);
    h.key(Modifiers::NONE, Key::Enter);
    assert!(h.dialog_open("delete file"), "Enter does not answer it");
    kept(h);
    take(h, Way::Keyboard(2));
    assert!(!h.dialog_open("delete file"));
    h.settle("deleted", |p| p.shows("Changes (1)"));
    assert_eq!(read(h, "new.txt"), None);
}

fn new_label_window(h: &mut Harness) {
    h.start_in_alpha();
    let name = h.name_of(1);
    let ask = |h: &mut Harness| {
        let row = h.in_list(&name);
        h.click(row, PointerButton::Secondary);
        h.click_text("Labels");
        h.click_text("+ New label\u{2026}");
    };
    let none = |h: &mut Harness| {
        assert_eq!(h.data_file_text("labels.json"), None);
        assert!(h.typed(1).is_empty(), "nothing reached the shell");
    };
    leave_every_way(h, "new label", ask, &PLAIN_WAYS, none);

    ask(h);
    h.key(Modifiers::NONE, Key::Enter);
    assert!(h.dialog_open("new label"), "no name, nothing to create");
    h.type_text("soon");
    h.record("named");
    h.key(Modifiers::NONE, Key::Enter);
    assert!(!h.dialog_open("new label"));
    let saved = h.data_file_text("labels.json").expect("saved");
    assert!(saved.contains("soon"), "{saved}");
    assert!(h.typed(1).is_empty(), "nothing reached the shell");
}
