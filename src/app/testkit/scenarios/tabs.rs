//! Tabs: opening, closing, renaming and reordering them, and getting from
//! one to another.

use egui::{Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("opening_tabs", opening_tabs),
            ("closing_tabs", closing_tabs),
            ("closing_with_unsaved_changes", closing_with_unsaved_changes),
            ("renaming_tabs", renaming_tabs),
            ("back_forward_and_last", back_forward_and_last),
            (
                "numbered_and_neighbouring_tabs",
                numbered_and_neighbouring_tabs,
            ),
            ("dragging_to_reorder", dragging_to_reorder),
            ("the_numbered_tabs_up_to_nine", numbered_up_to_nine),
        ],
    )
}

/// A shell of the system that is not the one tabs open by default, as the
/// menu and the app name it.
pub(super) const OTHER_SHELL: (&str, &str) = if cfg!(target_os = "windows") {
    ("Command Prompt", "cmd")
} else {
    ("Sh", "sh")
};

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Renames the focused tab.
fn rename(h: &mut Harness, to: &str) {
    let current = focused(h);
    h.rename_tab(&current, to);
}

/// Three terminals, named one, two and three; three has the keyboard.
pub(super) fn three_tabs(h: &mut Harness) {
    h.start_in_alpha();
    rename(h, "one");
    for name in ["two", "three"] {
        h.open_terminal();
        rename(h, name);
    }
}

/// The names of the tabs in the focused split, and the focused one.
pub(super) fn tabs(h: &mut Harness) -> (Vec<String>, String) {
    let p = h.probe();
    let label = |id: u32| p.pane(id).expect("a pane").label.clone();
    let split = p.splits.iter().find(|s| s.id == p.focused_split);
    let ids = split.map(|s| s.panes.clone()).unwrap_or_default();
    let focused = p.focused_pane.map(label).unwrap_or_default();
    (ids.into_iter().map(label).collect(), focused)
}

fn focused(h: &mut Harness) -> String {
    tabs(h).1
}

/// Every way to open a tab.
fn opening_tabs(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.record("a new terminal by key");

    let new = h.find_text("+ New ▾").center();
    h.click(new, PointerButton::Primary);
    h.record("the + New menu");
    h.click_text(OTHER_SHELL.0);
    h.settle("a terminal of another shell", |p| p.sessions.len() == 3);
    assert_eq!(h.probe().sessions[2].shell, OTHER_SHELL.1);

    h.key(Modifiers::COMMAND | Modifiers::ALT, Key::N);
    h.settle("a new file", |p| p.panes.len() == 4);
    assert_eq!(h.probe().panes[3].kind, "editor");
    h.record("a new file by key");

    // Duplicating a terminal opens its shell again.
    let first = h.name_of(1);
    let row = h.in_list(&first);
    h.click(row, PointerButton::Primary);
    h.key(CHORD, Key::K);
    h.settle("a duplicate", |p| p.sessions.len() == 4);
    h.record("the first terminal, duplicated");
}

/// The place of the ✕ on the row, shown while the pointer is over it.
fn row_cross(h: &mut Harness, name: &str) -> Pos2 {
    let row = h.in_list(name);
    h.move_to(row);
    let crosses = h.texts("×");
    let on_row = crosses.iter().find(|r| (r.center().y - row.y).abs() < 8.0);
    on_row.expect("a cross on the row").center()
}

/// The place of the ✕ on the tab `name` of the bar, shown while the pointer
/// is over the tab.
pub(super) fn tab_cross(h: &mut Harness, name: &str) -> Pos2 {
    let tab = in_bar(h, name);
    h.move_to(tab);
    let crosses = h.texts("\u{d7}");
    let after = crosses
        .iter()
        .filter(|r| BAR.contains(&r.center().y) && r.center().x > tab.x);
    let next = after.min_by(|a, b| a.center().x.total_cmp(&b.center().x));
    next.expect("a cross on the tab").center()
}

fn close_all(h: &mut Harness) {
    h.click_text("\u{22ef}");
    h.click_text("Close All");
}

