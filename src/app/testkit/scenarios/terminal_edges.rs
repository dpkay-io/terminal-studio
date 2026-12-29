//! What a terminal does with input that arrives at an awkward moment: a drag
//! whose terminal goes out of sight or ends, a composition left behind, a key
//! the clipboard stands for, and several things in one frame.

use egui::{pos2, vec2, Event, Key, Modifiers, MouseWheelUnit, PointerButton};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("the_keys_cut_stands_for", cut_keys),
            ("copying_from_the_menu", menu_copy),
            (
                "the_menu_over_a_tab_without_a_terminal",
                menu_without_a_terminal,
            ),
            ("mouse_reports_in_utf8", utf8_reports),
            ("composing_left_behind", composition_left_behind),
            (
                "drags_that_lose_their_terminal",
                drags_that_lose_their_terminal,
            ),
            ("presses_on_a_panel_edge", presses_on_an_edge),
            ("a_wrapped_link_above_the_view", link_above_the_view),
            ("several_events_in_one_frame", one_frame),
            ("the_focus_moved_within_a_frame", focus_moved_in_a_frame),
        ],
    )
}

fn new_terminal(h: &mut Harness) {
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("a second tab", |p| p.sessions.len() == 2);
}

/// Ctrl+X, and Shift+Delete where the system calls that Cut too. A Mac's ⌘X
/// means nothing to a terminal.
fn cut_keys(h: &mut Harness) {
    h.start_in_alpha();
    h.type_text("a");
    h.typed(1);
    for modifiers in [Modifiers::CTRL, Modifiers::SHIFT] {
        h.hold(modifiers);
        h.send(Event::Cut);
        h.frame();
        h.hold(Modifiers::NONE);
    }
    let expected: &[u8] = if cfg!(target_os = "macos") {
        b""
    } else {
        b"\x18\x1b[3~"
    };
    assert_eq!(h.typed(1), expected);
    h.record("cut");
}

fn menu_copy(h: &mut Harness) {
    h.start_showing("alpha beta gamma\r\n");
    h.copy("as it was");
    let word = h.at_char("alpha beta gamma", 7);
    h.double_click(word);
    h.click(word, PointerButton::Secondary);
    h.click_text("Copy");
    assert_eq!(h.clipboard(), "beta");
    h.record("copied from the menu, nothing selected after");
}

/// The menu stays up while a chord puts a tab without a terminal in front:
/// what is then picked in it has no terminal to act on.
fn menu_without_a_terminal(h: &mut Harness) {
    h.start_showing("some words\r\n");
    let word = h.at_char("some words", 2);
    h.click(word, PointerButton::Secondary);
    h.press_shortcut(AppAction::NewFile);
    h.settle("a new file in front", |p| p.panes.len() == 2);
    h.copy("kept");
    h.record("the menu over the new file");
    h.click_text("Paste");
    assert_eq!(h.typed(1), b"");
    h.record("nothing was pasted");
}

/// Past column 95 a number of the old form takes two bytes (`?1005h`). Those
/// up to column 127 are control characters, which the Windows console keeps
/// from the program; so further right, in a window wide enough.
fn utf8_reports(h: &mut Harness) {
    const PAST_CONTROL_CHARACTERS: usize = 128;
    h.start_showing("\x1b[?1000h\x1b[?1005h");
    h.tile_window(vec2(1800.0, 800.0));
    let p = h.probe();
    let area = p.panes[0].rect.expect("one window");
    let cols = p.sessions[0].size.0;
    assert!(cols > PAST_CONTROL_CHARACTERS + 10, "wide enough: {cols}");
    h.click(pos2(area.right() - 40.0, 38.0), PointerButton::Primary);
    let sent = h.typed(1);
    let text = String::from_utf8(sent).expect("UTF-8");
    let column = text.chars().nth(4).expect("a column");
    assert!(column >= '\u{a0}', "{text:?}");
    h.record("reported in UTF-8");
}

