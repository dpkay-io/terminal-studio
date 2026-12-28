//! Shortcuts from everywhere the keyboard can be: an editor, the notes, a
//! terminal that would take their key, and with no tab open.

use egui::{Event, Key, Modifiers, PointerButton};
use serde_json::json;

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("shortcuts_from_an_editor", from_an_editor),
            ("shortcuts_from_the_notes", from_the_notes),
            ("shortcuts_on_arrow_chords", on_arrow_chords),
            ("shortcuts_with_nothing_open", with_nothing_open),
            (
                "a_search_box_in_the_second_window",
                box_in_the_second_window,
            ),
            ("other_boxes_over_the_find_bar", boxes_over_the_find_bar),
            ("typing_on_as_the_keyboard_moves", typing_on),
            ("a_chord_that_types_its_letter", chord_with_a_letter),
            ("the_split_beside_from_the_notes", split_from_the_notes),
        ],
    )
}

fn from_an_editor(h: &mut Harness) {
    h.repository("alpha", &[("plan.txt", "a plan\n")]);
    h.start_in_alpha_beside(&["beta"]);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.settle("side by side", |p| p.splits.len() == 2);
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("a plan"));
    h.click_text("a plan");
    let editor = h.probe().focused_split;

    h.press_shortcut(AppAction::RightTabGitDiff);
    assert_eq!(h.probe().right_tab, "GitDiff");
    h.press_shortcut(AppAction::ToggleNotes);
    assert!(!h.probe().shows("Notes for this"));
    h.press_shortcut(AppAction::FocusPrevGroup);
    assert_ne!(h.probe().focused_split, editor);
    h.type_text("left");
    assert_eq!(h.typed(1), b"left");
    h.press_shortcut(AppAction::FocusNextGroup);
    assert_eq!(h.probe().focused_split, editor);
    h.record("back in the file");

    let tabs = h.probe().panes.len();
    h.press_shortcut(AppAction::DuplicateSession);
    h.settle("one tab more", |p| p.panes.len() == tabs + 1);
    let file = h.probe().panes.iter().any(|p| p.label == "plan.txt");
    assert!(file, "and the file has no unsaved change");
    h.press_shortcut(AppAction::NextWorkspace);
    h.settle("beta", |p| p.active_workspace.as_deref() == Some("beta"));
}

fn from_the_notes(h: &mut Harness) {
    h.repository("alpha", &[("plan.txt", "a plan\n")]);
    h.start_in_alpha();
    h.click_text("Notes for this");
    h.type_text("kept");
    h.press_shortcut(AppAction::RightTabGitDiff);
    assert_eq!(h.probe().right_tab, "GitDiff");
    h.press_shortcut(AppAction::FocusTerminal);
    h.type_text("ls");
    assert_eq!(h.typed(1), b"ls");
    assert!(h.probe().shows("kept"), "the note is as it was");
    h.record("back in the terminal");
}

/// Chords on keys that are kept from egui while a terminal has the keyboard.
fn on_arrow_chords(h: &mut Harness) {
    let bind = |action: &str, key: &str| json!({ "action": action, "ctrl": false, "shift": true, "alt": true, "key": key });
    let bindings = json!([
        bind("open_settings", "Up"),
        bind("command_palette", "Down"),
        bind("new_terminal_tab", "Right"),
        bind("focus_file_search", "Left"),
    ]);
    h.data_file("keybindings.json", &bindings.to_string());
    h.start_in_alpha();
    let chord = Modifiers::SHIFT | Modifiers::ALT;
    h.key(chord, Key::ArrowUp);
    assert_eq!(h.probe().dialogs, ["settings"]);
    h.escape();
    h.key(chord, Key::ArrowDown);
    assert_eq!(h.probe().dialogs, ["palette"]);
    h.escape();
    h.key(chord, Key::ArrowRight);
    h.settle("a terminal", |p| p.sessions.len() == 2);
    h.key(chord, Key::ArrowLeft);
    h.type_text("words");
    assert!(h.probe().shows("words"), "in the file search");
    h.record("the file search, typed into");
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// A second window, a terminal of beta's in it with the keyboard.
fn beta_in_a_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("its terminal", |p| p.sessions.len() == 2);
}

