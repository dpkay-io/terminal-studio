//! Shortcuts from everywhere the keyboard can be: an editor, the notes, a
//! terminal that would take their key, and with no tab open.

use egui::{Key, Modifiers};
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
}
