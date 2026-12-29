//! What goes into a terminal and what is done with what it shows: keys,
//! mouse reporting, selecting, copying, pasting, scrolling, links, shells
//! that end, and heavy or unusual output.

use std::time::Duration;

use egui::{vec2, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("keys_reach_the_shell", keys_reach_the_shell),
            ("mouse_reporting", mouse_reporting),
            ("selecting_and_copying", selecting_and_copying),
            ("selecting_past_the_edges", selecting_past_the_edges),
            ("selecting_before_a_frame_is_drawn", selecting_at_once),
            ("pasting", pasting),
            ("wheel_trackpad_and_scrollbar", wheel_trackpad_and_scrollbar),
            ("links_in_output", links_in_output),
            ("lines_that_wrap", lines_that_wrap),
            ("shells_that_exit", shells_that_exit),
            ("composed_and_wide_text", composed_and_wide_text),
            ("clearing_while_scrolled_back", clearing_while_scrolled_back),
        ],
    )
}

/// Control and a letter, but for the letters that are the app's own or the
/// clipboard's there: ⌘ is not Ctrl on a Mac, so more reach a Mac's shell.
fn control_letters(h: &mut Harness) -> Vec<u8> {
    let not_mac = !cfg!(target_os = "macos");
    let mut expected = Vec::new();
    for (at, letter) in ('A'..='Z').enumerate() {
        // Find files, search, cut and paste.
        if not_mac && "PFXV".contains(letter) {
            continue;
        }
        let key = Key::from_name(&letter.to_string()).expect("a letter");
        h.key_now(Modifiers::CTRL, key);
        expected.push(at as u8 + 1);
    }
    expected
}

fn send_all(h: &mut Harness, keys: &[(Modifiers, Key, &str)]) -> Vec<u8> {
    let mut expected = Vec::new();
    for &(modifiers, key, bytes) in keys {
        // A console reads an Escape and what follows it at once as one
        // chord, so the shell reads it by itself.
        let alone = key == Key::Escape;
        if alone {
            h.probe();
        }
        h.key_now(modifiers, key);
        if alone {
            h.probe();
        }
        expected.extend_from_slice(bytes.as_bytes());
    }
    expected
}

fn named_keys(h: &mut Harness) -> Vec<u8> {
    const NONE: Modifiers = Modifiers::NONE;
    let mut keys = vec![
        (NONE, Key::Enter, "\r"),
        (NONE, Key::Backspace, "\x7f"),
        (NONE, Key::Tab, "\t"),
        (Modifiers::SHIFT, Key::Tab, "\x1b[Z"),
        (NONE, Key::Escape, "\x1b"),
        (NONE, Key::ArrowUp, "\x1b[A"),
        (NONE, Key::ArrowDown, "\x1b[B"),
        (NONE, Key::ArrowRight, "\x1b[C"),
        (NONE, Key::ArrowLeft, "\x1b[D"),
        (NONE, Key::Home, "\x1b[H"),
        (NONE, Key::End, "\x1b[F"),
        (NONE, Key::PageUp, "\x1b[5~"),
        (NONE, Key::PageDown, "\x1b[6~"),
        (NONE, Key::Delete, "\x1b[3~"),
        (NONE, Key::Insert, "\x1b[2~"),
        (NONE, Key::F1, "\x1bOP"),
        (NONE, Key::F2, "\x1bOQ"),
        (NONE, Key::F3, "\x1bOR"),
        (NONE, Key::F4, "\x1bOS"),
        (NONE, Key::F5, "\x1b[15~"),
        (NONE, Key::F6, "\x1b[17~"),
        (NONE, Key::F7, "\x1b[18~"),
        (NONE, Key::F8, "\x1b[19~"),
        (NONE, Key::F9, "\x1b[20~"),
        (NONE, Key::F10, "\x1b[21~"),
        (NONE, Key::F12, "\x1b[24~"),
    ];
    // Elsewhere F11 is full screen.
    if cfg!(target_os = "macos") {
        keys.push((NONE, Key::F11, "\x1b[23~"));
    }
    send_all(h, &keys)
}

