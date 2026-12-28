//! What a terminal's program is sent that a plain key press or click does not
//! cover: drags it asked for, keys in the form it asked for, control
//! characters, text an input method composes, and following its output.

use egui::{vec2, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("a_drag_a_program_follows", a_drag_a_program_follows),
            ("keys_in_the_form_asked_for", keys_in_the_form_asked_for),
            ("control_characters", control_characters),
            ("text_being_composed", text_being_composed),
            ("composing_as_a_dialog_opens", composing_as_a_dialog_opens),
            (
                "composing_while_scrolled_back",
                composing_while_scrolled_back,
            ),
            ("with_a_second_window_open", with_a_second_window_open),
            (
                "an_arrow_right_before_a_click",
                an_arrow_right_before_a_click,
            ),
            ("staying_back_in_the_output", staying_back_in_the_output),
            ("following_the_output", following_the_output),
        ],
    )
}

const LINE: &str = "drag along this line";
/// Asks for clicks and drags (`?1002h`), in the SGR form (`?1006h`).
const REPORT_DRAGS: &str = "\x1b[?1002h\x1b[?1006h";

fn sent(h: &mut Harness) -> String {
    String::from_utf8(h.typed(1)).expect("text")
}

/// A button held in a program is the program's until it is let go, also
/// outside the terminal. With Shift the drag selects, as without a program.
fn a_drag_a_program_follows(h: &mut Harness) {
    h.start_showing(&format!("{LINE}\r\n{REPORT_DRAGS}"));
    h.copy("kept");
    let from = h.at_char(LINE, 3);
    let to = h.at_char(LINE, 10);
    h.move_to(from);
    h.button(PointerButton::Primary, true);
    assert_eq!(sent(h), "\x1b[<0;4;1M");
    h.move_to(from);
    assert_eq!(sent(h), "", "still in the same cell");
    h.move_to(to);
    assert_eq!(sent(h), "\x1b[<32;11;1M");
    // Over the session list: the nearest cell is the line's first.
    h.move_to(Pos2::new(60.0, from.y));
    assert_eq!(sent(h), "\x1b[<32;1;1M");
    h.button(PointerButton::Primary, false);
    assert_eq!(sent(h), "\x1b[<0;1;1m");
    h.record("a drag that ended beside the terminal, nothing selected");
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "kept");
    sent(h);

    h.hold(Modifiers::ALT);
    h.click(to, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    assert_eq!(sent(h), "\x1b[<8;11;1M\x1b[<8;11;1m", "with Alt");

    let end = h.at_char(LINE, 9);
    let start = h.at_char(LINE, 5);
    h.hold(Modifiers::SHIFT);
    h.drag(start, end);
    h.hold(Modifiers::NONE);
    assert_eq!(sent(h), "");
    h.record("with Shift the drag selects");
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "along");
}

/// `?1h`: the arrows, Home and End in their other form, but not with a
/// modifier.
fn keys_in_the_form_asked_for(h: &mut Harness) {
    h.start_in_alpha();
    let keys = [
        (Key::ArrowUp, "\x1b[A", "\x1bOA"),
        (Key::ArrowDown, "\x1b[B", "\x1bOB"),
        (Key::ArrowRight, "\x1b[C", "\x1bOC"),
        (Key::ArrowLeft, "\x1b[D", "\x1bOD"),
        (Key::Home, "\x1b[H", "\x1bOH"),
        (Key::End, "\x1b[F", "\x1bOF"),
    ];
    h.shell_prints(1, b"\x1b[?1h");
    for (key, _, asked_for) in keys {
        h.key(Modifiers::NONE, key);
        assert_eq!(sent(h), asked_for, "{key:?}");
    }
    h.key(Modifiers::SHIFT, Key::ArrowUp);
    assert_eq!(sent(h), "\x1b[1;2A");
    h.record("the arrows as a full-screen program asks");
    h.shell_prints(1, b"\x1b[?1l");
    for (key, plain, _) in keys {
        h.key(Modifiers::NONE, key);
        assert_eq!(sent(h), plain, "{key:?}");
    }
}

