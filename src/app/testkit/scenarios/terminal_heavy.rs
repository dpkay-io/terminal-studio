//! The terminal under heavy output: keys, a split and scrolling while it
//! pours in.

use egui::{vec2, Key, Modifiers, MouseWheelUnit};

use crate::app::testkit::drawing::DrawnText;
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[(
            "heavy_output_while_typing_and_splitting",
            heavy_output_while_typing_and_splitting,
        )],
    )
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

/// Types "third" around the last part of the flood: its "t" before any of it
/// has arrived, the rest once some of it has. Returns the lines there were at
/// the "h".
///
/// The app reads at most 64 KiB of a terminal at once, and a part is larger:
/// after the first piece of it, the rest is still to come.
fn type_while_the_last_part_arrives(h: &mut Harness) -> usize {
    let before = history(h);
    h.type_now('t');
    assert_eq!(history(h), before, "output arrives only when let");
    while history(h) == before {
        assert!(h.work_once(), "the last part never came");
    }
    h.type_now('h');
    let session = &h.now().sessions[0];
    assert!(session.history > before, "the history before it is kept");
    let lines = session.history + session.size.1;
    type_into_the_flood(h, "ird");
    lines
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
    h.wait_for_shell(2);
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
    let during = type_while_the_last_part_arrives(h);
    assert!(during < HEAVY as usize, "{during} lines had arrived");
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
    // add to the history. So there this would miss lines that arrive twice;
    // macOS and Linux check the exact count.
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
