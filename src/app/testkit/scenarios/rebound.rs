//! Actions that come with no chord on some system, or none that is free for a
//! test: each given one in `keybindings.json` and pressed from a terminal.

use egui::{Key, Modifiers, PointerButton};
use serde_json::json;

use super::git_steps::open_diff;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Settings,
        &[
            ("actions_on_chords_of_your_own", actions),
            ("workspaces_on_chords_of_your_own", workspaces),
            ("reveal_a_file_by_chord", reveal),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND
    .plus(Modifiers::SHIFT)
    .plus(Modifiers::ALT);

/// Each action and the F key it gets, all held with [`CHORD`].
const KEYS: [(&str, &str, Key); 12] = [
    ("focus_terminal", "F1", Key::F1),
    ("copy_selection", "F2", Key::F2),
    ("next_workspace", "F3", Key::F3),
    ("prev_workspace", "F4", Key::F4),
    ("reveal_in_explorer", "F5", Key::F5),
    ("right_tab_directory", "F6", Key::F6),
    ("focus_group_up", "F7", Key::F7),
    ("focus_group_down", "F8", Key::F8),
    ("move_tab_to_up_group", "F9", Key::F9),
    ("move_tab_to_down_group", "F10", Key::F10),
    ("move_tab_to_next_group", "F11", Key::F11),
    ("move_tab_to_prev_group", "F12", Key::F12),
];

fn bind(h: &mut Harness) {
    let bindings: Vec<_> = KEYS
        .iter()
        .map(|(action, name, _)| {
            json!({ "action": action, "ctrl": true, "shift": true, "alt": true, "key": name })
        })
        .collect();
    h.data_file("keybindings.json", &json!(bindings).to_string());
}

fn press(h: &mut Harness, action: &str) {
    let found = KEYS.iter().find(|(name, ..)| *name == action);
    let (.., key) = found.unwrap_or_else(|| panic!("no key for {action}"));
    h.key(CHORD, *key);
}

fn focused(h: &mut Harness) -> (u32, Option<u32>) {
    let p = h.probe();
    (p.focused_split, p.focused_pane)
}

/// How many tabs each split holds, in the order of the splits.
fn tabs_per_split(h: &mut Harness) -> Vec<usize> {
    h.probe().splits.iter().map(|s| s.panes.len()).collect()
}

/// Moving between splits and tabs between splits, copying, the file tree.
fn actions(h: &mut Harness) {
    bind(h);
    h.write_file("alpha/plan.txt", "a plan\n");
    h.write_file("alpha/other.txt", "another\n");
    h.start_in_alpha();
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Minus);
    h.settle("two splits, one above the other", |p| p.sessions.len() == 2);
    assert_eq!(h.probe().layout, "(1 / 2 at 0.50)");

    let below = focused(h);
    press(h, "focus_group_up");
    let above = focused(h);
    assert_ne!(above, below);
    h.type_text("up");
    assert_eq!(h.typed(1), b"up");
    press(h, "focus_group_down");
    assert_eq!(focused(h), below);
    h.type_text("down");
    assert_eq!(h.typed(2), b"down");

    // A second tab, so that moving one leaves both splits standing.
    h.open_terminal();
    press(h, "move_tab_to_up_group");
    let p = h.probe();
    assert_eq!(p.splits[0].panes.len(), 2, "moved up");
    h.record("a tab moved into the split above");
    press(h, "move_tab_to_down_group");
    assert_eq!(h.probe().splits[1].panes.len(), 2, "and down again");

    h.key(
        Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT,
        Key::Backslash,
    );
    h.settle("one split", |p| p.splits.len() == 1);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.settle("side by side", |p| p.splits.len() == 2);
    let right = h.probe().focused_split;
    h.open_terminal();
    let moved = h.probe().focused_pane.expect("the new tab");
    assert_eq!(tabs_per_split(h), [3, 2]);
    press(h, "move_tab_to_prev_group");
    assert_eq!(tabs_per_split(h), [4, 1]);
    assert!(h.probe().splits[0].panes.contains(&moved), "the tab moved");
    assert_ne!(h.probe().focused_split, right, "and the focus with it");
    h.record("a tab moved to the split before");
    press(h, "move_tab_to_next_group");
    assert_eq!(tabs_per_split(h), [3, 2]);
    assert!(h.probe().splits[1].panes.contains(&moved), "and back");
    assert_eq!(h.probe().focused_split, right);
    h.record("and back again");
    // With no split that way, the chord is the program's.
    h.key(Modifiers::ALT, Key::ArrowUp);
    h.key(Modifiers::ALT, Key::ArrowRight);
    let session = h.probe().sessions.len() as u32;
    assert_eq!(h.typed(session), b"\x1b[1;3A\x1b[1;3C");

    h.show(1, "copy me\r\n");
    press(h, "focus_group_up");
    h.click_text("copy me");
    let at = h.at_char("copy me", 0);
    h.double_click(at);
    press(h, "copy_selection");
    assert_eq!(h.clipboard(), "copy");
    h.record("the selected word copied");

    // The file tree, from a file in front and by its search.
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("a plan"));
    h.press_shortcut(AppAction::ToggleRightSidebar);
    assert!(!h.probe().right_panel);
    h.click_text("a plan");
    h.key(Harness::numbered_tab_modifiers(), Key::Num1);
    press(h, "right_tab_directory");
    let p = h.probe();
    assert!(
        p.right_panel && p.right_tab == "Directory",
        "{}",
        p.right_tab
    );
    h.type_text("plan");
    h.settle("the other file left out", |p| !p.shows("other.txt"));
    assert_eq!(h.typed(1), b"", "the search has the keyboard");
    h.record("the file search, by its chord");
    h.escape();
}