/// Every way to close a tab.
fn closing_tabs(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    three_tabs(h);
    for name in ["four", "five", "six"] {
        h.open_terminal();
        rename(h, name);
    }
    h.record("six terminals");

    h.key(CHORD, Key::W);
    assert_eq!(focused(h), "five");
    let cross = row_cross(h, "one");
    h.record("the cross on a row under the pointer");
    h.click(cross, PointerButton::Primary);
    let row = h.in_list("two");
    h.click(row, PointerButton::Middle);
    let info_bar = h.find_text("✖").center();
    h.click(info_bar, PointerButton::Primary);
    h.settle("three closed by the pointer", |p| p.panes.len() == 2);
    assert_eq!(tabs(h).0, ["three", "four"]);
    h.record("closed by key, cross, middle click and the info bar");

    // The same from a tab of the bar, with three more to close.
    for name in ["five", "six", "seven"] {
        h.open_terminal();
        rename(h, name);
    }
    let cross = tab_cross(h, "five");
    h.record("the cross on a tab under the pointer");
    h.click(cross, PointerButton::Primary);
    let tab = in_bar(h, "six");
    h.click(tab, PointerButton::Middle);
    let tab = in_bar(h, "seven");
    h.click(tab, PointerButton::Secondary);
    h.click_text("Close");
    assert_eq!(tabs(h).0, ["three", "four"]);
    h.record("closed by the tab's cross, middle click and menu");

    // The sidebar is too narrow for the button: it is under "⋯".
    close_all(h);
    h.record("closing all asks");
    h.click_text("Cancel");
    assert_eq!(h.probe().panes.len(), 2);
    close_all(h);
    h.click_text("Close All");
    // Checked and not recorded: the two go into Recently Closed in either
    // order (docs/restructure/bugs.md).
    h.settle("none left", |p| p.panes.is_empty());
}

/// A tab with edits that are not saved asks first.
fn closing_with_unsaved_changes(h: &mut Harness) {
    h.start_in_alpha();
    h.key(Modifiers::COMMAND | Modifiers::ALT, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.type_text("draft");
    h.key(CHORD, Key::W);
    assert!(h.probe().dialog("save changes"));
    // Off a Mac the close chord is Ctrl+Shift+W, and the text box deletes a
    // word on it too: see docs/restructure/bugs.md.
    let mac = cfg!(target_os = "macos");
    assert_eq!(h.probe().panes[1].unsaved, mac);
    h.record("asked whether to save");
    h.click_text("Cancel");
    assert_eq!(h.probe().panes.len(), 2);
    if !mac {
        h.click(Pos2::new(600.0, 400.0), PointerButton::Primary);
        h.type_text("draft");
    }
    h.key(CHORD, Key::W);
    h.click_text("Don't Save");
    h.settle("the file is gone", |p| p.panes.len() == 1);
    h.record("closed without saving");
}

const LONG_NAME: &str = "a very long name for a terminal that does not fit its row at all";

/// Renaming from the row's menu and the tab bar: a given name stays.
fn renaming_tabs(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    h.start_in_alpha();
    h.shell_prints(1, b"\x1b]0;vim\x07");
    assert_eq!(h.probe().panes[0].label, "vim", "a program names its tab");

    let row = h.in_list("vim");
    h.click(row, PointerButton::Secondary);
    h.record("the row's menu");
    h.click_text("Rename");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("mine");
    h.record("renaming in the list");
    h.key(Modifiers::NONE, Key::Enter);
    h.shell_prints(1, b"\x1b]0;less\x07");
    assert_eq!(h.probe().panes[0].label, "mine");

    let tab = in_bar(h, "mine");
    h.double_click(tab);
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("not this");
    h.record("renaming in the tab bar");
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.probe().panes[0].label, "mine", "Escape cancels");

    h.rename_tab("mine", LONG_NAME);
    assert_eq!(h.probe().panes[0].label, LONG_NAME);
    h.record("a name too long to fit");

    // An empty name goes back to the program's.
    let tab = h.probe().panes[0].rect.expect("on screen");
    let row = h.in_list_starting("a very long");
    h.click(row, PointerButton::Secondary);
    h.click_text("Rename");
    h.key(Modifiers::COMMAND, Key::A);
    h.key(Modifiers::NONE, Key::Backspace);
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().panes[0].label, "less");
    h.record("an empty name gives the program its say again");
    assert_eq!(h.probe().panes[0].rect, Some(tab));
    assert!(h.typed(1).is_empty(), "no key reached the shell");
}

