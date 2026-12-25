//! The command palette, leaving a menu without picking anything, the menus
//! and pickers no feature's own scenarios open, and the macOS menu bar. What
//! a menu's entries do is mostly with the feature they belong to.

use egui::{Key, Modifiers, PointerButton, Pos2};

use super::tabs::OTHER_SHELL;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    #[allow(unused_mut)]
    let mut all = Scenario::list(
        Area::Menus,
        &[
            ("the_command_palette", command_palette),
            ("menus_left_without_picking", left_without_picking),
            ("closing_every_tab_of_a_split", closing_every_tab_of_a_split),
            ("menu_entries_of_their_own", entries_of_their_own),
            ("the_menu_of_markdown_tabs", markdown_tabs),
            ("a_colour_of_your_own", custom_colour),
        ],
    );
    // Only a Mac has a menu bar.
    #[cfg(target_os = "macos")]
    all.extend(Scenario::list(
        Area::Menus,
        &[("the_menu_bar_of_a_mac", menu_bar)],
    ));
    all
}

/// A point of the terminal that no menu reaches.
const AWAY: Pos2 = Pos2::new(600.0, 600.0);

fn escape(h: &mut Harness) {
    h.key(Modifiers::NONE, Key::Escape);
}

fn open(h: &mut Harness, dialog: &str) -> bool {
    h.probe().dialog(dialog)
}

fn palette(h: &mut Harness) {
    h.press_shortcut(AppAction::CommandPalette);
    assert!(open(h, "palette"));
}

fn command_palette(h: &mut Harness) {
    h.start_in_alpha();
    palette(h);
    h.record("every command");
    h.type_text("split");
    h.record("those that say split");
    h.key(Modifiers::NONE, Key::ArrowDown);
    h.key(Modifiers::NONE, Key::ArrowDown);
    h.key(Modifiers::NONE, Key::ArrowUp);
    h.key(Modifiers::NONE, Key::Enter);
    assert!(!open(h, "palette"));
    h.settle("a second split", |p| p.splits.len() == 2);
    assert!(h.probe().layout.contains('/'), "the second command");
    h.record("run by Enter");

    palette(h);
    h.type_text("unsplit all");
    let entry = h.in_dialog(AppAction::UnsplitAll.description());
    h.click(entry, PointerButton::Primary);
    assert!(!open(h, "palette"));
    assert_eq!(h.probe().splits.len(), 1, "run by a click");

    palette(h);
    h.type_text("sidebar");
    h.key(Modifiers::NONE, Key::Enter);
    assert!(!h.probe().left_panel);

    palette(h);
    h.type_text("zzz");
    h.record("no such command");
    h.key(Modifiers::NONE, Key::Enter);
    assert!(open(h, "palette"), "nothing to run");
    escape(h);
    assert!(!open(h, "palette"));
    palette(h);
    h.click(Pos2::new(40.0, 700.0), PointerButton::Primary);
    assert!(!open(h, "palette"), "a click outside");
    palette(h);
    h.press_shortcut(AppAction::CommandPalette);
    assert!(!open(h, "palette"), "the chord again");
    let typed: Vec<Vec<u8>> = [1, 2].map(|session| h.typed(session)).into();
    assert!(typed.iter().all(Vec::is_empty), "{typed:?}");
}

/// Opens a menu with `ask`, then leaves it by Escape and by a click
/// elsewhere: `entry` of it is gone and nothing came of it.
fn leave_menu(h: &mut Harness, what: &str, ask: impl Fn(&mut Harness), entry: &str) {
    let listed = |h: &mut Harness| h.texts(entry).len();
    let before = listed(h);
    for escaped in [true, false] {
        ask(h);
        assert_eq!(listed(h), before + 1, "{what} is open");
        if escaped {
            h.record(what);
            escape(h);
        } else {
            h.click(AWAY, PointerButton::Primary);
        }
        assert_eq!(listed(h), before, "{what} closed, Escape {escaped}");
    }
}