/// Ctrl and the keys that are no letter but have a control character.
fn control_characters(h: &mut Harness) {
    h.start_in_alpha();
    let keys = [
        (Modifiers::CTRL, Key::Space, 0),
        (Modifiers::CTRL, Key::Num2, 0),
        (Modifiers::CTRL, Key::Backslash, 0x1c),
        (Modifiers::CTRL, Key::CloseBracket, 0x1d),
        (Modifiers::CTRL, Key::Num6, 0x1e),
        (Modifiers::CTRL | Modifiers::SHIFT, Key::Num2, 0),
        // Read by itself: what follows an Escape at once is one chord.
        (Modifiers::CTRL, Key::OpenBracket, 0x1b),
    ];
    for (modifiers, key, byte) in keys {
        // Elsewhere Ctrl+Shift+2 is the second tab.
        if modifiers.shift && !cfg!(target_os = "macos") {
            continue;
        }
        h.key(modifiers, key);
        assert_eq!(h.typed(1), [byte], "{key:?}");
    }
    h.record("control characters");
}

/// What an input method composes shows at the cursor, and only what it
/// settles on is typed. Going to another tab drops what is not settled.
fn text_being_composed(h: &mut Harness) {
    h.start_showing("write: ");
    h.composing("に");
    h.composing("にほん");
    h.record("being composed at the cursor");
    assert_eq!(sent(h), "", "not typed yet");
    h.commit("日本");
    assert_eq!(sent(h), "日本");
    h.record("typed");

    h.composing("に");
    h.open_terminal();
    assert!(!h.is_composing());
    h.record("another tab, nothing composed there");
    assert_eq!(sent(h), "");
    assert_eq!(h.typed(2), b"");
}

/// The bug: what was being composed as Settings opened stayed painted over
/// the terminal.
fn composing_as_a_dialog_opens(h: &mut Harness) {
    h.start_showing("write: ");
    h.composing("に");
    h.press_shortcut(AppAction::OpenSettings);
    assert!(!h.is_composing());
    h.escape();
    h.type_text("ls");
    assert_eq!(sent(h), "ls");
    h.record("nothing composed any more");
}

/// The bug: the first letter went to the shell as it was, as the input
/// method was off while the view was scrolled back.
fn composing_while_scrolled_back(h: &mut Harness) {
    scrolled_back_after_output(h);
    h.composing("に");
    h.record("being composed below the output");
    h.commit("日本");
    assert_eq!(sent(h), "日本");
}

/// The bug: with a second window open, the frames of one ended a drag and
/// what was being composed in the other.
fn with_a_second_window_open(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.show(1, &format!("{LINE}\r\n{REPORT_DRAGS}"));
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.focus_window(1);
    sent(h);

    let from = h.at_char(LINE, 3);
    let to = h.at_char(LINE, 10);
    h.drag_and_hold(from, to);
    let reports = sent(h);
    assert!(reports.starts_with("\x1b[<0;4;1M\x1b[<32;"), "{reports:?}");
    assert!(reports.ends_with("\x1b[<32;11;1M"), "{reports:?}");
    h.button(PointerButton::Primary, false);
    assert_eq!(sent(h), "\x1b[<0;11;1m");

    h.composing("に");
    h.record("a drag done, text being composed");
    h.commit("日本");
    assert_eq!(sent(h), "日本");
    assert_eq!(h.typed(2), b"");
}

/// The bug: an arrow pressed right before a click on another tab went to
/// that tab's terminal.
fn an_arrow_right_before_a_click(h: &mut Harness) {
    h.start_in_alpha();
    let name = h.name_of(1);
    h.rename_tab(&name, "first");
    h.open_terminal();
    let first = h.in_list("first");
    h.move_to(first);
    h.rest();
    h.typed(1);
    h.typed(2);
    h.send(Event::Key {
        key: Key::ArrowUp,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    h.send_button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.frame();
    h.rest();
    assert_eq!((h.typed(1), h.typed(2)), (vec![], b"\x1b[A".to_vec()));
    assert_eq!(h.front(), "first");
    h.record("the first tab, by the click");
}

/// Two notches back in 80 lines, then more is printed: how far back it is.
fn scrolled_back_after_output(h: &mut Harness) -> usize {
    let history: String = (1..=80).map(|n| format!("old {n}\r\n")).collect();
    h.start_showing(&history);
    let terminal = h.probe().panes[0].rect.expect("it is on screen");
    h.scroll(terminal.center(), vec2(0.0, 2.0), MouseWheelUnit::Line);
    assert!(h.probe().sessions[0].scrolled_back > 0);
    h.shell_prints(1, b"new\r\n");
    h.probe().sessions[0].scrolled_back
}

/// The view stays where it was scrolled to while more is printed.
fn staying_back_in_the_output(h: &mut Harness) {
    assert!(scrolled_back_after_output(h) > 0);
    h.record("the same lines as before");
}

fn following_the_output(h: &mut Harness) {
    h.setting("scroll_on_output", true);
    assert_eq!(scrolled_back_after_output(h), 0);
    h.record("the setting brings the view to what was printed");
}
