//! Going to a tab or a workspace that another window shows, and what a window
//! can't simply be given: one that is already there, or a workspace that is
//! gone.

use super::NO_FOLDER;
use egui::{Key, Modifiers, PointerButton};
use serde_json::json;

use super::drag::OUTSIDE;
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Windows,
        &[
            ("switching_across_windows", switching_across_windows),
            (
                "a_workspace_left_without_its_tab",
                workspace_without_its_tab,
            ),
            ("a_shell_that_reports_no_folder", no_folder),
            ("a_window_asked_for_twice", asked_for_twice),
            ("an_empty_window_gone_to_from_a_folder_in_it", empty_window),
            ("a_window_that_begins_with_a_file", begins_with_a_file),
            ("a_saved_window_of_a_workspace_that_is_gone", workspace_gone),
            ("moving_a_tab_from_a_window_without_one", no_tab_to_move),
            (
                "searching_in_a_window_that_lost_its_tab",
                search_without_tab,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// The entry or heading `text` of the quick switcher of the window in front.
fn switch_to(h: &mut Harness, text: &str) {
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    // By its title: the probe's dialogs are the main window's alone.
    assert!(h.probe().shows("Quick Switcher"), "to {text}");
    let at = h.in_dialog(text);
    h.click(at, PointerButton::Primary);
}

/// Types `what` into whichever terminal has the keyboard, and checks that it
/// is that of `session`: that says which window was brought forward.
fn keys_reach(h: &mut Harness, what: &str, session: u32) {
    h.type_text(what);
    assert_eq!(
        String::from_utf8_lossy(&h.typed(session)),
        what,
        "session {session} has the keyboard"
    );
}

/// "loose" in no workspace and "ay" of alpha in the main window, "bee" of
/// beta in a second one.
fn switching_across_windows(h: &mut Harness) {
    h.workspace("alpha");
    h.workspace("beta");
    h.start();
    let loose = h.name_of(1);
    h.rename_tab(&loose, "loose");
    let card = h.in_cards("alpha");
    h.click(card, PointerButton::Primary);
    h.settle("alpha's terminal", |p| p.sessions.len() == 2);
    let ay = h.name_of(2);
    h.rename_tab(&ay, "ay");
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);

    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 3);
    // Named by its shell: its own name is that of the heading over it.
    h.shell_prints(3, b"\x1b]0;bee\x07");
    h.settle("its name", |p| p.shows("bee"));
    h.focus_window(1);

    switch_to(h, "beta");
    keys_reach(h, "1", 3);
    switch_to(h, "alpha");
    keys_reach(h, "2", 2);
    h.record("back in the main window by the workspace's name");

    switch_to(h, "bee");
    keys_reach(h, "3", 3);
    switch_to(h, "ay");
    keys_reach(h, "4", 2);
    h.focus_window(2);
    switch_to(h, "loose");
    keys_reach(h, "5", 1);
    h.focus_window(2);
    switch_to(h, "Other");
    keys_reach(h, "6", 1);

    // From a window to a tab of its own, and from the main one to a tab in
    // no workspace.
    h.focus_window(2);
    switch_to(h, "bee");
    keys_reach(h, "9", 3);
    h.focus_window(1);
    switch_to(h, "loose");
    keys_reach(h, "a", 1);
    switch_to(h, "ay");
    keys_reach(h, "7", 2);
    switch_to(h, "Other");
    keys_reach(h, "8", 1);
    h.record("the tabs in no workspace, by their heading");

    // After a restart the second window has no focused terminal (see
    // docs/restructure/bugs.md): going to it by its name picks its first.
    h.restart();
    h.settle("both windows again", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    switch_to(h, "beta");
    assert_eq!(h.probe().extra_windows.len(), 1);
    h.record("to the restored window by the workspace's name");
}

/// A workspace gone back to after the tab it showed was closed shows its
/// first.
fn workspace_without_its_tab(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.open_terminal();
    let second = h.name_of(2);
    let row = h.last_in_list(&second);
    h.rename_row(row, "used last");
    // Two tabs are left of alpha, so that "its first" is one of several.
    h.open_terminal();
    let row = h.in_list("used last");
    h.click(row, PointerButton::Primary);
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("beta's terminal", |p| p.sessions.len() == 4);
    let row = h.in_list("used last");
    h.click(row, PointerButton::Middle);
    h.settle("it is gone", |p| p.sessions.len() == 3);
    let card = h.in_cards("alpha");
    h.click(card, PointerButton::Primary);
    keys_reach(h, "first", 1);
    h.record("back to alpha, on its first tab");

    // With no tab left anywhere, a workspace gone to gets a terminal.
    for left in [2, 1, 0] {
        h.key(CHORD, Key::W);
        h.settle("one tab fewer", |p| p.panes.len() == left);
    }
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal for beta", |p| p.panes.len() == 1);
    assert_eq!(h.probe().active_workspace.as_deref(), Some("beta"));
    h.record("a workspace gone to with nothing open");
}

/// A shell that reports an empty folder: the panel has none to show.
fn no_folder(h: &mut Harness) {
    h.start_in_alpha();
    h.shell_prints(1, NO_FOLDER);
    let p = h.probe();
    assert!(p.session(1).expect("there").cwd.is_empty());
    h.record("no folder to show");
}

/// A window already open is brought forward, not opened again, and a second
/// window can be asked for from the first.
fn asked_for_twice(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);

    // Its own card there offers a new window, which it has.
    h.card_menu("beta", "Open in new window");
    assert_eq!(h.probe().extra_windows.len(), 1, "not a second one");

    h.focus_window(1);
    let card = h.in_cards("beta");
    h.drag(card, OUTSIDE);
    assert_eq!(h.probe().extra_windows.len(), 1, "not a second one");
    keys_reach(h, "dragged out", 2);

    // "Open here" for a workspace with no window of its own saves the
    // windows from within this one's frame: what it keeps is this window's,
    // not the main one's. With a window to take back it would crash: see
    // docs/restructure/bugs.md.
    h.focus_window(2);
    h.key(CHORD, Key::J);
    h.card_menu("gamma", "Open here");
    let saved = h.data_file_text("windows.json").expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    assert_eq!(saved[0]["workspace_id"], 2);
    assert_eq!(saved[0]["notes_panel_collapsed"], true, "{saved}");
    h.record("another workspace asked here from a window");
}