/// Back and Forward through the tabs focused, and Ctrl+Tab between two.
fn back_forward_and_last(h: &mut Harness) {
    three_tabs(h);
    let one = h.in_list("one");
    h.click(one, PointerButton::Primary);
    let history = Harness::history_modifiers();

    h.key(history, Key::OpenBracket);
    assert_eq!(focused(h), "three");
    h.key(history, Key::OpenBracket);
    assert_eq!(focused(h), "two");
    h.key(history, Key::CloseBracket);
    assert_eq!(focused(h), "three");
    h.record("back twice and forward once, by key");

    let back = h.find_text("←").center();
    h.click(back, PointerButton::Primary);
    assert_eq!(focused(h), "two");
    let forward = h.find_text("→").center();
    h.click(forward, PointerButton::Primary);
    assert_eq!(focused(h), "three");

    let middle = Pos2::new(600.0, 400.0);
    h.click(middle, PointerButton::Extra1);
    assert_eq!(focused(h), "two", "the mouse's back button");
    h.click(middle, PointerButton::Extra2);
    assert_eq!(focused(h), "three");

    h.key(Modifiers::CTRL, Key::Tab);
    assert_eq!(focused(h), "two", "the one focused before");
    h.key(Modifiers::CTRL, Key::Tab);
    assert_eq!(focused(h), "three");
    h.record("the last tab, and the one before it");

    // A closed tab is stepped over.
    let two = h.in_list("two");
    h.click(two, PointerButton::Middle);
    h.key(history, Key::OpenBracket);
    assert_eq!(focused(h), "one");
    assert!(h.typed(1).is_empty() && h.typed(3).is_empty());
}

/// ⌘1–9 and the previous and next tab, and what the terminals hear of it.
fn numbered_and_neighbouring_tabs(h: &mut Harness) {
    three_tabs(h);
    for session in 1..=3 {
        // Asks to be told when it gets and loses the keyboard (`?1004h`).
        h.shell_prints(session, b"\x1b[?1004h");
        h.typed(session);
    }
    let numbered = Harness::numbered_tab_modifiers();

    let order = [Key::Num1, Key::Num2, Key::Num3].map(|key| {
        h.key(numbered, key);
        focused(h)
    });
    h.record("the numbered tabs, in the list's order");
    assert_eq!(order, ["one", "two", "three"]);
    h.key(numbered, Key::Num1);
    h.key(numbered, Key::Num9);
    assert_eq!(focused(h), "one", "there is no ninth");
    h.key(numbered, Key::Num3);

    for session in 1..=3 {
        h.typed(session);
    }
    h.key(CHORD, Key::OpenBracket);
    assert_eq!(focused(h), "two");
    assert_eq!(h.typed(3), b"\x1b[O", "it lost the keyboard");
    assert_eq!(h.typed(2), b"\x1b[I");
    h.key(CHORD, Key::CloseBracket);
    assert_eq!(focused(h), "three");
    h.key(CHORD, Key::CloseBracket);
    assert_eq!(focused(h), "one", "round to the first");
    h.record("previous and next");
}

/// The tab named `name` in the tab bar of a window that is one split wide.
fn in_bar(h: &mut Harness, name: &str) -> Pos2 {
    let found = h.texts(name);
    let tab = found.iter().find(|r| BAR.contains(&r.center().y));
    tab.expect("a tab").center()
}

/// The height the tab bar takes, under the title bar.
const BAR: std::ops::Range<f32> = 28.0..60.0;

/// Tabs dragged along the tab bar and rows along the list.
fn dragging_to_reorder(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    three_tabs(h);
    let (one, three) = (in_bar(h, "one"), in_bar(h, "three"));
    h.drag_and_hold(one, three + egui::vec2(120.0, 0.0));
    h.record("a tab held past the last one");
    h.button(PointerButton::Primary, false);
    assert_eq!(tabs(h).0, ["two", "three", "one"]);
    h.record("moved to the end of the bar");

    let before = h.rows_of(&["one", "two", "three"]);
    let first = h.in_list(&before[0]);
    let last = h.in_list(&before[2]);
    h.drag(first, last + egui::vec2(0.0, 6.0));
    let after = h.rows_of(&["one", "two", "three"]);
    assert_eq!(
        after,
        [&before[1], &before[2], &before[0]].map(String::clone)
    );
    h.record("a row moved below the last one");
}

/// The numbered chords past the third tab.
fn numbered_up_to_nine(h: &mut Harness) {
    // Nine rows that stay where they are.
    h.setting("nav_stable_rows", 9);
    three_tabs(h);
    for name in ["four", "five", "six", "seven", "eight", "nine"] {
        h.open_terminal();
        rename(h, name);
    }
    let numbered = Harness::numbered_tab_modifiers();
    for (key, name) in [
        (Key::Num4, "four"),
        (Key::Num5, "five"),
        (Key::Num6, "six"),
        (Key::Num7, "seven"),
        (Key::Num8, "eight"),
        (Key::Num9, "nine"),
    ] {
        h.key(numbered, Key::Num1);
        assert_eq!(focused(h), "one");
        h.key(numbered, key);
        assert_eq!(focused(h), name);
    }
    h.record("the ninth of nine");
}