/// The text being composed belongs to the terminal it was begun in.
fn composition_left_behind(h: &mut Harness) {
    h.start_in_alpha();
    h.composing("にほ");
    h.record("composing in the first tab");
    new_terminal(h);
    assert!(!h.is_composing(), "given up with the keyboard");
    assert_eq!(h.typed(1), b"");
    assert_eq!(h.typed(2), b"");
    h.record("another tab has the keyboard");
    h.press_shortcut(AppAction::SwitchToLastSession);
    h.record("back, nothing left of it");
}

fn numbered(lines: u32) -> String {
    (1..=lines).map(|n| format!("old {n}\r\n")).collect()
}

fn copy(h: &mut Harness) -> String {
    h.key(Modifiers::COMMAND, Key::C);
    h.clipboard()
}

fn drags_that_lose_their_terminal(h: &mut Harness) {
    h.start_showing(&numbered(100));
    let from = h.at_char("old 90", 2);
    let to = h.at_char("old 95", 4);

    // The pointer leaves the window with the button still down.
    h.drag_and_hold(from, to);
    h.send(Event::PointerGone);
    h.frame();
    h.record("the pointer gone, the selection stays");
    h.move_to(to);
    h.button(PointerButton::Primary, false);
    assert!(copy(h).starts_with("d 90\n"));

    // Another tab comes in front while the button is down.
    new_terminal(h);
    h.press_shortcut(AppAction::SwitchToLastSession);
    h.drag_and_hold(from, to);
    h.press_shortcut(AppAction::SwitchToLastSession);
    h.move_to(to + egui::vec2(20.0, 20.0));
    h.record("dragging on over another tab");
    h.button(PointerButton::Primary, false);
    h.press_shortcut(AppAction::SwitchToLastSession);
    assert!(copy(h).starts_with("d 90\n"));

    // Its shell ends in the middle of the drag.
    h.drag_and_hold(from, to);
    h.shell_exits(1);
    h.settle("its tab closed", |p| p.panes.len() == 1);
    h.move_to(to + egui::vec2(20.0, 20.0));
    h.button(PointerButton::Primary, false);
    h.copy("kept");
    h.record("the shell ended during a drag");
}

/// In the terminal's first column, and near enough to the panel to take hold
/// of its edge.
fn at_the_panel_edge(h: &mut Harness) -> egui::Pos2 {
    let area = h.probe().panes[0].rect.expect("one window");
    pos2(area.left() + 4.5, area.top() + 60.0)
}

/// A press where the terminal meets the side panel takes hold of the panel's
/// edge too: the drag is the panel's, and neither selects nor is reported as
/// movement.
fn presses_on_an_edge(h: &mut Harness) {
    h.start_showing(&numbered(10));
    let edge = at_the_panel_edge(h);
    let inward = edge + egui::vec2(60.0, 30.0);
    h.drag(edge, inward);
    h.record("the panel widened, nothing selected");
    h.copy("kept");
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "kept");
    h.typed(1);

    h.shell_prints(1, b"\x1b[?1002h\x1b[?1006h");
    let edge = at_the_panel_edge(h);
    h.drag(edge, edge + egui::vec2(60.0, 30.0));
    let sent = String::from_utf8(h.typed(1)).expect("text");
    assert!(!sent.contains("\x1b[<32;"), "no movement: {sent:?}");
    h.record("the panel widened under a program that asks for drags");

    // Taken by the edge alone, outside the terminal's cells, and pulled far
    // into them: the program hears nothing of where the pointer goes.
    h.shell_prints(1, b"\x1b[?1003h");
    let area = h.probe().panes[0].rect.expect("one window");
    let edge = pos2(area.left() + 1.0, area.top() + 60.0);
    h.drag(edge, pos2(area.right() - 100.0, edge.y));
    assert_eq!(h.typed(1), b"");
    h.record("the panel at its widest, nothing reported");

    // Nor of the wheel while the edge is held.
    let area = h.probe().panes[0].rect.expect("one window");
    let edge = pos2(area.left() + 1.0, area.top() + 60.0);
    let inside = pos2(area.right() - 40.0, edge.y);
    h.drag_and_hold(edge, inside);
    h.scroll(inside, egui::vec2(0.0, 3.0), MouseWheelUnit::Line);
    assert_eq!(h.typed(1), b"");
    h.button(PointerButton::Primary, false);
    h.record("the wheel turned during a panel drag");

    // With no program taking the mouse the press on the edge begins a
    // selection, which the frame of the first move gives up to the panel. A
    // wheel turn in that very frame still scrolls: whether a widget drags was
    // asked before.
    h.shell_prints(1, b"\x1b[?1003l\x1b[?1002l\x1b[?1006l");
    h.shell_prints(1, numbered(100).as_bytes());
    let edge = at_the_panel_edge(h);
    let area = h.probe().panes[0].rect.expect("one window");
    let inside = pos2(area.right() - 40.0, edge.y);
    h.move_to(edge);
    h.button(PointerButton::Primary, true);
    h.send(Event::PointerMoved(inside));
    h.send(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 3.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    h.frame();
    assert!(h.probe().sessions[0].scrolled_back > 0);
    h.move_to(inside);
    h.button(PointerButton::Primary, false);
    h.record("scrolled in the frame the panel took the drag");
}

