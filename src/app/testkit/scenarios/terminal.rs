//! What goes into a terminal and what is done with what it shows: keys,
//! mouse reporting, selecting, copying, pasting, scrolling, links, shells
//! that end, and heavy or unusual output.

use std::time::Duration;

use egui::{vec2, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::drawing::DrawnText;
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("keys_reach_the_shell", keys_reach_the_shell),
            ("mouse_reporting", mouse_reporting),
            ("selecting_and_copying", selecting_and_copying),
            ("selecting_past_the_edges", selecting_past_the_edges),
            ("pasting", pasting),
            ("wheel_trackpad_and_scrollbar", wheel_trackpad_and_scrollbar),
            ("links_in_output", links_in_output),
            ("shells_that_exit", shells_that_exit),
            (
                "heavy_output_while_typing_and_splitting",
                heavy_output_while_typing_and_splitting,
            ),
            ("composed_and_wide_text", composed_and_wide_text),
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
    assert_eq!(paste(h, "a\nb\r\nc\n"), b"a\nb\nc\n");
    h.record("pasted as it is");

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

/// How many lines a program prints, and in how many goes: each goes out
/// while the user is about to do something.
const HEAVY: u32 = 10_000;
const GOES: u32 = 4;

/// A line of the flood, short enough to fit a split half as wide.
fn flood_line(n: u32) -> String {
    format!("line {n:05} of the flood ..........")
}

/// Prints the `go`th part of the flood, from 0, without waiting for it.
fn print_flood(h: &mut Harness, go: u32) {
    let size = HEAVY / GOES;
    let lines = go * size + 1..=(go + 1) * size;
    let flood: String = lines.map(|n| flood_line(n) + "\r\n").collect();
    h.shell_prints(1, flood.as_bytes());
}

fn shows_the_flood(texts: &[DrawnText]) -> bool {
    texts.iter().any(|t| t.text.starts_with("line "))
}

/// Types while the output is coming in, a piece of it between two keys.
fn type_into_the_flood(h: &mut Harness, text: &str) {
    for char in text.chars() {
        h.type_now(char);
        h.work_once();
    }
}

fn history(h: &mut Harness) -> usize {
    h.now().sessions[0].history
}

/// Keys, a split and scrolling while 10,000 lines pour in: every key arrives
/// in order and no frame is without terminal text.
///
/// Output reaches the app only when the harness lets it (`work_once`), so
/// what was just printed is still on its way at the next key.
fn heavy_output_while_typing_and_splitting(h: &mut Harness) {
    h.start_in_alpha();
    print_flood(h, 0);
    while history(h) == 0 {
        assert!(h.work_once(), "the flood is neither here nor under way");
    }
    h.watch_frames(Some(shows_the_flood));

    type_into_the_flood(h, "first ");
    print_flood(h, 1);
    h.key_now(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.work_once();
    type_into_the_flood(h, "second");

    print_flood(h, 2);
    h.key_now(Modifiers::ALT, Key::ArrowLeft);
    let at = h.now().panes[0].rect.expect("it is on screen").center();
    let before = history(h);
    h.scroll_now(at - vec2(100.0, 0.0), vec2(0.0, 3.0), MouseWheelUnit::Line);
    h.work_once();
    assert!(h.now().sessions[0].scrolled_back > 0);
    h.work_once();
    while history(h) == before {
        assert!(h.work_once(), "the third part never came");
    }
    assert!(
        h.now().sessions[0].scrolled_back > 0,
        "output leaves a view that is scrolled back where it is"
    );

    print_flood(h, 3);
    type_into_the_flood(h, "third");
    while h.work_once() {}
    let frames = h.watch_frames(None);
    assert!(frames > 40, "{frames} frames were checked");
    assert_eq!(h.typed(1), b"first third");
    assert_eq!(h.typed(2), b"second");
    let probe = h.probe();
    let session = &probe.sessions[0];
    assert_eq!(session.scrolled_back, 0, "typing went back to the newest");
    let lines = session.history + session.size.1;
    // A Windows console draws its screen again when it is resized, which may
    // add to the history.
    if cfg!(windows) {
        assert!(lines >= HEAVY as usize, "{lines} lines");
    } else {
        assert_eq!(lines, HEAVY as usize + 1);
    }
    assert!(session.screen.contains(&flood_line(HEAVY)));
    // What is written down must not hang on how the lines arrived.
    h.show(1, "the flood is over\r\n");
    h.record("after the flood: split, scrolled and typed into both");
}

const WIDE: &str = "né 日本語 👩\u{200d}💻 e\u{301}";

/// Composed, wide and joined characters: typed, shown, selected, copied, and
/// composed by an input method into a tab's name.
fn composed_and_wide_text(h: &mut Harness) {
    h.start_in_alpha();
    h.send(egui::Event::Text(WIDE.into()));
    h.frame();
    assert_eq!(h.typed(1), WIDE.as_bytes());

    // What an input method composes never gets to the shell: see
    // docs/restructure/bugs.md.
    h.compose(&["に", "にほ"], "日本");
    assert!(h.typed(1).is_empty());

    h.show(1, &format!("{WIDE}\r\nplain\r\n"));
    h.record("typed, and shown by the shell");
    let terminal = h.probe().panes[0].rect.expect("it is on screen");
    // In the fourth column: 日, after "né ".
    h.triple_click(terminal.min + vec2(34.0, 10.0));
    h.record("its line selected");
    // Without the joiner and the accent: see docs/restructure/bugs.md.
    assert_eq!(copy(h), "né 日本語 👩💻 e");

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
