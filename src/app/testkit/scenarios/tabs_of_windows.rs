//! Which window a tab ends up in, and is seen in, when windows close or tabs
//! are asked for from another one: always the main window's or the one asked
//! from, and never one where a filter hides it.

use egui::{Key, PointerButton, Pos2};

use super::across_windows::{delete_workspace, keys_reach, windows_for, windows_left, CHORD};
use super::session_list::{open_filter, pick_under};
use crate::app::testkit::{Area, Harness, Probe, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Windows,
        &[
            ("closing_one_of_two", closing_one_of_two),
            ("deleting_ones_own_beside_another", own_beside_another),
            ("finding_text_in_a_hidden_tab", finding_a_hidden_tab),
            ("reopening_what_the_filter_hides", reopening_hidden),
            ("opening_the_folder_of_another_window", folder_elsewhere),
            ("opening_a_file_another_window_has", file_elsewhere),
            (
                "opening_a_folder_beside_its_older_tab",
                folder_beside_a_split,
            ),
            ("a_card_leads_to_the_tabs", card_to_the_tabs),
            (
                "the_next_workspace_passes_other_windows",
                next_passes_others,
            ),
            ("what_a_window_showed_comes_back", filter_comes_back),
            ("opening_here_beside_a_split", here_beside_a_split),
            (
                "a_filter_that_hides_the_focused_split",
                filter_hides_the_focus,
            ),
            ("a_file_of_no_workspace_opened_again", loose_file_again),
            (
                "a_new_file_saved_into_another_workspace",
                saved_into_another_workspace,
            ),
        ],
    )
}

/// The tabs in the main window's splits.
fn in_main(h: &mut Harness) -> Vec<u32> {
    let splits = h.probe().splits;
    let mut tabs: Vec<u32> = splits.into_iter().flat_map(|s| s.panes).collect();
    tabs.sort_unstable();
    tabs
}

fn click_card(h: &mut Harness, name: &str) {
    let card = h.in_cards(name);
    h.click(card, PointerButton::Primary);
}

/// The tab of beta, now in the main window, is there to be used.
fn beta_is_in_main(h: &mut Harness) {
    assert_eq!(in_main(h), [0, 1], "alpha's and beta's");
    h.focus_window(1);
    let row = h.in_list("in beta");
    h.click(row, PointerButton::Primary);
    keys_reach(h, "here now", 2);
}

fn closing_one_of_two(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    windows_for(h, &["beta", "gamma"]);
    h.focus_window(2);
    h.close_window();
    h.settle("beta's window shut", |p| p.extra_windows.len() == 1);
    assert_eq!(windows_left(h), ["gamma"]);
    beta_is_in_main(h);
    h.record("its tab in the main window");
}

fn own_beside_another(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    windows_for(h, &["beta", "gamma"]);
    h.focus_window(2);
    delete_workspace(h, "beta");
    h.settle("beta's window shut", |p| p.extra_windows.len() == 1);
    beta_is_in_main(h);
    h.record("its tab in the main window");
}

/// Alpha, brought into beta's window, is what its list shows; then text of
/// beta's terminal is picked from a search in all of them.
fn finding_a_hidden_tab(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.shell_prints(2, b"the needle\r\n");
    h.card_menu("alpha", "Open here");
    keys_reach(h, "alpha's", 1);
    h.press_shortcut(AppAction::SearchAllSessions);
    h.type_text("needle");
    h.settle("found", |p| p.shows("the needle"));
    h.enter();
    keys_reach(h, "beta's", 2);
    h.record("beta's terminal in front");
}

