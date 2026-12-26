//! Two things done before one frame, as after a slow one: a tab closed in the
//! frame that types in it, saves it, chooses in it, goes to it or closes it
//! too, and a workspace deleted in the frame that goes to it or drags it out.

use egui::{Event, Key, Modifiers, PointerButton};

use super::drag::OUTSIDE;
use super::git_steps::{open_git, stopped_merge, DOUBLE_CLICK, PROBLEM_FILE};
use super::saving_more::{click_into_note_pane, NEW_FILE, SAVED_AFTER};
use super::tabs::{tab_cross, tabs, three_tabs};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("a_file_typed_into_as_its_tab_closes", typed_into_a_file),
            (
                "a_new_file_pasted_into_as_its_tab_closes",
                pasted_into_a_new_file,
            ),
            ("a_note_typed_into_as_its_pane_closes", typed_into_a_note),
            ("a_save_asked_as_its_tab_closes", saved_as_it_closes),
            ("enter_pressed_as_a_tab_closes", enter_as_it_closes),
            ("a_save_that_asks_as_its_tab_closes", asked_as_it_closes),
            ("a_conflict_settled_as_its_tab_closes", settled_as_it_closes),
            ("typing_as_a_click_closes_the_tab", clicked_away),
            (
                "a_conflict_clicked_as_the_last_tab_closes",
                clicked_as_the_last_closes,
            ),
            (
                "a_change_clicked_as_the_last_tab_closes",
                change_clicked_as_the_last_closes,
            ),
            (
                "a_numbered_tab_asked_for_as_it_closes",
                numbered_as_it_closes,
            ),
            (
                "a_tab_picked_as_another_window_closes_it",
                picked_as_it_closes,
            ),
            ("a_tab_closed_twice_at_once", closed_twice),
            (
                "a_split_closed_as_it_gets_the_keyboard",
                closed_as_it_gets_the_keyboard,
            ),
            (
                "a_window_gone_to_as_its_workspace_is_deleted",
                gone_to_as_it_is_deleted,
            ),
            (
                "a_workspace_dragged_out_as_another_window_deletes_it",
                dragged_out_as_it_is_deleted,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Closes the focused tab in the frame that brings whatever was sent.
fn close_at_once(h: &mut Harness) {
    h.keys_at_once(&[(CHORD, Key::W)]);
}

/// A click whose press and release are left for the next frame.
fn click_unseen(h: &mut Harness, at: egui::Pos2) {
    h.move_to(at);
    send_click(h);
}

/// The press and release of a click where the pointer is.
fn send_click(h: &mut Harness) {
    h.send_button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
}

/// Alpha with `name`, holding "kept", in an editor that has the keyboard.
fn editing(h: &mut Harness, name: &str) {
    h.write_file(&format!("alpha/{name}"), "kept\n");
    h.start_in_alpha();
    let entry = h.in_panel(&format!("\u{2261} {name}"));
    h.click(entry, PointerButton::Primary);
    h.settle("the file", |p| p.shows("kept"));
    let line = h.find_text("kept").right_center();
    h.click(line, PointerButton::Primary);
}

fn on_disk(h: &Harness, name: &str) -> String {
    std::fs::read_to_string(h.work().join("alpha").join(name)).expect("it is there")
}

fn asked(h: &mut Harness, typed: &str) {
    let p = h.probe();
    assert!(p.dialog("save changes"), "no question: {:?}", p.dialogs);
    assert_eq!(p.panes.len(), 2, "still open");
    assert!(p.shows(typed));
}

fn typed_into_a_file(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    close_at_once(h);
    asked(h, "kept and typed");
    h.record("asked, with the typed text there");
    h.click_text("Save");
    h.settle("closed", |p| p.panes.len() == 1);
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
}

fn pasted_into_a_new_file(h: &mut Harness) {
    h.start_in_alpha();
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.send(Event::Paste("pasted".into()));
    close_at_once(h);
    asked(h, "pasted");
    h.record("asked, with the pasted text there");
}

fn typed_into_a_note(h: &mut Harness) {
    h.data_file("notes/alpha.md", "from before");
    h.start_in_alpha();
    click_into_note_pane(h);
    h.send(Event::Text(" and typed".into()));
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed: a note saves itself");
    h.advance(SAVED_AFTER);
    h.probe();
    let kept = h.data_file_text("notes/alpha.md");
    assert_eq!(kept.as_deref(), Some("from before and typed"));
    h.record("the typed text is in the note");
}

fn saved_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    let p = h.probe();
    assert_eq!((p.panes.len(), p.dialogs.len()), (1, 0), "saved, so closed");
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
    h.record("saved and closed");
}