fn modified_keys(h: &mut Harness) -> Vec<u8> {
    let shift = Modifiers::SHIFT;
    let alt = Modifiers::ALT;
    let ctrl = Modifiers::CTRL;
    let mut keys = vec![
        (shift, Key::Enter, "\r"),
        (alt, Key::Enter, "\r"),
        (ctrl, Key::Enter, "\n"),
        (alt, Key::Backspace, "\x1b\x7f"),
        (shift, Key::ArrowUp, "\x1b[1;2A"),
        (alt, Key::ArrowDown, "\x1b[1;3B"),
        (shift | alt, Key::ArrowRight, "\x1b[1;4C"),
        (ctrl, Key::ArrowLeft, "\x1b[1;5D"),
        (ctrl | shift, Key::ArrowUp, "\x1b[1;6A"),
    ];
    // Elsewhere Ctrl+Alt and an arrow moves between splits.
    if cfg!(target_os = "macos") {
        keys.push((ctrl | alt, Key::ArrowDown, "\x1b[1;7B"));
        keys.push((ctrl | alt | shift, Key::ArrowRight, "\x1b[1;8C"));
    }
    send_all(h, &keys)
}

/// Every kind of key, and the exact bytes the shell reads for it.
fn keys_reach_the_shell(h: &mut Harness) {
    h.start_in_alpha();
    h.type_text("ls -l Hello!");
    assert_eq!(h.typed(1), b"ls -l Hello!");
    h.record("typed with and without Shift");

    let expected = control_letters(h);
    assert_eq!(h.typed(1), expected);
    let expected = named_keys(h);
    assert_eq!(h.typed(1), expected);
    h.record("control letters and named keys");

    let expected = modified_keys(h);
    assert_eq!(h.typed(1), expected);
    let mut meta = Vec::new();
    for letter in 'A'..='Z' {
        let key = Key::from_name(&letter.to_string()).expect("a letter");
        h.key_now(Modifiers::ALT, key);
        meta.extend([0x1b, letter.to_ascii_lowercase() as u8]);
    }
    assert_eq!(h.typed(1), meta, "Alt and a letter is Meta");
    h.record("modified keys and Meta letters");

    // A Mac gives the text Option composes along with the key: only the Meta
    // sequence may arrive.
    let held = h.press_key(Modifiers::ALT, Key::B);
    h.send(egui::Event::Text("∫".into()));
    h.release_key(held, Key::B);
    assert_eq!(h.typed(1), b"\x1bb");
}

/// Asks for clicks (`?1000h`) and for them in the SGR form (`?1006h`).
const REPORT_CLICKS: &str = "\x1b[?1000h\x1b[?1006h";
const MOUSE_LINE: &str = "click here to test the mouse";

fn click_bytes(h: &mut Harness, at: Pos2, button: PointerButton) -> String {
    h.click(at, button);
    String::from_utf8(h.typed(1)).expect("text")
}