fn reopening_hidden(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.open_terminal();
    h.key(CHORD, Key::W);
    h.settle("closed", |p| p.sessions.len() == 1);
    h.card_menu("beta", "Open in new window");
    h.settle("its window", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.enter();
    h.settle("it is back", |p| p.sessions.len() == 3);
    keys_reach(h, "again", 4);
    h.record("alpha's terminal in front");
}

/// Picks `path` with the entry `kind` of the "+ New" menu.
fn pick(h: &mut Harness, kind: &str, path: &str) {
    let new = h.find_text("+ New \u{25be}").center();
    h.click(new, PointerButton::Primary);
    let path = h.work().join(path);
    h.answer_picker(&[path]);
    h.click_text(kind);
}

/// Opens beta's folder in the window in front.
fn open_beta(h: &mut Harness) {
    let before = h.probe().sessions.len();
    pick(h, "Open Folder\u{2026}", "beta");
    h.settle("the dialog", |p| p.dialog("open folders"));
    h.click_text("Open");
    h.settle("a terminal", |p| p.sessions.len() == before + 1);
}

fn file_elsewhere(h: &mut Harness) {
    h.write_file("beta/first.txt", "begins here\n");
    h.start_in_alpha_beside(&["beta"]);
    pick(h, "Open File\u{2026}", "beta/first.txt");
    h.settle("the file", |p| p.shows("begins here"));
    h.card_menu("beta", "Open in new window");
    h.settle("beta's window", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    let field = open_filter(h, "All Workspaces");
    // The menu is drawn over the row of alpha's terminal, after it.
    let left = |r: &egui::Rect| r.max.x < 180.0 && r.min.y > field;
    let entry = h.texts("alpha").into_iter().rfind(left);
    h.click(entry.expect("in the menu").center(), PointerButton::Primary);
    assert!(h.texts("All Workspaces").is_empty(), "only alpha listed");
    keys_reach(h, "before", 1);
    pick(h, "Open File\u{2026}", "beta/first.txt");
    let named = |p: &Probe, name: &str| p.panes.iter().filter(|t| t.label == name).count();
    h.settle("no second tab of it", |p| named(p, "first.txt") == 1);
    h.focus_window(1);
    keys_reach(h, "after", 1);
    h.record("alpha's terminal still shown, only alpha listed");
}

fn folder_beside_a_split(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    click_card(h, "beta");
    h.settle("beta's terminal", |p| p.sessions.len() == 2);
    click_card(h, "alpha");
    keys_reach(h, "alpha's", 1);
    h.key(CHORD, Key::Backslash);
    h.settle("a split", |p| p.sessions.len() == 3);
    open_beta(h);
    keys_reach(h, "the new one", 4);
    h.record("alpha still shown on the left");
    h.press_shortcut(AppAction::SwitchToLastSession);
    keys_reach(h, "the one before", 3);
}

fn folder_elsewhere(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.focus_window(1);
    open_beta(h);
    keys_reach(h, "the new one", 3);
    h.record("the new terminal has the keyboard");
}

fn card_to_the_tabs(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.focus_window(1);
    let row = h.in_list("in beta");
    h.drag(row, Pos2::new(600.0, 400.0));
    assert_eq!(in_main(h), [0, 1], "dropped here");
    let name = h.name_of(1);
    let row = h.in_list(&name);
    h.click(row, PointerButton::Primary);
    keys_reach(h, "alpha's", 1);
    click_card(h, "beta");
    keys_reach(h, "beta's", 2);
    h.record("the card leads to it, not to beta's empty window");
}

fn next_passes_others(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma", "delta"]);
    windows_for(h, &["beta"]);
    h.focus_window(1);
    click_card(h, "delta");
    h.settle("delta's terminal", |p| p.sessions.len() == 3);
    h.focus_window(2);
    h.card_menu("alpha", "Open here");
    keys_reach(h, "alpha's", 1);
    h.focus_window(1);
    h.press_shortcut(AppAction::NextWorkspace);
    h.settle("gamma", |p| p.active_workspace.as_deref() == Some("gamma"));
    keys_reach(h, "gamma's", 4);
    h.press_shortcut(AppAction::NextWorkspace);
    keys_reach(h, "delta's", 3);
    h.record("alpha and beta are passed");
}

fn filter_comes_back(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.card_menu("alpha", "Open here");
    keys_reach(h, "alpha's", 1);
    h.restart();
    h.settle("both windows", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.settle("alpha in it", |p| p.extra_windows[0].1 == Some(0));
    h.record("beta's window shows alpha still");
}

fn here_beside_a_split(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.key(CHORD, Key::Backslash);
    h.settle("a split", |p| p.sessions.len() == 3);
    h.card_menu("alpha", "Open here");
    keys_reach(h, "alpha's", 1);
    h.record("alpha beside beta, neither hidden");
    let at = Pos2::new(500.0, 400.0);
    h.click(at, PointerButton::Primary);
    keys_reach(h, "beta's", 2);
}

/// Alpha's terminal in the split that fills the window, beta's in the other.
fn filter_hides_the_focus(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.key(CHORD, Key::Backslash);
    h.settle("a split", |p| p.sessions.len() == 2);
    click_card(h, "beta");
    keys_reach(h, "beta's", 3);
    h.click(Pos2::new(300.0, 400.0), PointerButton::Primary);
    keys_reach(h, "alpha's", 1);
    h.key(CHORD, Key::Z);
    h.settle("it fills the window", |p| p.zoomed.is_some());
    let field = open_filter(h, "All Workspaces");
    pick_under(h, field, "beta");
    h.settle("no longer", |p| p.zoomed.is_none());
    keys_reach(h, "again", 3);
    assert!(h.probe().panes[0].rect.is_none(), "alpha's split is hidden");
    assert_eq!(h.probe().active_workspace.as_deref(), Some("beta"));
    h.record("beta's terminal shown, with the keyboard");
}

/// From beta's window: the tab stays in view there, and the file it now is
/// does not open a second time.
fn saved_into_another_workspace(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.press_shortcut(AppAction::NewFile);
    h.type_text("typed here");
    let path = h.work().join("alpha").join("moved.txt");
    h.answer_picker(&[path]);
    h.key(egui::Modifiers::COMMAND, Key::S);
    let is_it = |label: &str| label == "moved.txt";
    h.settle("saved", |p| p.panes.iter().any(|pane| is_it(&pane.label)));
    assert!(h.probe().shows("typed here"), "still in view");
    h.type_text(", and more");
    h.record("the tab in beta's window");
    let tabs = h.probe().panes.len();
    h.settle("in the tree", |p| p.shows("\u{2261} moved.txt"));
    h.click_text("\u{2261} moved.txt");
    h.settle("no second tab of it", |p| p.panes.len() == tabs);
    assert!(h.probe().shows("typed here, and more"));
}

/// One text per file: a second one would undo what the first saves.
fn loose_file_again(h: &mut Harness) {
    h.write_file("loose.txt", "in no workspace\n");
    h.start_in_alpha_beside(&["beta"]);
    pick(h, "Open File\u{2026}", "loose.txt");
    h.settle("the file", |p| p.shows("in no workspace"));
    click_card(h, "beta");
    h.settle("beta's terminal", |p| p.sessions.len() == 2);
    let tabs = h.probe().panes.len();
    pick(h, "Open File\u{2026}", "loose.txt");
    h.settle("the file again", |p| p.shows("in no workspace"));
    assert_eq!(h.probe().panes.len(), tabs, "the same tab");
    h.record("its tab in front");
}