/// Enter was typed for the text: it is no answer to a question nobody had
/// seen.
fn enter_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text(" and typed".into()));
    h.keys_at_once(&[(CHORD, Key::W), (Modifiers::NONE, Key::Enter)]);
    asked(h, "kept and typed");
    assert_eq!(on_disk(h, "story.txt"), "kept\n", "not saved yet");
    h.record("asked, and not answered");
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().panes.len(), 1, "that one is an answer");
    assert!(on_disk(h, "story.txt").starts_with("kept and typed\n"));
}

/// The file was changed by another program: one question, and the tab closes
/// once it is answered.
fn asked_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.type_text(" and typed");
    h.write_file("alpha/story.txt", "changed elsewhere\n");
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    let p = h.probe();
    assert_eq!((p.panes.len(), p.dialogs.len()), (2, 1), "{:?}", p.dialogs);
    h.record("asked once");
    h.click_text("Replace File");
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h, "story.txt"), "kept and typed\n");
}

fn settled_as_it_closes(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "one\n")]);
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    for (branch, text) in [("feature", "of feature\n"), ("main", "of main\n")] {
        h.git("alpha", &["checkout", "-q", branch]);
        h.write_file("alpha/story.txt", text);
        h.git("alpha", &["commit", "-qam", branch]);
    }
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    let listed = h.in_panel("story.txt");
    h.click(listed, PointerButton::Primary);
    h.settle("the resolver", |p| p.shows("resolved"));
    let take = h.texts("Ours")[0].center();
    click_unseen(h, take);
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h, "story.txt"), "of main\n");
    h.record("the choice is in the file");
}

/// The \u{2716} on the split's bar, and the \u{d7} in the session list.
fn clicked_away(h: &mut Harness) {
    editing(h, "story.txt");
    let cross = h.texts("\u{2716}")[0].center();
    h.move_to(cross);
    h.send(Event::Text(" one".into()));
    send_click(h);
    h.frame();
    asked(h, "kept one");
    h.record("asked by a click on the bar");
    h.click_text("Cancel");

    let row = h.in_list("* story.txt");
    h.key(Modifiers::COMMAND, Key::S);
    h.settle("saved", |p| !p.panes[1].unsaved);
    let line = h.find_text("kept one").right_center();
    h.click(line, PointerButton::Primary);
    h.move_to(row);
    let cross = h.texts("\u{d7}");
    let cross = cross.iter().find(|c| (c.center().y - row.y).abs() < 8.0);
    let cross = cross.expect("the row's own").center();
    h.move_to(cross);
    h.send(Event::Text(" two".into()));
    send_click(h);
    h.frame();
    asked(h, "two");
    h.record("asked by a click in the list");
}

/// The click opens a conflict in no repository: the tab whose it was is gone.
fn clicked_as_the_last_closes(h: &mut Harness) {
    stopped_merge(h);
    let listed = h.in_panel(PROBLEM_FILE);
    click_unseen(h, listed);
    close_at_once(h);
    let p = h.probe();
    assert!(p.panes.is_empty(), "nothing opened: {:?}", p.panes);
    h.record("the last tab closed, no resolver");
}

/// A diff opens only once a second click can no longer come; by then the last
/// tab has closed, and there is no repository to open it from.
fn change_clicked_as_the_last_closes(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "once\n")]);
    h.write_file("alpha/story.txt", "twice\n");
    open_git(h);
    let listed = h.in_panel("story.txt");
    click_unseen(h, listed);
    close_at_once(h);
    h.advance(DOUBLE_CLICK);
    let p = h.probe();
    assert!(p.panes.is_empty(), "nothing opened: {:?}", p.panes);
    h.record("the last tab closed, no diff");
}

/// The tab asked for is gone by the time it is activated: for that frame the
/// focus names it.
fn numbered_as_it_closes(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::N);
    h.settle("two tabs", |p| p.sessions.len() == 2);
    h.press_shortcut(AppAction::SwitchToTab1);
    let p = h.probe();
    assert_eq!(p.focused_pane, Some(p.panes[0].id));
    h.shortcuts_at_once(&[AppAction::SwitchToTab1, AppAction::CloseCurrentPane]);
    h.settle("one tab", |p| p.sessions.len() == 1);
    h.type_text("on");
    assert_eq!(h.typed(2), b"on", "the focus is back on the tab left");
    h.record("the first tab closed");
}

/// Gamma's window shows the main window's tab (its own shell ended), and
/// closes it in the frame in which beta's switcher picks it: see
/// docs/restructure/bugs.md.
fn picked_as_it_closes(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let mine = h.name_of(1);
    h.rename_tab(&mine, "mine");
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    h.card_menu("gamma", "Open in new window");
    h.settle("a window for gamma", |p| p.extra_windows.len() == 2);
    h.focus_window(3);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.shell_exits(2);
    h.settle("its tab gone", |p| p.sessions.len() == 1);
    h.focus_window(2);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    let entry = h.in_dialog("mine");
    click_unseen(h, entry);
    h.press_in_window(3, CHORD, Key::W);
    h.frame();
    h.settle("a new terminal", |p| p.sessions.iter().any(|s| s.id == 3));
    h.record("gone to a tab just closed: the main window starts another");
}

