//! Finding a session to go back to: among the closed ones, and in the
//! quick switcher.

use egui::{Key, Modifiers, PointerButton, Pos2};

use super::search::{down, enter, escape, open, says, OUTSIDE};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Search,
        &[
            ("searching_closed_sessions", searching_closed_sessions),
            ("the_quick_switcher", the_quick_switcher),
            ("searching_in_the_switcher", searching_in_the_switcher),
        ],
    )
}

const SEARCH_CLOSED: &str = "Search closed sessions...";
const NONE_CLOSED: &str = "No recently closed sessions";

/// Three terminals, two of them closed: "banana", then "apple".
fn two_closed(h: &mut Harness) {
    h.start_in_alpha();
    let first = h.name_of(1);
    h.rename_tab(&first, "cherry");
    for name in ["apple", "banana"] {
        h.open_terminal();
        let session = h.probe().sessions.last().expect("one").id;
        let current = h.name_of(session);
        h.rename_tab(&current, name);
        h.show(session, &format!("the {name} said this\r\n"));
    }
    for left in [2, 1] {
        h.press_shortcut(AppAction::CloseCurrentPane);
        h.settle("it closed", |p| p.panes.len() == left);
    }
}

/// The right end of a row of the closed sessions.
const ROW_END: f32 = 905.0;

/// Picks `entry` in the menu of the closed session `name`, asked for at the
/// end of its row.
fn closed_menu(h: &mut Harness, name: &str, entry: &str) {
    let row = h.in_dialog(name);
    h.click(Pos2::new(ROW_END, row.y), PointerButton::Secondary);
    let item = h.texts(entry)[0];
    let outside = Pos2::new(item.max.x - 2.0, item.center().y);
    h.click(outside, PointerButton::Primary);
}

fn labels(h: &mut Harness) -> Vec<String> {
    h.probe().panes.iter().map(|p| p.label.clone()).collect()
}