/// The underline of a link whose first row is scrolled out of view.
fn link_above_the_view(h: &mut Harness) {
    h.setting("scroll_lines", 1);
    h.start_in_alpha();
    let cols = h.probe().sessions[0].size.0;
    let url = format!("https://example.com/{}/page", "y".repeat(cols));
    let second = url.split_at(cols).1.to_owned();
    h.show(1, &format!("{url}\r\n{}", numbered(60)));
    let at = h.at_char("old 60", 2);
    // Up to where the first row of the link is just out of view.
    let history = h.probe().sessions[0].history;
    for _ in 0..history - 1 {
        h.scroll(at, egui::vec2(0.0, 1.0), MouseWheelUnit::Line);
    }
    h.hold(Modifiers::COMMAND);
    let end = h.at_char(&second, 3);
    h.move_to(end);
    h.record("underlined in the row in view");
    h.click(end, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    assert_eq!(h.asked(), [format!("open {url}")]);
}

/// What one frame brings is acted on in the order the frame has: the focus
/// report first, then the events. A chord that switches tabs takes effect once
/// they are read, and a menu opened by one of them does not silence the rest.
fn one_frame(h: &mut Harness) {
    h.start_in_alpha();
    h.shell_prints(1, b"\x1b[?1004h");
    h.probe();
    new_terminal(h);
    h.typed(1);

    // Back to the first terminal. The chord's frame puts it in front, and in
    // the one after it the keyboard is still on the way there (bugs.md): the
    // next brings the report and then what is typed.
    let held = h.press_down_now(Modifiers::CTRL, Key::Tab);
    h.frame();
    h.send(Event::Text("after".into()));
    h.frame();
    h.release_key(held, Key::Tab);
    assert_eq!(h.typed(1), b"\x1b[Iafter");

    // A chord and text in one frame: the text goes where the chord was
    // pressed.
    h.send(Event::Key {
        key: Key::Tab,
        physical_key: Some(Key::Tab),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    });
    h.send(Event::Text("same frame".into()));
    h.frame();
    assert_eq!(h.typed(1), b"same frame\x1b[O");
    assert_eq!(h.typed(2), b"");

    // A right press opens the menu; what the same frame types still arrives.
    let shown = h.probe().panes.iter().find_map(|pane| pane.rect);
    h.move_to(shown.expect("one of the two is on screen").center());
    h.send_button(PointerButton::Secondary, true);
    h.send(Event::Text("with the press".into()));
    h.frame();
    assert_eq!(h.typed(2), b"with the press");
    h.button(PointerButton::Secondary, false);
    h.record("the menu is open");
}

/// The focused terminal is read once per frame: Alt and an arrow move the
/// focus to the other split at once, and what the same frame holds still goes
/// to the terminal left behind.
fn focus_moved_in_a_frame(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("a second split", |p| p.sessions.len() == 2);
    h.typed(1);
    h.typed(2);
    h.keys_at_once(&[
        (Modifiers::ALT, Key::ArrowLeft),
        (Modifiers::NONE, Key::Escape),
    ]);
    assert_eq!(h.typed(2), b"\x1b");
    assert_eq!(h.typed(1), b"");
    h.record("the focus on the left, the Escape typed on the right");
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.typed(1), b"\x1b");
}