/// What a program that asked for the mouse is told, button by button, and
/// that Shift gives the mouse back to the terminal.
fn mouse_reporting(h: &mut Harness) {
    let history: String = (1..=60).map(|n| format!("old {n}\r\n")).collect();
    h.start_showing(&history);
    h.shell_prints(1, format!("{MOUSE_LINE}\r\n{REPORT_CLICKS}").as_bytes());
    let at = h.at_char(MOUSE_LINE, 3);
    // The line is the 61st: 45 rows show, the last is empty.
    let cell = "4;44";
    for (button, code) in [
        (PointerButton::Primary, 0),
        (PointerButton::Middle, 1),
        (PointerButton::Secondary, 2),
    ] {
        let sent = click_bytes(h, at, button);
        assert_eq!(sent, format!("\x1b[<{code};{cell}M\x1b[<{code};{cell}m"));
    }
    h.scroll(at, vec2(0.0, 1.0), MouseWheelUnit::Line);
    let up = format!("\x1b[<64;{cell}M").repeat(3);
    assert_eq!(h.typed(1), up.as_bytes(), "a wheel notch is three lines");
    h.scroll(at, vec2(0.0, -1.0), MouseWheelUnit::Line);
    assert_eq!(h.typed(1), format!("\x1b[<65;{cell}M").repeat(3).as_bytes());
    h.scroll(at, vec2(0.0, 40.0), MouseWheelUnit::Point);
    let by_fingers = format!("\x1b[<64;{cell}M").repeat(2);
    assert_eq!(h.typed(1), by_fingers.as_bytes(), "two rows of fingers");
    assert_eq!(h.probe().sessions[0].scrolled_back, 0, "the program's");
    h.record("clicks and the wheel went to the program");

    with_shift_or_command(h, at);
    h.record("with Shift the mouse is the terminal's again");

    // Any movement (`?1003h`), no button held.
    h.shell_prints(1, b"\x1b[?1003h");
    assert_eq!(h.probe().sessions[0].scrolled_back, 0);
    h.move_to(at);
    h.typed(1);
    let further = h.at_char(MOUSE_LINE, 10);
    h.move_to(further);
    assert_eq!(h.typed(1), b"\x1b[<35;11;44M");

    // The old form, one byte for each number.
    h.shell_prints(1, b"\x1b[?1000h\x1b[?1006l");
    h.scroll(at, vec2(0.0, 1.0), MouseWheelUnit::Line);
    let notch = [0x1b, b'[', b'M', 32 + 64, 32 + 4, 32 + 44];
    // Half a row is left over from the last scroll and counts against it.
    assert_eq!(h.typed(1), [notch; 2].concat());
    h.record("movement, and the old form of reports");

    h.shell_prints(1, b"\x1b[?1000l");
    h.click(at, PointerButton::Primary);
    assert!(h.typed(1).is_empty(), "nobody asked");
}

/// More notches than there are lines.
const FAR: f32 = 1000.0;

fn with_shift_or_command(h: &mut Harness, at: Pos2) {
    h.hold(Modifiers::SHIFT);
    h.scroll(at, vec2(0.0, 2.0), MouseWheelUnit::Line);
    assert!(h.probe().sessions[0].scrolled_back > 0);
    h.scroll(at, vec2(0.0, -FAR), MouseWheelUnit::Line);
    let from = h.at_char(MOUSE_LINE, 6);
    let to = h.at_char(MOUSE_LINE, 9);
    h.drag(from, to);
    h.hold(Modifiers::NONE);
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "here");
    h.hold(Modifiers::COMMAND);
    h.click(at, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    assert!(h.typed(1).is_empty(), "nothing reaches the program");
}

const WORDS: &str = "alpha beta-2.x gamma_1";
const SECOND: &str = "second line of words";

/// Copies with ⌘C / Ctrl+C.
fn copy(h: &mut Harness) -> String {
    h.key(Modifiers::COMMAND, Key::C);
    h.clipboard()
}

/// A word, a line, a drag over lines, and everything, each copied.
fn selecting_and_copying(h: &mut Harness) {
    h.start_showing(&format!("{WORDS}\r\n{SECOND}\r\nthird\r\n"));
    let word = h.at_char(WORDS, 8);
    h.double_click(word);
    h.record("a double click selects a word");
    assert_eq!(copy(h), "beta-2.x");

    h.triple_click(word);
    h.record("a triple click selects the line");
    assert_eq!(copy(h), WORDS);

    let from = h.at_char(WORDS, 16);
    let to = h.at_char(SECOND, 5);
    h.drag(from, to);
    h.record("dragged from one line into the next");
    assert_eq!(copy(h), "amma_1\nsecond");

    // Ctrl+Shift+C, ⇧⌘C on a Mac.
    h.drag(from, to);
    h.copy("");
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::C);
    assert_eq!(h.clipboard(), "amma_1\nsecond");

    h.click(word, PointerButton::Primary);
    assert_eq!(copy(h), "amma_1\nsecond", "nothing is selected");
    let interrupted: &[u8] = if cfg!(target_os = "macos") {
        b""
    } else {
        b"\x03"
    };
    assert_eq!(h.typed(1), interrupted);

    h.click(word, PointerButton::Secondary);
    h.record("the terminal's menu");
    h.click_text("Select All");
    let all = copy(h);
    assert_eq!(all.trim_end(), format!("{WORDS}\n{SECOND}\nthird"));
    assert_eq!(all.split('\n').count(), 45, "the blank rows too");
}