/// The ✕ of the tab bar finds the tab that ⇧⌘W has closed gone, and closes no
/// other.
fn closed_twice(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    three_tabs(h);
    let cross = tab_cross(h, "three");
    click_unseen(h, cross);
    close_at_once(h);
    let left = (
        vec!["one".to_string(), "two".to_string()],
        "two".to_string(),
    );
    assert_eq!(tabs(h), left);
    h.record("one tab closed, not two");
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.record("and it is in Recently Closed once");
}

/// A program that asks to be told of the focus and of the mouse.
const TELL_ME: &[u8] = b"\x1b[?1004h\x1b[?1000h\x1b[?1003h\x1b[?1006h";

/// The split below gets the keyboard in one frame and is closed in the next,
/// before its program is told of the focus or of the pointer.
fn closed_as_it_gets_the_keyboard(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitVertical);
    h.settle("two splits", |p| p.splits.len() == 2);
    h.press_shortcut(AppAction::FocusGroupUp);
    h.shell_prints(1, TELL_ME);
    h.shell_prints(2, TELL_ME);
    let crosses = h.texts("\u{2716}").into_iter().map(|r| r.center());
    let closes_the_lower = crosses.max_by(|a, b| a.y.total_cmp(&b.y));
    let closes_the_lower = closes_the_lower.expect("one for each split");
    h.move_to(closes_the_lower);
    h.probe();
    h.typed(1);
    h.shortcuts_at_once(&[AppAction::FocusGroupDown]);
    h.send(Event::PointerMoved(closes_the_lower));
    send_click(h);
    h.frame();
    let p = h.probe();
    assert_eq!(p.splits.len(), 1);
    assert_eq!(p.focused_pane, Some(p.panes[0].id));
    assert_eq!(h.typed(1), b"\x1b[O\x1b[I", "the focus left and came back");
    h.record("the split below closed");
}

/// Beta and gamma each in a window of its own with a terminal in it, and
/// the main window in front.
fn two_more_windows(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    for (number, name) in [(2, "beta"), (3, "gamma")] {
        h.card_menu(name, "Open in new window");
        h.settle("its window", |p| p.extra_windows.len() == number - 1);
        h.focus_window(number);
        h.open_terminal();
        h.focus_window(1);
    }
}

/// Asks to delete the workspace `name`, and puts the keyboard on the button
/// that does it.
fn about_to_delete(h: &mut Harness, name: &str) {
    let gear = h.gear(name);
    h.click(gear, PointerButton::Primary);
    h.click_text("Delete");
    // The dialog's last button is Cancel, the one before it deletes.
    for _ in 0..2 {
        h.key(Modifiers::SHIFT, Key::Tab);
    }
}

/// Picks the first tab of the workspace that the switcher numbers `number`,
/// in the frame in which that workspace is deleted.
fn go_to_as_it_is_deleted(h: &mut Harness, name: &str, number: Key) {
    about_to_delete(h, name);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    h.key(Modifiers::NONE, number);
    h.keys_at_once(&[(Modifiers::NONE, Key::A), (Modifiers::NONE, Key::Space)]);
}

/// With beta's window gone, gamma's takes its place in the list of windows and
/// is given beta's tab: see docs/restructure/bugs.md. With no window left to
/// take gamma's place, nothing happens.
fn gone_to_as_it_is_deleted(h: &mut Harness) {
    two_more_windows(h);
    go_to_as_it_is_deleted(h, "beta", Key::Num2);
    let p = h.probe();
    assert_eq!(p.workspaces, ["alpha", "gamma"], "beta is deleted");
    assert_eq!(p.extra_windows, [("gamma".to_string(), Some(1))]);
    h.record("beta's tab in gamma's window");

    go_to_as_it_is_deleted(h, "gamma", Key::Num2);
    let p = h.probe();
    assert_eq!(p.workspaces, ["alpha"], "gamma is deleted");
    assert_eq!(p.extra_windows, []);
    assert_eq!(p.focused_pane, Some(0), "the main window keeps its tab");
    h.record("no window left to go to");
}

fn dragged_out_as_it_is_deleted(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    about_to_delete(h, "gamma");
    h.focus_window(1);
    let card = h.in_cards("gamma");
    h.drag_and_hold(card, OUTSIDE);
    h.press_in_window(2, Modifiers::NONE, Key::Space);
    h.button(PointerButton::Primary, false);
    let p = h.probe();
    assert_eq!(p.workspaces, ["alpha", "beta"], "gamma is deleted");
    assert_eq!(p.extra_windows.len(), 1, "and has no window");
    h.record("deleted, and no window opened for it");
}
