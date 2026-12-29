//! One frame, as a slow one, brings typing and a shortcut that moves the
//! keyboard: what was typed before it goes where the keyboard was, what was
//! typed after it where the keyboard is then.

use egui::{Event, Key, Modifiers, PointerButton};

use super::git_steps::open_diff;
use super::same_frame::editing;
use super::typing_ahead::{switch, text, two_terminals, LAST_TAB};
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("a_key_held_down_among_others", held_down),
            ("typed_after_the_tab_was_closed", after_a_close),
            ("typed_around_a_new_terminal", around_a_new_terminal),
            ("typed_around_a_new_file", around_a_new_file),
            ("a_terminal_opened_after_a_new_file", file_then_terminal),
            ("typed_after_a_search_was_opened", into_what_opened),
            ("typed_as_a_file_is_left", as_a_file_is_left),
            ("typed_after_a_tab_without_a_box", from_a_diff),
            ("typed_as_the_tab_moves_to_a_split", as_the_tab_moves),
            (
                "switched_twice_in_a_second_window",
                twice_in_a_second_window,
            ),
            ("enter_after_an_unsaved_tab_was_closed", enter_after_a_close),
            ("typed_as_the_window_was_hidden", as_it_was_hidden),
        ],
    )
}

const BACKSPACE: (Modifiers, Key) = (Modifiers::NONE, Key::Backspace);
const LEFT: (Modifiers, Key) = (Modifiers::NONE, Key::ArrowLeft);

/// Backspace stays down and sends itself again, before an arrow and before a
/// switch.
fn held_down(h: &mut Harness) {
    two_terminals(h);
    let held = h.press_down_now(BACKSPACE.0, BACKSPACE.1);
    h.repeat_key(BACKSPACE.1);
    h.send_keys(&[LEFT]);
    h.frame();
    assert_eq!(h.typed(2), b"\x7f\x7f\x1b[D");
    h.repeat_key(BACKSPACE.1);
    h.send_keys(&[LAST_TAB]);
    h.release_key(held, BACKSPACE.1);
    h.record("the other tab, which got none of them");
    assert_eq!(h.typed(2), b"\x7f");
    assert_eq!(h.typed(1), b"");
}

fn after_a_close(h: &mut Harness) {
    two_terminals(h);
    text(h, "before");
    h.send_shortcut(AppAction::CloseCurrentPane);
    text(h, "after");
    h.frame();
    h.record("one tab left");
    assert_eq!(h.typed(1), b"after");
}

fn around_a_new_terminal(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    text(h, "old");
    h.send_shortcut(AppAction::NewTerminalTab);
    text(h, "new");
    h.frame();
    h.settle("a second tab", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(2), b"new");
    h.wipe_early_echo(2);
    h.record("both");
    assert_eq!(h.typed(1), b"old");
}

/// The one opened last is in front, and has what is typed next.
fn file_then_terminal(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    h.send_shortcut(AppAction::NewFile);
    h.send_shortcut(AppAction::NewTerminalTab);
    text(h, "ls");
    h.frame();
    h.settle("a file and a terminal", |p| p.panes.len() == 3);
    assert_eq!(h.typed(2), b"ls");
    h.wipe_early_echo(2);
    h.record("the terminal in front");
}

fn around_a_new_file(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    text(h, "old");
    h.send_shortcut(AppAction::NewFile);
    text(h, "in the file");
    h.frame();
    h.settle("a new file", |p| p.panes.len() == 2);
    h.record("the file");
    assert!(h.probe().shows("in the file"));
    assert_eq!(h.typed(1), b"old");
}

/// The switcher's box is there once a slash asked for it.
fn into_what_opened(h: &mut Harness) {
    two_terminals(h);
    for (opens, first, more) in [
        (AppAction::OpenQuickSwitcher, '/', "zs"),
        (AppAction::CommandPalette, 'z', "s"),
        (AppAction::SearchTerminal, 'z', "s"),
        (AppAction::FocusSessionSearch, 'z', "s"),
    ] {
        h.send_shortcut(opens);
        let key = h.press_char(first).expect("a key");
        h.frame();
        h.release(key);
        h.type_text(more);
        h.settle("typed into its box", |p| p.shows("zs"));
        h.record("looked for");
        while h.probe().shows("zs") || !h.probe().dialogs.is_empty() {
            h.escape();
        }
    }
    assert_eq!(h.typed(2), b"");
    assert_eq!(h.typed(1), b"");
}