fn numbered(lines: u32) -> String {
    (1..=lines).map(|n| format!("old {n}\r\n")).collect()
}

/// A selection dragged above or below the terminal scrolls it and takes in
/// what comes into view.
fn selecting_past_the_edges(h: &mut Harness) {
    h.start_showing(&numbered(100));
    // The third column: the first ones are where the panel's edge is grabbed.
    let low = h.at_char("old 90", 2);
    let above = Pos2::new(low.x, 5.0);
    h.drag_and_hold(low, above);
    h.record_frame("held above the terminal");
    let_time_pass(h);
    let session = &h.probe().sessions[0];
    assert_eq!(session.scrolled_back, session.history);
    h.record("it has scrolled to the first line");
    h.button(PointerButton::Primary, false);
    let copied = copy(h);
    assert!(copied.starts_with("d 1\nold 2\n"), "{copied:?}");
    assert!(copied.ends_with("\nold"), "{copied:?}");

    let high = h.at_char("old 2", 2);
    // Below the terminal's last row, on the bar under it.
    h.drag_and_hold(high, Pos2::new(high.x, 795.0));
    let_time_pass(h);
    assert_eq!(h.probe().sessions[0].scrolled_back, 0);
    h.record("dragged below, it has scrolled back down");
    h.button(PointerButton::Primary, false);
    let copied = copy(h);
    assert!(copied.starts_with("d 2\n"), "{copied:?}");
    assert!(copied.contains("old 100"), "{copied:?}");
}

/// The bug: a selection dragged and let go before one frame ended where the
/// pointer had been in the frame before, by mouse and by finger.
fn selecting_at_once(h: &mut Harness) {
    h.start_showing(&format!("{WORDS}\r\n{SECOND}\r\n"));
    let from = h.at_char(WORDS, 16);
    let to = h.at_char(SECOND, 5);
    for finger in [false, true] {
        h.copy("");
        h.move_to(from);
        h.send_button(PointerButton::Primary, true);
        h.send_move(to);
        h.send_button(PointerButton::Primary, false);
        if finger {
            h.send_leave();
        }
        h.record(["by mouse", "by finger"][usize::from(finger)]);
        assert_eq!(copy(h), "amma_1\nsecond");
    }
}

/// Six seconds, in the steps a screen would be drawn in.
fn let_time_pass(h: &mut Harness) {
    for _ in 0..60 {
        h.advance(Duration::from_millis(100));
    }
}

fn paste(h: &mut Harness, text: &str) -> Vec<u8> {
    h.copy(text);
    h.key(Modifiers::COMMAND, Key::V);
    h.typed(1)
}

/// Pasted text, plain and bracketed, by key and by menu.
fn pasting(h: &mut Harness) {
    h.start_showing(&numbered(60));
    assert_eq!(paste(h, "one two"), b"one two");
    assert_eq!(paste(h, "a\nb\r\nc\n"), b"a\rb\rc\r");
    h.record("pasted, each line break as Enter");

    h.shell_prints(1, b"\x1b[?2004h");
    assert_eq!(paste(h, "a\nb"), b"\x1b[200~a\nb\x1b[201~");
    assert_eq!(paste(h, ""), b"", "there is nothing to paste");

    // Pasting brings the view back to the prompt.
    let at = h.at_char("old 50", 3);
    h.scroll(at, vec2(0.0, 5.0), MouseWheelUnit::Line);
    assert!(h.probe().sessions[0].scrolled_back > 0);
    h.copy("from the menu");
    h.click(at, PointerButton::Secondary);
    h.click_text("Paste");
    assert_eq!(h.typed(1), b"\x1b[200~from the menu\x1b[201~");
    assert_eq!(h.probe().sessions[0].scrolled_back, 0);
    h.record("pasted from the menu, in brackets");
}

