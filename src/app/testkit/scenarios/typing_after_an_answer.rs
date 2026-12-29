//! One frame, as a slow one, brings the key that answers a picker or a box
//! and what is typed for what comes next.

use egui::{Key, Modifiers, PointerButton};

use super::same_frame::send_click;
use super::typing_ahead::two_terminals;
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("typed_after_a_command_was_picked", after_a_command),
            (
                "a_tab_clicked_after_a_command_closed_one",
                clicked_after_a_command,
            ),
            ("typed_after_the_slash_of_a_search", after_a_slash),
            ("typed_after_a_new_name", after_a_new_name),
            ("typed_after_a_picker_was_closed", after_escape),
            (
                "typed_after_a_restored_tab_was_picked",
                after_a_restored_tab,
            ),
            ("typed_as_the_window_was_minimized", as_it_was_minimized),
            (
                "typed_elsewhere_as_the_window_was_minimized",
                elsewhere_as_it_was_minimized,
            ),
            (
                "minimized_with_a_find_bar_open",
                beside_a_find_bar_as_it_was_minimized,
            ),
            ("minimized_as_the_preview_was_left", as_the_preview_was_left),
            (
                "minimized_as_the_notes_were_folded",
                as_the_notes_were_folded,
            ),
        ],
    )
}

const ENTER: (Modifiers, Key) = (Modifiers::NONE, Key::Enter);
const ESCAPE: (Modifiers, Key) = (Modifiers::NONE, Key::Escape);

/// Types `text`, each key with its character, as a keyboard does. The frame
/// is left to come.
fn keys(h: &mut Harness, text: &str) {
    for char in text.chars() {
        let key = h.press_char(char).expect("a key");
        h.release(key);
    }
}

/// The side panel's notes have the keyboard, the terminal is in front.
fn in_the_notes(h: &mut Harness) {
    h.click_text("Notes for this");
    h.type_text("my ");
}

fn after_a_command(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("new terminal");
    h.send_keys(&[ENTER]);
    keys(h, "ls");
    h.frame();
    h.settle("a second tab", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(2), b"ls");
    h.wipe_early_echo(2);
    h.record("typed into the new one");
    assert_eq!(h.typed(1), b"");
}

/// The tab in front closes, and the click on another counts: it was lost.
fn clicked_after_a_command(h: &mut Harness) {
    two_terminals(h);
    h.open_terminal();
    let first = h.name_of(1);
    let one = h.in_list(&first);
    h.rename_row(one, "one");
    let one = h.in_list("one");
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("Close current pane");
    h.move_to(one);
    h.send_keys(&[ENTER]);
    send_click(h);
    h.frame();
    h.settle("two tabs", |p| p.sessions.len() == 2);
    let p = h.probe();
    let left: Vec<_> = p.sessions.iter().map(|session| session.id).collect();
    assert_eq!(left, [1, 2], "the one in front closed");
    let front = p.focused_pane.and_then(|id| p.pane(id)?.session);
    assert_eq!(front, Some(1), "the click was not lost");
    h.record("the one clicked in front");
}

fn after_a_slash(h: &mut Harness) {
    two_terminals(h);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    keys(h, "/zs");
    h.frame();
    h.record("looked for");
    assert!(h.probe().shows("zs"), "lost");
}

fn after_a_new_name(h: &mut Harness) {
    two_terminals(h);
    let current = h.probe().panes[1].label.clone();
    let row = h.in_list(&current);
    h.click(row, PointerButton::Secondary);
    h.click_text("Rename");
    h.type_text("mine");
    h.send_keys(&[ENTER, ENTER]);
    keys(h, "ls");
    h.frame();
    h.record("renamed, and typed into it");
    assert_eq!(h.typed(2), b"\rls");
}

fn after_escape(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    in_the_notes(h);
    h.press_shortcut(AppAction::CommandPalette);
    h.send_keys(&[ESCAPE]);
    keys(h, "plan");
    h.frame();
    h.record("back in the notes");
    assert!(h.probe().shows("my plan"), "not all of it");
    assert_eq!(h.typed(1), b"");
}

/// Its shell starts once the switcher showed it.
fn after_a_restored_tab(h: &mut Harness) {
    two_terminals(h);
    h.restart();
    h.settle("one shell started", |p| p.sessions.len() == 1);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    keys(h, "1als");
    h.frame();
    h.settle("the other one too", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(2), b"ls");
    h.wipe_early_echo(2);
    h.record("typed into it");
    assert_eq!(h.typed(1), b"");
}

/// Minimizes the window before a frame has read what was sent.
fn away_and_back(h: &mut Harness) {
    h.minimize_now(true);
    for _ in 0..4 {
        h.frame();
    }
    h.minimize_now(false);
    h.frame();
}

/// egui goes on with a minimized window while another one is on screen.
fn as_it_was_minimized(h: &mut Harness) {
    two_windows(h);
    h.typed(2);
    h.focus_window(1);
    h.typed(1);
    keys(h, "a");
    h.send_shortcut(AppAction::ToggleLeftSidebar);
    keys(h, "b");
    away_and_back(h);
    h.record("back, with all of it typed");
    assert_eq!(h.typed(1), b"ab");
    assert_eq!(h.typed(2), b"");
}

/// What waited for the notes, or a picker, never runs in the terminal in
/// front.
fn elsewhere_as_it_was_minimized(h: &mut Harness) {
    two_windows(h);
    h.typed(2);
    h.focus_window(1);
    h.typed(1);
    in_the_notes(h);
    keys(h, "clean");
    h.send_keys(&[ENTER]);
    away_and_back(h);
    h.record("in the notes");
    assert!(h.probe().shows("my clean"), "not in the notes");
    h.press_shortcut(AppAction::CommandPalette);
    keys(h, "zs");
    away_and_back(h);
    h.record("in the command palette");
    assert!(h.probe().shows(">zs"), "not looked for");
    assert_eq!(h.typed(1), b"");
}

/// The find bar takes the keyboard as it opens, not as its window is back.
fn beside_a_find_bar_as_it_was_minimized(h: &mut Harness) {
    two_windows(h);
    h.focus_window(1);
    h.press_shortcut(AppAction::SearchTerminal);
    in_the_notes(h);
    keys(h, "plan");
    away_and_back(h);
    h.record("in the notes");
    assert!(h.probe().shows("my plan"), "not in the notes");
}

/// The notes had the keyboard last, and are gone as the window is back.
fn as_the_notes_were_folded(h: &mut Harness) {
    two_windows(h);
    h.focus_window(1);
    h.typed(1);
    in_the_notes(h);
    h.send_shortcut(AppAction::ToggleNotes);
    keys(h, "ls");
    h.frame();
    away_and_back(h);
    h.record("in the terminal");
    assert_eq!(h.typed(1), b"ls");
}

/// The chord gives the keyboard to the notes' box, which is drawn from the
/// next frame on.
fn as_the_preview_was_left(h: &mut Harness) {
    two_windows(h);
    h.focus_window(1);
    h.typed(1);
    in_the_notes(h);
    h.press_shortcut(AppAction::ToggleMarkdownPreview);
    h.send_shortcut(AppAction::ToggleMarkdownPreview);
    keys(h, "plan");
    h.send_keys(&[ENTER]);
    h.frame();
    away_and_back(h);
    h.record("in the notes");
    assert_eq!(h.typed(1), b"", "run by the shell");
    assert!(
        h.probe().shows("my plan") || h.probe().shows("planmy"),
        "not in the notes"
    );
}
