//! Typing that goes on while the keyboard moves: in the frame after a switch
//! of tabs, in the very frame of the switch, as after a slow one, and with
//! arrows between the letters.

use egui::{Event, Key, Modifiers, PointerButton};

use super::same_frame::editing;
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("typed_right_after_a_switch", after_a_switch),
            ("typed_in_the_frame_of_a_switch", in_the_same_frame),
            ("typed_between_a_file_and_a_terminal", file_and_terminal),
            ("typed_between_two_files", between_files),
            ("typed_right_after_a_click", after_a_click),
            ("arrows_between_letters", arrows_between_letters),
            ("typed_ahead_in_a_second_window", in_a_second_window),
        ],
    )
}

pub(super) const LAST_TAB: (Modifiers, Key) = (Modifiers::CTRL, Key::Tab);

/// Gives the frame to come `text`, typed.
pub(super) fn text(h: &mut Harness, text: &str) {
    h.send(Event::Text(text.into()));
}

/// Presses the chord for the tab used last, and draws one frame.
pub(super) fn switch(h: &mut Harness) {
    h.keys_at_once(&[LAST_TAB]);
}

/// Two terminals in one split, the second in front.
pub(super) fn two_terminals(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("a second tab", |p| p.sessions.len() == 2);
    h.typed(1);
    h.typed(2);
}

/// The keyboard's focus is reported before what is typed.
fn after_a_switch(h: &mut Harness) {
    two_terminals(h);
    h.shell_prints(1, b"\x1b[?1004h");
    h.probe();
    switch(h);
    text(h, "one");
    h.keys_at_once(&[(Modifiers::NONE, Key::ArrowLeft)]);
    assert_eq!(h.typed(1), b"\x1b[Ione\x1b[D");
    switch(h);
    h.send(Event::Paste("two".into()));
    h.frame();
    assert_eq!(h.typed(2), b"two");
    assert_eq!(h.typed(1), b"\x1b[O");
    h.record("typed in both");
}

fn in_the_same_frame(h: &mut Harness) {
    two_terminals(h);
    text(h, "before");
    h.keys_at_once(&[LAST_TAB, (Modifiers::NONE, Key::ArrowUp)]);
    text(h, "after");
    h.frame();
    assert_eq!(h.typed(2), b"before");
    assert_eq!(h.typed(1), b"\x1b[Aafter");
    // There and back.
    h.keys_at_once(&[LAST_TAB, LAST_TAB, (Modifiers::NONE, Key::Escape)]);
    h.record("back where it began");
    assert_eq!(h.typed(1), b"\x1b");
    assert_eq!(h.typed(2), b"");
}

fn file_and_terminal(h: &mut Harness) {
    editing(h, "words.txt");
    h.typed(1);
    switch(h);
    text(h, "for the shell");
    h.keys_at_once(&[(Modifiers::NONE, Key::Tab)]);
    assert_eq!(h.typed(1), b"for the shell\t");
    switch(h);
    text(h, " and more");
    h.frame();
    h.settle("typed into the file", |p| p.shows("kept and more"));
    assert_eq!(h.typed(1), b"");
    // Tab types one there, and does not move the keyboard on.
    switch(h);
    switch(h);
    h.keys_at_once(&[(Modifiers::NONE, Key::Tab)]);
    text(h, "end");
    h.frame();
    h.record("all in the file");
    assert_eq!(h.typed(1), b"");
}

/// Two files side by side: neither gets what was typed for the other, also
/// where the one that was left is drawn first.
fn between_files(h: &mut Harness) {
    h.write_file("alpha/second.txt", "other\n");
    editing(h, "first.txt");
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("a second split", |p| p.sessions.len() == 2);
    let entry = h.in_panel("\u{2261} second.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("the second file", |p| p.shows("other"));
    // Each used once more, so that the chord leads from one to the other.
    for shown in ["kept", "other"] {
        let line = h.find_text(shown).right_center();
        h.click(line, PointerButton::Primary);
    }
    for typed in [" one", " two"] {
        switch(h);
        text(h, typed);
        h.frame();
    }
    h.settle("typed into both", |p| {
        p.shows("kept one") && p.shows("other two")
    });
    h.record("typed into both");
}

/// A window of its own reads its keys another way than the main one.
fn in_a_second_window(h: &mut Harness) {
    two_windows(h);
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("a second tab in it", |p| p.sessions.len() == 3);
    for session in 1..=3 {
        h.typed(session);
    }
    switch(h);
    text(h, "a");
    h.keys_at_once(&[(Modifiers::NONE, Key::ArrowLeft)]);
    assert_eq!(h.typed(2), b"a\x1b[D");
    text(h, "b");
    h.keys_at_once(&[LAST_TAB, (Modifiers::NONE, Key::ArrowUp)]);
    text(h, "c");
    h.frame();
    assert_eq!(h.typed(2), b"b");
    assert_eq!(h.typed(3), b"\x1b[Ac");
    assert_eq!(h.typed(1), b"");
    h.record("typed in both of its tabs");
}

/// A click on another split, and what is typed in the same frame.
fn after_a_click(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("a second split", |p| p.sessions.len() == 2);
    h.typed(1);
    h.typed(2);
    let first = h.probe().panes[0].rect.expect("it is on screen").center();
    h.move_to(first);
    h.send_button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    text(h, "where it was clicked");
    h.frame();
    h.record("the first split has the keyboard");
    assert_eq!(h.typed(1), b"where it was clicked");
    assert_eq!(h.typed(2), b"");
}

fn arrows_between_letters(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    text(h, "a");
    h.keys_at_once(&[(Modifiers::NONE, Key::ArrowLeft)]);
    assert_eq!(h.typed(1), b"a\x1b[D");
    text(h, "a");
    for (key, then) in [(Key::ArrowLeft, "b"), (Key::Tab, "c"), (Key::Escape, "d")] {
        h.send(Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        text(h, then);
    }
    h.frame();
    assert_eq!(h.typed(1), b"a\x1b[Db\tc\x1bd");
    h.record("typed in one frame");
}