fn as_a_file_is_left(h: &mut Harness) {
    editing(h, "words.txt");
    h.typed(1);
    text(h, " and more");
    h.send_keys(&[LAST_TAB]);
    text(h, "for the shell");
    h.frame();
    assert_eq!(h.typed(1), b"for the shell");
    switch(h);
    h.record("the rest in the file");
    assert!(h.probe().shows("kept and more"));
}

/// A diff has no use for the keyboard, so nobody has it when a file comes to
/// the front.
fn from_a_diff(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "one\n")]);
    h.write_file("alpha/story.txt", "two\n");
    editing(h, "words.txt");
    h.typed(1);
    let git_tab = h.in_panel_starting("Git Diff");
    h.click(git_tab, PointerButton::Primary);
    open_diff(h, "story.txt");
    switch(h);
    text(h, " more");
    h.frame();
    h.settle("typed into the file", |p| p.shows("kept more"));
    switch(h);
    h.send_keys(&[LAST_TAB]);
    text(h, " still");
    h.frame();
    h.settle("typed into it again", |p| p.shows("kept more still"));
    // Escape takes the keyboard from the box that is left.
    switch(h);
    switch(h);
    h.send_keys(&[(Modifiers::NONE, Key::Escape)]);
    text(h, "!");
    h.frame();
    h.record("all in the file");
    assert!(h.probe().shows("kept more still!"));
    assert_eq!(h.typed(1), b"");
}

fn as_the_tab_moves(h: &mut Harness) {
    two_terminals(h);
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("a second split", |p| p.sessions.len() == 3);
    for session in 1..=3 {
        h.typed(session);
    }
    h.send_shortcut(AppAction::MoveTabToPrevGroup);
    text(h, "a");
    h.frame();
    text(h, "b");
    h.send_keys(&[LEFT]);
    h.frame();
    h.record("in one split again");
    assert_eq!(h.typed(3), b"ab\x1b[D");
}

fn twice_in_a_second_window(h: &mut Harness) {
    two_windows(h);
    let front = |h: &mut Harness| h.probe().extra_windows[0].1;
    let terminal = front(h);
    h.press_shortcut(AppAction::NewFile);
    let first = front(h);
    h.press_shortcut(AppAction::NewFile);
    let second = front(h);
    assert!(terminal != first && first != second, "three tabs");
    switch(h);
    switch(h);
    h.record("back in the last one");
    assert_eq!(front(h), second);
}

/// Pressed before the question was on screen, it is no answer to it, also
/// where a click asked.
fn enter_after_a_close(h: &mut Harness) {
    editing(h, "story.txt");
    h.type_text(" typed");
    let name = h.probe().panes[1].label.clone();
    let row = h.in_list(&name);
    h.move_to(row);
    h.send_button(PointerButton::Middle, true);
    h.send_button(PointerButton::Middle, false);
    h.send(Event::Text("x".into()));
    h.send_keys(&[(Modifiers::NONE, Key::Enter)]);
    h.frame();
    h.record("asked, and not answered");
    let p = h.probe();
    assert!(p.dialog("save changes"), "no question: {:?}", p.dialogs);
    assert_eq!(p.panes.len(), 2, "still open");
    h.enter();
    assert_eq!(h.probe().panes.len(), 1, "that one is an answer");
}

/// The window is covered before a frame has read any of it.
fn as_it_was_hidden(h: &mut Harness) {
    two_terminals(h);
    text(h, "old");
    h.send_keys(&[LEFT]);
    text(h, "er");
    h.send_keys(&[LAST_TAB]);
    text(h, "new");
    for _ in 0..4 {
        h.hidden_frame();
    }
    h.frame();
    h.record("the other tab");
    assert_eq!(h.typed(2), b"old\x1b[Der");
    assert_eq!(h.typed(1), b"new");
}