fn searching_closed_sessions(h: &mut Harness) {
    two_closed(h);
    h.press_shortcut(AppAction::ReopenClosedSession);
    assert!(open(h, "closed sessions"));
    h.record("the closed sessions, the last one first");
    h.type_text("BAN");
    assert_eq!(says(h, "apple"), 0);
    h.record("by name, in any case");
    h.type_text("x");
    assert_eq!(says(h, NONE_CLOSED), 1);
    enter(h);
    assert!(open(h, "closed sessions"), "nothing to restore");
    escape(h);
    assert!(!open(h, "closed sessions"));

    h.press_shortcut(AppAction::ReopenClosedSession);
    assert_eq!(says(h, SEARCH_CLOSED), 1, "the box starts empty");
    down(h);
    down(h);
    h.key(Modifiers::NONE, Key::ArrowUp);
    enter(h);
    assert!(!open(h, "closed sessions"));
    h.settle("it again", |p| p.panes.len() == 2);
    assert_eq!(labels(h), ["cherry", "apple"]);
    h.settle("with what it said", |p| p.shows("the apple said this"));
    h.record("restored");

    h.press_shortcut(AppAction::ReopenClosedSession);
    let row = h.find_text("banana").center();
    h.click(row, PointerButton::Secondary);
    // The menu opens under the picker: see docs/restructure/bugs.md.
    h.record("a row's menu, hidden behind the picker");
    escape(h);
    assert!(!open(h, "closed sessions"));

    // Only what sticks out past the picker can be seen and clicked.
    h.press_shortcut(AppAction::ReopenClosedSession);
    closed_menu(h, "banana", "Delete from history");
    assert!(open(h, "closed sessions"));
    assert_eq!(says(h, "banana"), 0);
    assert_eq!(says(h, NONE_CLOSED), 0);
    h.record("deleted from the history, the restored one still in it");
    h.click(OUTSIDE, PointerButton::Primary);
    assert!(!open(h, "closed sessions"));

    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("it closed", |p| p.panes.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    closed_menu(h, "apple", "Restore");
    h.settle("restored from the menu", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("it closed", |p| p.panes.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    let row = h.in_dialog("apple");
    h.click(row, PointerButton::Primary);
    h.settle("restored by a click", |p| p.panes.len() == 2);
    assert!(!open(h, "closed sessions"));

    h.press_shortcut(AppAction::ReopenClosedSession);
    h.press_shortcut(AppAction::ReopenClosedSession);
    assert!(!open(h, "closed sessions"), "the chord closes it too");
}

const SWITCHER: &str = "Quick Switcher";
const TYPE_TO_SEARCH: &str = "Type to search sessions...";

/// "cherry" and "apple" in alpha and "banana" in beta, which is in front.
fn three_tabs(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let first = h.name_of(1);
    h.rename_tab(&first, "cherry");
    h.open_terminal();
    let second = h.name_of(2);
    h.rename_tab(&second, "apple");
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal for beta", |p| p.sessions.len() == 3);
    let third = h.name_of(3);
    h.rename_tab(&third, "banana");
}

fn front(h: &mut Harness) -> String {
    let p = h.probe();
    let pane = p.focused_pane.and_then(|id| p.pane(id));
    pane.expect("a tab in front").label.clone()
}

fn switcher(h: &mut Harness) {
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    assert!(open(h, "switcher"));
}

fn the_quick_switcher(h: &mut Harness) {
    three_tabs(h);
    switcher(h);
    h.record("every workspace and its sessions, the one in front first");
    h.type_text("2");
    h.record("a workspace picked by its number");
    h.type_text("b");
    assert!(!open(h, "switcher"));
    assert_eq!(front(h), "apple");
    assert!(h.typed(2).is_empty(), "nothing of it reached the shell");

    switcher(h);
    let cherry = h.in_dialog("cherry");
    h.click(cherry, PointerButton::Primary);
    assert!(!open(h, "switcher"));
    assert_eq!(front(h), "cherry");

    switcher(h);
    let heading = h.in_dialog("beta");
    h.click(heading, PointerButton::Primary);
    assert!(!open(h, "switcher"));
    assert_eq!(h.probe().active_workspace.as_deref(), Some("beta"));
    assert_eq!(front(h), "banana");

    switcher(h);
    h.type_text("2");
    h.type_text("a");
    assert_eq!(front(h), "cherry");
    switcher(h);
    enter(h);
    assert!(!open(h, "switcher"));
    assert_eq!(front(h), "cherry", "the first session of the first column");

    switcher(h);
    let cross = h.in_dialog("\u{d7}");
    h.click(cross, PointerButton::Primary);
    assert!(!open(h, "switcher"));
    switcher(h);
    h.click(Pos2::new(5.0, 700.0), PointerButton::Primary);
    assert!(!open(h, "switcher"), "a click outside closes it");
    h.click_text("\u{21c6}");
    assert!(open(h, "switcher"), "its button opens it");
    escape(h);
    assert!(!open(h, "switcher"));
    switcher(h);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    assert!(!open(h, "switcher"), "the chord closes it too");
}

fn searching_in_the_switcher(h: &mut Harness) {
    three_tabs(h);
    switcher(h);
    h.type_text("/");
    assert_eq!(says(h, TYPE_TO_SEARCH), 1);
    h.type_text("nan");
    h.record("only the sessions that have it");
    escape(h);
    assert!(open(h, "switcher"), "Escape empties the box first");
    assert_eq!(says(h, TYPE_TO_SEARCH), 1);
    h.type_text("appl");
    enter(h);
    assert!(!open(h, "switcher"));
    assert_eq!(front(h), "apple");

    switcher(h);
    assert_eq!(says(h, TYPE_TO_SEARCH), 0, "it starts over");
    h.type_text("/");
    h.type_text("zzz");
    h.record("no session has it");
    enter(h);
    escape(h);
    escape(h);
    assert!(!open(h, "switcher"));
    assert_eq!(front(h), "apple");
    assert!(h.typed(2).is_empty());
    assert_eq!(h.probe().dialogs, Vec::<&str>::new());
    assert_eq!(says(h, SWITCHER), 0);
}
