//! What a program in a terminal asks of the app besides drawing text, the
//! reports of a mouse that moves with a button held, and colours and cursors.

use std::time::Duration;

use egui::{vec2, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("what_programs_ask_for", what_programs_ask_for),
            ("moves_with_a_button_held", moves_with_a_button_held),
            ("colours_and_a_beam", colours_and_a_beam),
            ("keys_before_the_shell_runs", keys_before_the_shell_runs),
        ],
    )
}

/// Longer than a command takes to be worth a mark on its tab.
const LONG_COMMAND: Duration = Duration::from_secs(6);

fn what_programs_ask_for(h: &mut Harness) {
    h.start_in_alpha();
    // Asks to be told when it gets or loses the keyboard.
    h.shell_prints(1, b"\x1b[?1004h");
    h.probe();
    h.typed(1);
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("a second tab", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(1), b"\x1b[O", "it lost the keyboard");
    let first = h.name_of(1);
    let row = h.in_list(&first);
    h.click(row, PointerButton::Primary);
    assert_eq!(h.typed(1), b"\x1b[I", "and has it again");

    // "hello", through OSC 52.
    h.shell_prints(1, b"\x1b]52;c;aGVsbG8=\x07");
    assert_eq!(h.clipboard(), "hello");
    h.record("a program put text on the clipboard");

    h.shell_prints(1, b"\x07");
    h.wait_for("the bell", |_| true);
    h.record_frame("the bell flashes the pane");

    // A command that runs for long in a tab that is left should be marked
    // once done. After a shell's first prompt it never is: see
    // docs/restructure/bugs.md.
    h.shell_prints(1, b"building\r\n");
    let second = h.last_in_list(&first);
    h.click(second, PointerButton::Primary);
    assert_eq!(
        h.probe().focused_pane,
        Some(1),
        "the second tab is in front"
    );
    h.advance(LONG_COMMAND);
    let folder = h.work().join("alpha");
    h.change_folder(1, &folder);
    h.record("a long command ended in the tab behind, unmarked");

    // Zoom pane does nothing: see docs/restructure/bugs.md.
    h.press_shortcut(AppAction::ZoomPane);
    h.record("asked to zoom, nothing changes");
    h.press_shortcut(AppAction::ZoomPane);
}

const LINE: &str = "report every move over this line";

/// What a program is told while the pointer moves, in the form without SGR.
fn moves_with_a_button_held(h: &mut Harness) {
    let history: String = (1..=60).map(|n| format!("old {n}\r\n")).collect();
    h.start_showing(&format!("{history}{LINE}\r\n"));
    let at = h.at_char(LINE, 3);
    let near = at + vec2(3.0, 0.0);
    // Scrolling less than a line does nothing, without a program and with.
    h.scroll(at, vec2(0.0, 3.0), MouseWheelUnit::Point);
    assert_eq!(h.probe().sessions[0].scrolled_back, 0);
    h.shell_prints(1, b"\x1b[?1002h");
    h.scroll(at, vec2(0.0, -3.0), MouseWheelUnit::Point);
    assert_eq!(h.typed(1), b"");

    h.move_to(at);
    h.move_to(near);
    assert_eq!(h.typed(1), b"", "no button, and only drags are asked for");

    for (button, held) in [(PointerButton::Middle, 1u8), (PointerButton::Secondary, 2)] {
        h.move_to(at);
        // Without waiting: a button held for long counts as a drag, and then
        // nothing is reported (docs/restructure/bugs.md).
        h.button(button, true);
        h.move_to(near);
        let sent = h.typed(1);
        // The press, then the move: ESC [ M, 32 + the button held + 32.
        assert_eq!(sent.get(6..10), Some(&[0x1b, b'[', b'M', 64 + held][..]));
        h.button(button, false);
        h.typed(1);
    }
    h.click(at, PointerButton::Extra1);
    assert_eq!(h.typed(1), b"", "a fourth button is nobody's");
    h.record("reports of held buttons");

    // Nothing is selected by a double click on an empty cell.
    h.shell_prints(1, b"\x1b[?1002l\x1b[H\x1b[2J\x1b[3Jalone\r\n");
    h.copy("kept");
    let word = h.find_text("alone");
    h.double_click(Pos2::new(word.max.x + 100.0, word.center().y));
    h.key(Modifiers::COMMAND, egui::Key::C);
    assert_eq!(h.clipboard(), "kept");
}

const RULER: &str = "0123456789";
const WIDE: &str = "\u{6f22}\u{5b57}";

/// Bold and dim colours, the 256 and the 24-bit ones, a beam for a cursor,
/// and a selection that begins and ends inside wide characters.
fn colours_and_a_beam(h: &mut Harness) {
    h.setting("cursor_style", "Beam");
    let mut text = String::new();
    for colour in 0..8 {
        text.push_str(&format!("\x1b[1;3{colour}mbold{colour} "));
    }
    text.push_str("\x1b[0m\r\n\x1b[2;31mdim\x1b[0m \x1b[38;5;202msix cube\x1b[0m ");
    text.push_str("\x1b[38;5;244mgrey\x1b[0m \x1b[48;2;10;90;200mtrue colour\x1b[0m ");
    text.push_str("\x1b[2mfaint\x1b[0m \x1b[7mreversed\x1b[0m\r\n");
    h.start_showing(&format!("{text}{RULER}\r\n{WIDE}\r\n"));
    h.record("colours and a beam cursor");

    let ruler = h.find_text(RULER);
    let cell = ruler.width() / RULER.len() as f32;
    let row = ruler.center().y + ruler.height();
    let inside = |column: f32| Pos2::new(ruler.min.x + cell * column, row);
    h.drag(inside(1.5), inside(2.3));
    h.record("both wide characters shown as selected");
    h.key(Modifiers::COMMAND, egui::Key::C);
    // What is lit up and what is copied differ: see the row on wide characters
    // in docs/restructure/bugs.md.
    assert_eq!(h.clipboard(), "\u{5b57}");
    let first = inside(0.3);
    h.click(inside(8.0), PointerButton::Primary);
    h.double_click(first);
    h.key(Modifiers::COMMAND, egui::Key::C);
    // A wide character's second cell is a blank, so the word ends there: see
    // the row on a double click on Chinese or Japanese text in
    // docs/restructure/bugs.md.
    assert_eq!(h.clipboard(), "\u{6f22}");
}

const EARLY: &str = "typed early";

/// Keys typed into a new terminal before its shell has started all reach it.
/// The screen is not recorded then: until the shell takes over, the terminal
/// echoes by itself, and how much hangs on how fast the shell starts.
fn keys_before_the_shell_runs(h: &mut Harness) {
    h.start_in_alpha();
    h.key_now(Modifiers::COMMAND | Modifiers::SHIFT, egui::Key::N);
    for key in EARLY.chars() {
        h.type_now(key);
    }
    h.wait_for_shell(2);
    assert_eq!(h.typed(2), EARLY.as_bytes());
    // Whatever was echoed is wiped before the screen is looked at.
    h.shell_prints(2, b"\x1b[H\x1b[2J\x1b[3Jall received\r\n");
    h.record("the new terminal once its shell runs");
}