/// The file of the tab in front, shown in the tree. From a diff only: while a
/// file is being edited the chord does nothing (docs/restructure/bugs.md).
fn reveal(h: &mut Harness) {
    bind(h);
    h.repository("alpha", &[("plan.txt", "a plan\n")]);
    h.write_file("alpha/plan.txt", "a better plan\n");
    h.start_in_alpha();
    h.press_shortcut(AppAction::RightTabGitDiff);
    open_diff(h, "plan.txt");
    h.settle("the diff", |p| p.shows("a better plan"));
    h.press_shortcut(AppAction::ToggleRightSidebar);
    assert!(!h.probe().right_panel);
    press(h, "reveal_in_explorer");
    let p = h.probe();
    assert!(
        p.right_panel && p.right_tab == "Directory",
        "{}",
        p.right_tab
    );
    h.record("the panel on the file of the diff");
}

/// Around the workspaces, in the order of the list: the ones with a window of
/// their own are left out.
fn workspaces(h: &mut Harness) {
    bind(h);
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let shown = |h: &mut Harness| h.probe().active_workspace.unwrap_or_default();
    press(h, "next_workspace");
    h.settle("beta's terminal", |p| p.sessions.len() == 2);
    assert_eq!(shown(h), "beta");
    press(h, "next_workspace");
    h.settle("gamma's terminal", |p| p.sessions.len() == 3);
    press(h, "next_workspace");
    assert_eq!(shown(h), "alpha", "around to the first");
    press(h, "prev_workspace");
    assert_eq!(shown(h), "gamma", "and back around");
    press(h, "prev_workspace");
    assert_eq!(shown(h), "beta");
    h.record("by next and previous");

    let card = h.in_cards("gamma");
    h.click(card, PointerButton::Secondary);
    h.click_text("Open in new window");
    h.settle("a window for gamma", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    press(h, "next_workspace");
    assert_eq!(shown(h), "alpha", "gamma has its own window");

    // "Focus terminal" does nothing (docs/restructure/bugs.md): the terminal
    // has the keyboard anyway, and keeps it.
    press(h, "focus_terminal");
    h.type_text("still here");
    assert_eq!(h.typed(1), b"still here");
}
