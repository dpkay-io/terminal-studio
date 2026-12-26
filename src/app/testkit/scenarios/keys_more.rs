//! Keys where no terminal is there to take them, where there is nothing to do
//! what they ask, several in one frame, and chords of the user's own that the
//! terminal keeps to itself.

use egui::{Key, Modifiers, PointerButton};
use serde_json::json;

use super::git_steps::{open_diff, open_git};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("keys_with_a_diff_in_front", keys_with_a_diff),
            ("keys_with_nothing_to_act_on", nothing_to_act_on),
            (
                "workspace_chords_in_a_further_window",
                workspace_chords_elsewhere,
            ),
            ("keys_to_a_split_with_an_editor", to_a_split_with_an_editor),
            ("several_chords_in_one_frame", several_in_one_frame),
            ("actions_on_arrow_chords_do_nothing", arrow_chords),
            ("a_chord_as_a_split_is_clicked", chord_and_click),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const GROUPS: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const MOVE: Modifiers = GROUPS.plus(Modifiers::SHIFT);

/// What every shell so far has been typed.
fn all_typed(h: &mut Harness) -> Vec<u8> {
    let ids: Vec<u32> = h.probe().sessions.iter().map(|s| s.id).collect();
    ids.into_iter().flat_map(|id| h.typed(id)).collect()
}

fn keys_with_a_diff(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "once\n")]);
    h.write_file("alpha/story.txt", "twice\n");
    open_git(h);
    open_diff(h, "story.txt");
    h.settle("the diff", |p| p.shows("twice"));
    h.type_text("x");
    h.key(Modifiers::NONE, Key::ArrowUp);
    h.key(Modifiers::ALT, Key::ArrowLeft);
    h.copy("pasted");
    h.key(Modifiers::COMMAND, Key::V);
    assert_eq!(all_typed(h), b"", "a diff takes no keys to a shell");
    assert_eq!(h.probe().focused_pane, Some(1));
    h.record("typed at a diff: nothing reaches the shell");
}

/// No workspace to go to, no split to move a tab into, a key with no bytes.
fn nothing_to_act_on(h: &mut Harness) {
    h.start();
    let before = h.probe().focused_pane;
    for (modifiers, key) in [
        (CHORD, Key::PageDown),
        (CHORD, Key::PageUp),
        (MOVE, Key::ArrowRight),
        (MOVE, Key::ArrowLeft),
        (Modifiers::ALT, Key::F20),
    ] {
        h.key(modifiers, key);
    }
    let p = h.probe();
    assert_eq!((p.focused_pane, p.splits.len()), (before, 1));
    assert_eq!(p.workspaces.len(), 0);
    assert_eq!(all_typed(h), b"");
    h.record("nothing to go to, nothing to send");
}

/// The chords for the next and previous workspace do nothing in a further
/// window, which has one workspace.
fn workspace_chords_elsewhere(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    for key in [Key::PageDown, Key::PageUp] {
        h.key(CHORD, key);
    }
    let p = h.probe();
    assert_eq!(p.sessions.len(), 2, "no workspace gone to");
    assert_eq!(p.extra_windows[0].0, "beta");
    assert_eq!(p.active_workspace.as_deref(), Some("alpha"));
    h.record("nothing happens");
}

/// Focus goes by chord and by Alt and an arrow to a split whose tab is a new
/// file, and back.
fn to_a_split_with_an_editor(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.key(CHORD, Key::Backslash);
    h.settle("two splits", |p| p.sessions.len() == 2);
    h.key(GROUPS, Key::N);
    h.settle("a new file in the right one", |p| p.panes.len() == 3);
    let editor = h.probe().focused_pane;
    // From the editor's split to the terminal's and back.
    let left = h.probe().splits[0].id;
    let name = h.name_of(1);
    let row = h.in_list(&name);
    h.click(row, PointerButton::Primary);
    assert_eq!(h.probe().focused_split, left);
    h.key(GROUPS, Key::ArrowRight);
    assert_eq!(h.probe().focused_pane, editor, "by the split chord");
    h.click(row, PointerButton::Primary);
    h.key(Modifiers::ALT, Key::ArrowRight);
    assert_eq!(h.probe().focused_pane, editor, "by Alt and an arrow");
    h.type_text("typed");
    assert_eq!(all_typed(h), b"", "the editor has the keyboard");
    h.record("the editor's split focused from the terminal's");
}