fn left_without_picking(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let tab = h.name_of(1);
    let made = |h: &mut Harness| {
        let p = h.probe();
        assert_eq!((p.panes.len(), p.windows.len()), (1, 1));
        assert_eq!(p.dialogs, Vec::<&str>::new());
    };

    let new = h.find_text("+ New \u{25be}").center();
    let menu = |h: &mut Harness| h.click(new, PointerButton::Primary);
    leave_menu(h, "the menu of new tabs", menu, OTHER_SHELL.0);
    let row = h.in_list(&tab);
    let menu = |h: &mut Harness| h.click(row, PointerButton::Secondary);
    leave_menu(h, "the menu of a row", menu, "Rename");
    let card = h.in_cards("beta");
    let menu = |h: &mut Harness| h.click(card, PointerButton::Secondary);
    leave_menu(h, "the menu of a card", menu, "Open in new window");
    let sort = h.in_list("\u{21c5}");
    let menu = |h: &mut Harness| h.click(sort, PointerButton::Primary);
    leave_menu(h, "the menu of sorts", menu, "Splits");
    let filter = h.find_text("All Workspaces").center();
    let menu = |h: &mut Harness| h.click(filter, PointerButton::Primary);
    leave_menu(h, "the filter of workspaces", menu, "beta");
    let prompt = h.find_text("ts$").center();
    let menu = |h: &mut Harness| h.click(prompt, PointerButton::Secondary);
    leave_menu(h, "the menu of a terminal", menu, "Select All");
    made(h);
    assert!(h.typed(1).is_empty(), "no Escape reached the shell");
    h.type_text("a");
    assert_eq!(h.typed(1), b"a", "and the keyboard is back with it");
}

fn entries_of_their_own(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.open_terminal();
    let prompt = h.find_text("ts$").center();
    h.click(prompt, PointerButton::Secondary);
    // The chord beside it is drawn in pieces of its own.
    h.click_text("Search (");
    assert!(open(h, "find in terminal"));
    h.record("find, from the terminal's menu");
    escape(h);

    // A workspace deleted leaves its tabs under Other, which has a menu too.
    let card = h.in_cards("alpha");
    let gears = h.texts("\u{2699}");
    let gear = gears.iter().find(|r| (r.center().y - card.y).abs() < 10.0);
    let gear = gear.expect("a gear on the card").center();
    h.click(gear, PointerButton::Primary);
    h.click_text("Delete");
    h.click_text("Delete Workspace");
    let other = h.in_cards("Other");
    h.click(other, PointerButton::Secondary);
    h.record("the menu of Other");
    h.click_text("Close all sessions");
    assert!(open(h, "close all"), "asked first, as for two tabs");
    h.click_text("Close All");
    // Not recorded: the order the closed sessions are kept in differs from
    // run to run, see docs/restructure/bugs.md.
    h.settle("all closed", |p| p.panes.is_empty());
}

/// Clicks the tab of Markdown files in the right panel that reads `label`.
fn panel_tab(h: &mut Harness, label: &str) {
    let at = h.in_panel(label);
    h.click(at, PointerButton::Primary);
}

fn markdown_tabs(h: &mut Harness) {
    h.start_in_alpha();
    for name in ["one", "two", "six"] {
        h.write_file(&format!("alpha/{name}.md"), &format!("# Heading {name}\n"));
        h.show(1, &format!("wrote {name}.md\r\n"));
        h.settle("it in the panel", |p| p.shows(&format!("Heading {name}")));
    }
    h.record("three files folded into one tab");
    panel_tab(h, "six.md (3)");
    h.record("the menu of them");
    h.click(AWAY, PointerButton::Primary);
    assert!(
        h.texts("Close All (3)").is_empty(),
        "a click elsewhere closes it"
    );
    panel_tab(h, "six.md (3)");
    escape(h);
    assert!(h.texts("Close All (3)").is_empty(), "and so does Escape");
    assert!(h.typed(1).is_empty(), "which the shell does not get");

    panel_tab(h, "six.md (3)");
    h.click_text("one.md");
    assert!(h.probe().right_tab.ends_with("one.md\")"), "picked");
    h.click(AWAY, PointerButton::Primary);
    panel_tab(h, "one.md (3)");
    let row = h.find_text("two.md").center().y;
    let crosses = h.texts("\u{d7}");
    let cross = crosses.iter().find(|r| (r.center().y - row).abs() < 6.0);
    let cross = cross.expect("a cross on the line").center();
    h.click(cross, PointerButton::Primary);
    h.record("one of them closed from the menu");
    assert!(h.texts("two.md").is_empty());
    h.click(AWAY, PointerButton::Primary);
    panel_tab(h, "one.md (2)");
    h.click_text("Close All (2)");
    assert!(h.texts("one.md (2)").is_empty());
    assert!(!h.probe().right_tab.starts_with("Markdown"));
    h.record("all closed");
}