/// The window a workspace is in has no tab of it: "Open … instead" for a
/// folder inside the workspace closes the dialog and does no more (see
/// docs/restructure/bugs.md).
fn empty_window(h: &mut Harness) {
    let sub = h.work().join("beta/sub");
    std::fs::create_dir_all(&sub).expect("a folder");
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    let new = h.find_text("+ New \u{25be}").center();
    h.click(new, PointerButton::Primary);
    h.answer_picker(std::slice::from_ref(&sub));
    h.click_text("Open Folder\u{2026}");
    h.settle("the dialog", |p| p.dialog("open folders"));
    h.record("a folder of beta picked in the main window");

    h.click_text("Open \"beta\" instead");
    let p = h.probe();
    assert!(!p.dialog("open folders"));
    assert_eq!((p.sessions.len(), p.extra_windows.len()), (1, 1));
    keys_reach(h, "still here", 1);
    h.record("nothing else happens");

    // Asked from the empty window itself, it has nothing to go to either.
    h.focus_window(2);
    let new = h.find_text("+ New \u{25be}").center();
    h.click(new, PointerButton::Primary);
    h.answer_picker(std::slice::from_ref(&sub));
    h.click_text("Open Folder\u{2026}");
    h.settle("the dialog", |p| p.shows("Open \"beta\" instead"));
    h.click_text("Open \"beta\" instead");
    h.settle("a terminal for beta", |p| p.sessions.len() == 2);
    assert_eq!(h.probe().extra_windows.len(), 1);
    h.record("from the window itself it gets a terminal there");
}

/// The new window shows the first tab of its workspace, which need not be a
/// terminal.
fn begins_with_a_file(h: &mut Harness) {
    h.write_file("beta/first.txt", "begins here\n");
    h.start_in_alpha_beside(&["beta"]);
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("beta's terminal", |p| p.sessions.len() == 2);
    let entry = h.in_panel("\u{2261} first.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("the file", |p| p.shows("begins here"));
    // A name of its own: on Windows both shells give theirs the same.
    let terminal = h.name_of(2);
    let row = h.last_in_list(&terminal);
    h.rename_row(row, "closed next");
    let row = h.in_list("closed next");
    h.click(row, PointerButton::Middle);
    h.settle("only the file is left of beta", |p| p.sessions.len() == 1);

    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    let p = h.probe();
    let front = p.extra_windows[0].1.and_then(|id| p.pane(id));
    assert_eq!(front.map(|pane| pane.kind), Some("editor"));
    h.focus_window(2);
    h.record("a window that begins with its file");
}

/// `windows.json` can name a workspace that is deleted since.
fn workspace_gone(h: &mut Harness) {
    h.workspace("alpha");
    h.workspace("beta");
    h.setting("default_workspace_id", 1);
    let windows = json!([
        { "id": 4, "workspace_id": 9, "inner_size": [800.0, 600.0] },
        { "id": 5, "workspace_id": 2, "inner_size": [800.0, 600.0] },
    ]);
    h.data_file("windows.json", &windows.to_string());
    h.start();
    h.settle("beta's window alone", |p| p.extra_windows.len() == 1);
    let p = h.probe();
    assert_eq!(p.extra_windows[0].0, "beta");
    assert_eq!(p.windows.len(), 2);
    h.record("the other window stays shut");
}

/// The splits are the main window's; the empty window has no tab to move in
/// them.
fn no_tab_to_move(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.splits.len() == 2);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    let before = h.probe().layout;
    for action in [AppAction::MoveTabToPrevGroup, AppAction::MoveTabToNextGroup] {
        h.press_shortcut(action);
    }
    let p = h.probe();
    assert_eq!(p.extra_windows, [("beta".to_string(), None)]);
    assert_eq!((p.layout, p.splits.len()), (before, 2), "nothing moved");
    h.record("no tab moved");
}

/// Beta's only tab ends while its window lists every workspace: the window
/// shows alpha's terminal instead, and its search does not find it. See
/// docs/restructure/bugs.md.
fn search_without_tab(h: &mut Harness) {
    two_windows(h);
    let filter = h.in_list("beta");
    h.choose(filter, "All Workspaces");
    h.shell_exits(2);
    h.settle("its tab gone", |p| p.sessions.len() == 1);
    h.record("alpha's terminal in both windows");
    h.typed(1);
    h.press_shortcut(AppAction::SearchTerminal);
    h.record("search asked for in beta's window: the box is in the main one");
    h.type_text("find");
    assert_eq!(h.typed(1), b"find", "typed into the shell");
}