/// Three presses of New terminal, or of four different chords, reach the app
/// together: each handler takes one.
fn several_in_one_frame(h: &mut Harness) {
    h.start_in_alpha();
    let new = (CHORD, Key::N);
    h.keys_at_once(&[new, new, new]);
    h.settle("two more terminals", |p| p.sessions.len() == 3);
    assert_eq!(h.probe().panes.len(), 3, "one for each of two presses");
    assert_eq!(all_typed(h), b"", "none of them was typed into a shell");
    h.record("three presses, two terminals");

    h.shortcuts_at_once(&[
        AppAction::OpenSettings,
        AppAction::OpenQuickSwitcher,
        AppAction::FocusSessionSearch,
        AppAction::ToggleShortcutHelp,
    ]);
    let p = h.probe();
    assert_eq!(p.dialogs, ["settings"], "{:?}", p.texts);
    assert_eq!(all_typed(h), b"");
    h.record("the first of four opens, the rest are dropped");
}

/// Global actions bound to arrow chords by the user: the terminal keeps the
/// arrow keys for itself and then leaves the action to a handler that never
/// sees it. See docs/restructure/bugs.md.
fn arrow_chords(h: &mut Harness) {
    let bound = [
        ("new_terminal_tab", "Up"),
        ("open_settings", "Down"),
        ("toggle_shortcut_help", "Left"),
        ("open_quick_switcher", "Right"),
    ];
    let mut bindings: Vec<_> = bound
        .iter()
        .map(|(action, key)| json!({ "action": action, "ctrl": true, "shift": true, "alt": false, "key": key }))
        .collect();
    for (action, key) in [
        ("focus_session_search", "Up"),
        ("focus_file_search", "F7"),
        ("search_terminal", "Left"),
        ("right_tab_directory", "Right"),
    ] {
        bindings.push(
            json!({ "action": action, "ctrl": true, "shift": false, "alt": true, "key": key }),
        );
    }
    h.data_file("keybindings.json", &json!(bindings).to_string());
    h.start_in_alpha();
    let before = h.probe();
    for key in [
        Key::ArrowUp,
        Key::ArrowDown,
        Key::ArrowLeft,
        Key::ArrowRight,
    ] {
        h.key(CHORD, key);
    }
    for key in [Key::ArrowUp, Key::ArrowLeft] {
        h.key(GROUPS, key);
    }
    // "Search files" is not one of the actions that are run from anywhere, so
    // from a terminal its chord does nothing whatever its key is.
    h.key(GROUPS, Key::F7);
    let p = h.probe();
    assert_eq!(p.sessions.len(), before.sessions.len(), "no new terminal");
    assert!(p.dialogs.is_empty(), "{:?}", p.dialogs);
    assert_eq!(all_typed(h), b"");
    h.record("seven chords, nothing done");
    assert!(!h.probe().shows("No matching files"));

    // The file tree's search is the one of them that works.
    h.press_shortcut(AppAction::ToggleRightSidebar);
    h.key(GROUPS, Key::ArrowRight);
    assert!(h.probe().right_panel);
    h.type_text("zz");
    assert_eq!(all_typed(h), b"", "the search has the keyboard");
    h.record("the tree's search opened");
}

/// A chord and a press in the other split reach one frame: it goes by the
/// chord; the split pressed takes the keyboard in the frame after.
fn chord_and_click(h: &mut Harness) {
    h.start_in_alpha();
    let first = h.name_of(1);
    h.rename_tab(&first, "one");
    h.open_terminal();
    let second = h.name_of(2);
    h.rename_tab(&second, "two");
    h.key(CHORD, Key::Backslash);
    h.settle("two splits", |p| p.sessions.len() == 3);
    let row = h.in_list("one");
    h.click(row, PointerButton::Primary);
    let left = h.probe().focused_split;
    assert_eq!(h.probe().focused_pane, Some(0));
    h.move_to(egui::pos2(900.0, 300.0));
    h.send_button(PointerButton::Primary, true);
    h.keys_at_once(&[(CHORD, Key::CloseBracket)]);
    let p = h.now();
    assert_eq!((p.focused_split, p.focused_pane), (left, Some(1)));
    h.record_frame("the next tab, though the other split was pressed");
    h.button(PointerButton::Primary, false);
    assert_ne!(h.probe().focused_split, left);
    h.record("then the split pressed");
}