fn colour_of(h: &mut Harness) -> serde_json::Value {
    let text = h.data_file_text("workspaces.json").expect("saved");
    let file: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    file["workspaces"][0]["color"].clone()
}

fn custom_colour(h: &mut Harness) {
    h.start_in_alpha();
    let card = h.in_cards("alpha");
    let gears = h.texts("\u{2699}");
    let gear = gears.iter().find(|r| (r.center().y - card.y).abs() < 10.0);
    h.click(gear.expect("a gear").center(), PointerButton::Primary);
    let before = colour_of(h);
    // The workspace's colour is none of the presets: its swatch is the
    // chosen custom one.
    let swatch = h.in_dialog("\u{2713}");
    h.click(swatch, PointerButton::Primary);
    h.record("the picker, open inside the dialog");
    // The dialog grew to hold it.
    h.click(IN_THE_SQUARE, PointerButton::Primary);
    h.record("a colour picked");
    h.click_text("Save");
    let after = colour_of(h);
    assert_ne!(after, before, "saved in the new colour");
    h.record("the workspace in it");
}

/// A place in the picker's square of shades.
const IN_THE_SQUARE: Pos2 = Pos2::new(440.0, 410.0);

#[cfg(target_os = "macos")]
fn menu_bar(h: &mut Harness) {
    use AppAction::*;
    h.start_in_alpha();

    h.menu_bar(ToggleLeftSidebar);
    assert!(!h.probe().left_panel);
    h.menu_bar(ToggleRightSidebar);
    assert!(!h.probe().right_panel);
    h.record("both panels hidden");
    h.menu_bar(ToggleLeftSidebar);
    h.menu_bar(ToggleRightSidebar);
    let p = h.probe();
    assert!(p.left_panel && p.right_panel);
    h.menu_bar(ToggleTabBar);
    h.record("the tab bar shown");

    for (action, dialog) in [
        (OpenQuickSwitcher, "switcher"),
        (ReopenClosedSession, "closed sessions"),
        (ToggleShortcutHelp, "shortcuts"),
    ] {
        h.menu_bar(action);
        assert!(open(h, dialog), "{dialog}");
        h.menu_bar(action);
        assert!(!open(h, dialog), "{dialog} again closes it");
    }
    h.menu_bar(OpenSettings);
    h.menu_bar(OpenSettings);
    assert!(open(h, "settings"), "Settings… stays open");
    h.record("the settings, from the menu bar");
}

/// The menu of the \u{2716} on the bar under a split, which no button stands
/// for: every tab of that split, and none of the other's.
fn closing_every_tab_of_a_split(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.press_shortcut(AppAction::SplitVertical);
    h.settle("the split", |p| p.splits.len() == 2 && p.panes.len() == 3);
    let other = h.probe().splits[1].panes.clone();

    let crosses = h.texts("\u{2716}");
    let top = crosses.iter().min_by(|a, b| a.min.y.total_cmp(&b.min.y));
    let top = top.expect("a cross under each split").center();
    h.click(top, PointerButton::Secondary);
    h.record("the menu of the cross");
    h.click_text("Close All Tabs in This Split");
    assert!(open(h, "close all"), "asked first, for two tabs");
    assert_eq!(h.probe().panes.len(), 3);
    h.click_text("Close All");
    // Not recorded: see docs/restructure/bugs.md, the order of closed
    // sessions.
    h.settle("the split closed", |p| p.panes.len() == 1);
    let left = h.probe();
    assert_eq!(left.splits.len(), 1);
    assert_eq!(left.splits[0].panes, other, "the other split's tab stays");
}