/// Each search box takes the keyboard in the window it was asked in, not in
/// the first one, which draws before it.
fn box_in_the_second_window(h: &mut Harness) {
    beta_in_a_window(h);
    for (action, typed) in [
        (AppAction::SearchAllSessions, "needle"),
        (AppAction::FocusSessionSearch, "beta"),
    ] {
        h.press_shortcut(action);
        h.type_text(typed);
        assert!(h.typed(2).is_empty(), "{action:?} left it to the shell");
    }
    h.record("each typed into its box");
    // Nothing found: Enter leaves the keyboard in the box.
    h.press_shortcut(AppAction::SearchAllSessions);
    h.type_text("zz");
    h.enter();
    h.type_text("yy");
    assert!(h.probe().shows("zzyy"));
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// The find bar keeps the keyboard from its terminal, not from a box the
/// user goes to.
fn boxes_over_the_find_bar(h: &mut Harness) {
    h.start_in_alpha();
    h.show(1, "a needle here\r\n");
    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("needle");
    let name = h.name_of(1);
    let row = h.last_in_list(&name);
    h.click(row, PointerButton::Secondary);
    h.click_text("Labels");
    h.click_text("+ New label\u{2026}");
    h.type_text("urgent");
    h.record("a new label named over an open find bar");
    h.enter();
    assert!(!h.dialog_open("new label"), "it had its name");

    h.press_shortcut(AppAction::SearchAllSessions);
    h.type_text("everywhere");
    h.record("the search in all sessions, typed into");
    h.escape();
    let probe = h.probe();
    assert!(!probe.dialog("search everywhere") && probe.dialog("find in terminal"));
    h.type_text("s");
    assert!(h.probe().shows("needles"), "the find bar has it again");

    h.press_shortcut(AppAction::FocusTerminal);
    assert!(
        !h.dialog_open("find in terminal"),
        "the terminal has the keyboard"
    );
    h.type_text("ls");
    assert_eq!(h.typed(1), b"ls");
}

/// Keys typed in the frames right after a box closes or a tab is switched.
fn typing_on(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.press_shortcut(AppAction::SearchTerminal);
    h.key_now(Modifiers::NONE, Key::Escape);
    for typed in "abcdef".chars() {
        h.type_now(typed);
    }
    assert_eq!(h.typed(2), b"abcdef", "after the find bar");
    h.key_now(Modifiers::CTRL, Key::Tab);
    for typed in "ghijkl".chars() {
        h.type_now(typed);
    }
    assert_eq!(h.typed(1), b"ghijkl", "after a switch");
    h.record("nothing typed went missing");
}

/// Off macOS, Alt+Shift+R types an "R" too: the shortcut takes it along.
fn chord_with_a_letter(h: &mut Harness) {
    let bindings = json!([{
        "action": "reveal_in_explorer",
        "ctrl": false, "shift": true, "alt": true, "key": "R",
    }]);
    h.data_file("keybindings.json", &bindings.to_string());
    h.repository("alpha", &[("plan.txt", "a plan\n")]);
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("a plan"));
    h.click_text("a plan");
    h.press_shortcut(AppAction::RightTabGitDiff);
    let modifiers = Modifiers::SHIFT | Modifiers::ALT;
    let held = h.press_key(modifiers, Key::R);
    h.send(Event::Text("R".to_owned()));
    h.release_key(held, Key::R);
    let probe = h.probe();
    assert_eq!(probe.right_tab, "Directory");
    let file = probe.panes.iter().any(|p| p.label == "plan.txt");
    assert!(file, "the file has no unsaved change");
    h.record("the file shown in the directory tree");
}

/// Focus next group takes the keyboard along from the notes; Escape in them
/// closes nothing else.
fn split_from_the_notes(h: &mut Harness) {
    h.start_in_alpha();
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.settle("side by side", |p| p.splits.len() == 2);
    h.press_shortcut(AppAction::SearchAllSessions);
    h.click_text("Notes for this");
    h.type_text("kept");
    h.escape();
    assert!(h.dialog_open("search everywhere"), "only the notes left");
    h.escape();
    assert!(!h.dialog_open("search everywhere"));
    h.click_text("kept");
    h.press_shortcut(AppAction::FocusPrevGroup);
    h.type_text("ls");
    assert_eq!(h.typed(1), b"ls");
    assert!(h.probe().shows("kept"));
    h.record("the split beside has the keyboard");
}

fn with_nothing_open(h: &mut Harness) {
    h.start_in_alpha();
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::W);
    h.settle("no tab", |p| p.panes.is_empty());
    for (action, dialog) in [
        (AppAction::CommandPalette, "palette"),
        (AppAction::OpenSettings, "settings"),
        (AppAction::ToggleShortcutHelp, "shortcuts"),
        (AppAction::OpenQuickSwitcher, "switcher"),
    ] {
        h.press_shortcut(action);
        assert!(h.dialog_open(dialog), "{dialog}: {:?}", h.probe().dialogs);
        h.escape();
        assert!(h.probe().dialogs.is_empty(), "{dialog}");
    }
    h.record("no tab, and every dialog closed again");
    // Nothing to find in: no find bar holds the keyboard unseen after.
    h.press_shortcut(AppAction::SearchTerminal);
    h.open_terminal();
    h.key(Modifiers::NONE, Key::Tab);
    h.type_text("ls");
    let session = h.probe().sessions[0].id;
    assert_eq!(h.typed(session), b"\tls");
    // Nor does a file search with no folder to search, once there is one.
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::W);
    h.settle("no tab again", |p| p.panes.is_empty());
    h.press_shortcut(AppAction::RightTabDirectory);
    h.open_terminal();
    h.type_text("ls");
    let session = h.probe().sessions[0].id;
    assert_eq!(h.typed(session), b"ls");
}