fn scrolled(h: &mut Harness) -> usize {
    h.probe().sessions[0].scrolled_back
}

fn wheel_trackpad_and_scrollbar(h: &mut Harness) {
    h.setting("scroll_lines", 5);
    h.start_showing(&numbered(200));
    let at = h.at_char("old 190", 3);
    h.scroll(at, vec2(0.0, 1.0), MouseWheelUnit::Line);
    assert_eq!(scrolled(h), 5, "a notch is the lines set");
    h.record("a notch of the wheel up");
    h.scroll(at, vec2(0.0, 33.0), MouseWheelUnit::Point);
    assert_eq!(scrolled(h), 7, "fingers move it by rows");
    h.scroll(at, vec2(0.0, 1.0), MouseWheelUnit::Page);
    let rows = h.probe().sessions[0].size.1;
    assert!(scrolled(h) >= 7 + rows - 1, "a page");
    h.type_text("x");
    assert_eq!(scrolled(h), 0, "typing goes back to the newest");

    let terminal = h.probe().panes[0].rect.expect("it is on screen");
    let thumb = Pos2::new(terminal.right() - 3.0, terminal.bottom() - 5.0);
    h.drag_and_hold(thumb, Pos2::new(thumb.x, terminal.top()));
    h.record("the scrollbar dragged to the top");
    h.button(PointerButton::Primary, false);
    let session = &h.probe().sessions[0];
    assert_eq!(session.scrolled_back, session.history);

    h.click(
        Pos2::new(thumb.x, terminal.center().y),
        PointerButton::Primary,
    );
    let session = &h.probe().sessions[0];
    assert!(session.scrolled_back.abs_diff(session.history / 2) < rows);
}

/// Output that clears the history, as `clear` does, while the view is
/// scrolled up: the view stays as many lines up as it was, in what was
/// printed after the clear.
fn clearing_while_scrolled_back(h: &mut Harness) {
    h.setting("scroll_lines", 5);
    h.start_showing(&numbered(200));
    let at = h.at_char("old 190", 3);
    h.scroll(at, vec2(0.0, 2.0), MouseWheelUnit::Line);
    assert_eq!(scrolled(h), 10);
    h.record("scrolled up ten lines");

    // More than a screen, and short enough for the app to read it at once.
    // The Windows console sends the last line end on its own, and a view that
    // is scrolled up goes one line further with it: the recording has where.
    let lines = h.probe().sessions[0].size.1 + 30;
    let printed: String = (1..=lines).map(|n| format!("new {n}\r\n")).collect();
    h.show(1, &printed);
    assert!(scrolled(h) >= 10, "the view is not thrown to the newest");
    h.record("a clear and more than a screen in one write");
}

const LINK: &str = "see https://example.com/a?b=1 now";
const FILE_LINE: &str = "read notes.md today";

