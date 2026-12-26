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
            ("taking_the_workspace_of_another_window", taken_over),
            ("deleting_the_workspace_of_ones_own_window", own_deleted),
            ("deleting_the_workspace_of_another_window", other_deleted),
            ("deleting_what_the_main_window_shows", shown_in_main_deleted),
            ("splits_of_each_window", splits_of_each_window),
            ("taking_what_the_main_window_shows", from_the_main_window),
            ("moving_a_tab_from_a_window_without_one", no_tab_to_move),
            (
                "searching_in_a_window_that_lost_its_tab",
                search_without_tab,
            ),
        ],
    )
}

pub(super) const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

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
pub(super) fn keys_reach(h: &mut Harness, what: &str, session: u32) {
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

    h.restart();
    h.settle("both windows again", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    switch_to(h, "beta");
    assert_eq!(h.probe().extra_windows.len(), 1);
    assert_eq!(h.probe().extra_windows[0].1, Some(2), "bee is focused");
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

/// A shell that reports an empty folder: the panel has none to show, and a new
/// file is saved from the workspace's.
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
    // not the main one's.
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

/// Windows of their own for `names`, each with a terminal of that name.
pub(super) fn windows_for(h: &mut Harness, names: &[&str]) {
    for (i, name) in names.iter().enumerate() {
        h.focus_window(1);
        h.card_menu(name, "Open in new window");
        h.settle("its window", |p| p.extra_windows.len() == i + 1);
        h.focus_window(i + 2);
        h.key(CHORD, Key::N);
        h.settle("its terminal", |p| p.sessions.len() == i + 2);
        let session = u32::try_from(i + 2).expect("few");
        h.shell_prints(session, format!("\x1b]0;in {name}\x07").as_bytes());
        h.settle("its name", |p| p.shows(&format!("in {name}")));
    }
}

pub(super) fn windows_left(h: &mut Harness) -> Vec<String> {
    let windows = h.probe().extra_windows;
    windows.into_iter().map(|(name, _)| name).collect()
}

pub(super) fn delete_workspace(h: &mut Harness, name: &str) {
    h.card_menu(name, "Edit workspace\u{2026}");
    h.click_text("Delete");
    h.click_text("Delete Workspace");
}

/// "Open here" in the window of delta, on the workspace of an earlier one:
/// that one closes and this one shows its tabs.
fn taken_over(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma", "delta"]);
    windows_for(h, &["beta", "gamma", "delta"]);
    h.card_menu("beta", "Open here");
    h.settle("beta's window shut", |p| p.extra_windows.len() == 2);
    assert_eq!(windows_left(h), ["gamma", "delta"]);
    keys_reach(h, "beta's", 2);
    h.record("beta's window closed from that of delta");
    let card = h.in_cards("delta");
    h.click(card, PointerButton::Primary);
    keys_reach(h, "delta again", 4);

    // Beta's tabs are in this window now, so its card leads here.
    h.focus_window(1);
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    keys_reach(h, "still there", 2);

    h.focus_window(2);
    keys_reach(h, "and gamma", 3);
    h.record("the window of gamma is as it was");
}

fn own_deleted(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    delete_workspace(h, "beta");
    h.settle("its window shut", |p| p.extra_windows.is_empty());
    h.focus_window(1);
    keys_reach(h, "still here", 1);
    h.record("the main window goes on, beta's terminal in no workspace");
}

fn other_deleted(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    windows_for(h, &["beta", "gamma"]);
    delete_workspace(h, "beta");
    h.settle("beta's window shut", |p| p.extra_windows.len() == 1);
    assert_eq!(windows_left(h), ["gamma"]);
    let main = h.probe().splits;
    assert_eq!(main[0].panes, [0, 1], "beta's terminal is in the main one");
    keys_reach(h, "still here", 3);
    h.record("the window of gamma goes on");
}

/// The workspace the main window shows, deleted from another window: neither
/// goes on with it.
fn shown_in_main_deleted(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    delete_workspace(h, "alpha");
    h.settle("no workspace in the main window", |p| {
        p.active_workspace.is_none()
    });
    assert_eq!(windows_left(h), ["beta"]);
    keys_reach(h, "still beta", 2);
    h.focus_window(1);
    keys_reach(h, "still here", 1);
    h.record("the main window goes on in no workspace");
}

/// "Open here" in a further window brings the tabs a workspace has in the
/// main one.
fn from_the_main_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    windows_for(h, &["beta"]);
    h.card_menu("alpha", "Open here");
    keys_reach(h, "alpha's", 1);
    let p = h.probe();
    assert_eq!((p.sessions.len(), p.splits.len()), (2, 0), "it moved");
    h.record("alpha in the window of beta");
    h.focus_window(1);
    h.record("the main window, empty");
    h.key(CHORD, Key::N);
    h.settle("a terminal in it", |p| p.sessions.len() == 3);
    keys_reach(h, "new", 3);

    // Quit with the main window empty: its next splits are still its own.
    h.key(CHORD, Key::W);
    h.settle("empty again", |p| p.panes.len() == 2);
    h.restart();
    h.settle("both windows", |p| p.extra_windows.len() == 1);
    assert_eq!(h.probe().splits.len(), 0);
    h.focus_window(1);
    for sessions in [2, 3, 4] {
        h.key(CHORD, Key::N);
        h.key(CHORD, Key::Backslash);
        h.settle("a split", |p| p.splits.len() == sessions);
    }
    h.focus_window(2);
    h.record("the other window has its tabs still");
}

/// Splitting, moving and closing in one window leaves the other's splits as
/// they are, also after a restart.
fn splits_of_each_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.key(CHORD, Key::Backslash);
    h.settle("a split in the main window", |p| p.sessions.len() == 2);
    let main = h.probe().layout;
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("a terminal there", |p| p.sessions.len() == 3);
    h.key(CHORD, Key::Minus);
    h.settle("one below it", |p| p.sessions.len() == 4);
    assert_eq!(h.probe().layout, main);
    keys_reach(h, "last", 4);
    h.record("each its own");

    h.key(CHORD, Key::W);
    h.settle("one fewer there", |p| p.sessions.len() == 3);
    assert_eq!(h.probe().layout, main);
    keys_reach(h, "beta", 3);
    h.focus_window(1);
    keys_reach(h, "alpha", 2);

    h.restart();
    h.settle("both windows again", |p| p.extra_windows.len() == 1);
    assert_eq!(h.probe().layout, main);
    h.record("the main window again");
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