/// URLs and Markdown paths in the output, opened with ⌘ / Ctrl and a click.
fn links_in_output(h: &mut Harness) {
    h.start_in_alpha();
    h.write_file("alpha/notes.md", "# Heading\n");
    h.show(1, &format!("{LINK}\r\n{FILE_LINE}\r\n"));
    h.record("a new Markdown file was shown beside");
    let url = h.at_char(LINK, 10);
    h.click(url, PointerButton::Primary);
    assert!(h.asked().is_empty(), "a click alone selects");

    h.hold(Modifiers::COMMAND);
    h.move_to(url);
    h.record("the URL under the pointer");
    h.click(url, PointerButton::Primary);
    assert_eq!(h.asked(), ["open https://example.com/a?b=1"]);
    let file = h.at_char(FILE_LINE, 7);
    h.move_to(file);
    h.record("the URL was opened; now over the file");
    h.click(file, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    h.settle("the file in an editor", |p| {
        p.panes.len() == 2 && p.panes[1].kind == "editor"
    });
    h.record("the file opened in a tab");
}

/// A command and a link too long for one row: each copied, selected, found
/// and opened as one.
fn lines_that_wrap(h: &mut Harness) {
    h.start_in_alpha();
    let cols = h.probe().sessions[0].size.0;
    let command = format!("run {}needle end", "x".repeat(cols - 7));
    let (_, second) = command.split_at(cols);
    let url = format!("https://example.com/{}/page", "y".repeat(cols));
    let (_, url_second) = url.split_at(cols);
    h.show(1, &format!("{command}\r\n{url}\r\nlast\r\n"));

    let end_of_word = h.at_char(second, 1);
    h.double_click(end_of_word);
    h.record("a double click selects the word in both rows");
    assert_eq!(copy(h), command.split(' ').nth(1).unwrap());
    h.triple_click(end_of_word);
    assert_eq!(copy(h), command);

    h.hold(Modifiers::COMMAND);
    let end_of_url = h.at_char(url_second, 3);
    h.move_to(end_of_url);
    h.record("the link is underlined in both rows");
    h.click(end_of_url, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    assert_eq!(h.asked(), [format!("open {url}")]);

    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("needle");
    h.record("the word found over the edge");
}

fn new_terminal(h: &mut Harness, sessions: usize) {
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    h.settle("another terminal", |p| p.sessions.len() == sessions);
}

/// A shell that ends takes its tab with it, and its split when it was alone.
fn shells_that_exit(h: &mut Harness) {
    h.start_in_alpha();
    new_terminal(h, 2);
    new_terminal(h, 3);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.settle("a split", |p| p.splits.len() == 2 && p.sessions.len() == 4);
    h.record("four terminals, one beside the rest");

    h.shell_exits(1);
    h.settle("a tab in the back has closed", |p| p.panes.len() == 3);
    assert_eq!(h.probe().sessions.len(), 3);
    h.record("a shell that was not shown ended");

    h.shell_exits(4);
    h.settle("the split has closed", |p| p.splits.len() == 1);
    h.record("the shell alone in its split ended");

    h.shell_exits(3);
    h.settle("the last tab but one", |p| p.panes.len() == 1);
    assert_eq!(h.probe().focused_pane, Some(h.probe().panes[0].id));
    h.shell_exits(2);
    h.settle("nothing left", |p| p.panes.is_empty());
    assert!(h.probe().running);
    h.record("the last shell ended");
}

const WIDE: &str = "né 日本語 👩\u{200d}💻 e\u{301}";

/// Composed, wide and joined characters: typed, shown, selected, copied, and
/// composed by an input method into a tab's name.
fn composed_and_wide_text(h: &mut Harness) {
    h.start_in_alpha();
    h.send(egui::Event::Text(WIDE.into()));
    h.frame();
    assert_eq!(h.typed(1), WIDE.as_bytes());

    h.compose(&["に", "にほ"], "日本");
    assert_eq!(h.typed(1), "日本".as_bytes());

    h.show(1, &format!("{WIDE}\r\nplain\r\n"));
    h.record("typed, and shown by the shell");
    let terminal = h.probe().panes[0].rect.expect("it is on screen");
    // In the fourth column: 日, after "né ".
    h.triple_click(terminal.min + vec2(34.0, 10.0));
    h.record("its line selected");
    assert_eq!(copy(h), WIDE);

    let name = h.name_of(1);
    let row = h.in_list(&name);
    h.click(row, PointerButton::Secondary);
    h.click_text("Rename");
    h.key(Modifiers::COMMAND, Key::A);
    h.compose(&["に", "にほ"], "日本 é 👩‍💻");
    h.record("a name composed in the rename box");
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().panes[0].label, "日本 é 👩‍💻");
    assert!(h.typed(1).is_empty(), "the box had the keyboard");
    h.record("renamed");
}
