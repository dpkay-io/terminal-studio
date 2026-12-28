//! What is measured: how the app is set up, what happens before each frame,
//! and a look at the end that it was what the case says.

use std::time::Duration;

use egui::{Key, Modifiers};

use crate::app::spawn_guard::{MAX_SPAWNS_IN_WINDOW, SPAWN_RATE_WINDOW};
use crate::app::state::MAX_SESSIONS;
use crate::app::testkit::harness::Harness;
use crate::bench_support::screen_line;

/// Done before each frame, given its number: not timed.
type Between = Box<dyn FnMut(&mut Harness, usize)>;

pub(super) struct Case {
    pub(super) name: &'static str,
    pub(super) set_up: fn(&mut Harness) -> Between,
    /// Fails unless what was done before the frames has arrived. Given how
    /// many frames were played.
    pub(super) check: fn(&mut Harness, usize),
}

pub(super) const CASES: &[Case] = &[
    Case {
        name: "idle",
        set_up: idle,
        check: |h, _| {
            assert_eq!(h.now().sessions.len(), 1);
            check_shown(h, 1);
        },
    },
    Case {
        name: "typing",
        set_up: typing,
        check: check_typing,
    },
    Case {
        name: "heavy_output",
        set_up: heavy_output,
        check: check_heavy_output,
    },
    Case {
        name: "fifty_tabs",
        set_up: fifty_tabs,
        check: |h, _| {
            let p = h.now();
            assert_eq!((p.panes.len(), p.sessions.len()), (TABS, MAX_SESSIONS));
            check_shown(h, ROWS_SEEN);
        },
    },
    Case {
        name: "four_terminals",
        set_up: four_terminals,
        check: check_four_terminals,
    },
];

/// What is typed, over and over. No character is one the app acts on.
const TYPED: &[u8] = b"cargo build --release ";
/// Lines a program that prints all the time has printed between two frames.
const LINES_PER_FRAME: usize = 8;
/// The row its lines are numbered from: past those of the screenful.
const FIRST_LATER_ROW: usize = 1000;
const TABS: usize = 50;
/// Of its rows in the session list, at least this many are in view.
const ROWS_SEEN: usize = 10;
const LIST_TOP: &str = "Filter sessions…";
const LIST_BOTTOM: &str = "Workspaces (1)";
/// Between two new terminals: the app's own limit, and a little more.
const SPAWN_GAP: Duration = SPAWN_RATE_WINDOW
    .checked_div(MAX_SPAWNS_IN_WINDOW as u32)
    .expect("terminals can start")
    .saturating_add(Duration::from_millis(100));
const NEW_TERMINAL_CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const NEW_FILE_CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const SPLITS: u32 = 4;
const SPLIT_CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const FOCUS_CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// The app on a workspace with one terminal, at rest.
fn start(h: &mut Harness) {
    h.start_in_alpha();
    h.rest();
}

/// Columns and rows of the grid of `session`, as it is now: coming to rest
/// takes long, and set-up and checks have waited for what they need.
fn size_of(h: &mut Harness, session: u32) -> (usize, usize) {
    let sessions = h.now().sessions;
    let session = sessions.iter().find(|s| s.id == session);
    session.expect("the session").size
}

fn width_of(h: &mut Harness, session: u32) -> u16 {
    u16::try_from(size_of(h, session).0).expect("a screen's width")
}

/// Fills the screen of `session`; its width.
fn fill(h: &mut Harness, session: u32) -> u16 {
    let (cols, rows) = (width_of(h, session), size_of(h, session).1);
    let lines: Vec<String> = (0..rows as u32).map(|row| screen_line(row, cols)).collect();
    h.show(session, &lines.join("\r\n"));
    h.let_output_arrive();
    cols
}

/// Prints `count` lines below what `session` shows, the first being `row`.
fn print_lines(h: &mut Harness, session: u32, cols: u16, row: usize, count: usize) {
    let lines: String = (row..row + count)
        .map(|row| format!("\r\n{}", screen_line(row as u32, cols)))
        .collect();
    h.shell_prints(session, lines.as_bytes());
}

/// Fails unless the line `row` is on screen.
fn check_line(h: &mut Harness, row: usize, cols: u16) {
    let line = screen_line(row as u32, cols);
    // Without its colour, as it is shown.
    let shown = line.split_once('m').expect("a colour first").1.trim();
    let texts = h.now().texts;
    assert!(
        texts.iter().any(|text| text.contains(shown)),
        "{shown:?} is not on screen: {texts:#?}"
    );
}

/// Stops unless the terminal's first line and `rows` rows of the session
/// list are drawn: a case that shows nothing would be cheap for that alone.
fn check_shown(h: &mut Harness, rows: usize) {
    let width = width_of(h, 1);
    check_line(h, 0, width);
    let probe = h.now();
    let shown = probe.panes.iter().find(|p| p.session == Some(1));
    let label = shown.expect("the first terminal's tab").label.clone();
    // The list lies between its filter and the workspaces below it.
    let top = h.find_text(LIST_TOP).max.y;
    let bottom = h.find_text(LIST_BOTTOM).min.y;
    let in_list = h.texts(&label);
    let in_list = in_list
        .iter()
        .filter(|at| at.min.y > top && at.max.y < bottom);
    let in_list = in_list.count();
    assert!(
        in_list >= rows,
        "{in_list} rows in the list are {label:?}, not {rows}"
    );
}

/// [`start`] with a screenful in its terminal; its width.
fn screenful(h: &mut Harness) -> u16 {
    start(h);
    fill(h, 1)
}

/// A terminal with a screenful; nothing happens.
fn idle(h: &mut Harness) -> Between {
    screenful(h);
    Box::new(|_, _| {})
}

/// A key each frame, and the shell's echo of the one before coming back.
fn typing(h: &mut Harness) -> Between {
    screenful(h);
    let mut held = None;
    Box::new(move |h, frame| {
        if let Some((key, char)) = held.take() {
            h.release(key);
            h.shell_prints(1, &[char]);
            h.let_output_arrive();
        }
        let char = TYPED[frame % TYPED.len()];
        let key = h.press_char(char::from(char));
        held = Some((key.expect("a key for it"), char));
    })
}

fn check_typing(h: &mut Harness, frames: usize) {
    let typed = h.typed(1);
    let expected: Vec<u8> = TYPED.iter().copied().cycle().take(frames).collect();
    assert_eq!(typed, expected, "every key reached the shell");
}

/// A terminal that prints all the time.
fn heavy_output(h: &mut Harness) -> Between {
    let cols = screenful(h);
    Box::new(move |h, frame| {
        let row = FIRST_LATER_ROW + frame * LINES_PER_FRAME;
        print_lines(h, 1, cols, row, LINES_PER_FRAME);
        h.let_output_arrive();
    })
}

fn check_heavy_output(h: &mut Harness, frames: usize) {
    let cols = width_of(h, 1);
    check_line(h, FIRST_LATER_ROW + frames * LINES_PER_FRAME - 1, cols);
}

/// Fifty tabs in the list, one of them on show: as many terminals as can
/// run, and new files for the rest.
///
/// Comes to rest only once all are open, which takes long with this many.
fn fifty_tabs(h: &mut Harness) -> Between {
    start(h);
    (MAX_SESSIONS..TABS).for_each(|_| h.key_now(NEW_FILE_CHORD, Key::N));
    for _ in 1..MAX_SESSIONS {
        // Apart, as the app starts only so many at once.
        h.advance(SPAWN_GAP);
        h.key_now(NEW_TERMINAL_CHORD, Key::N);
    }
    h.settle("the terminals", |p| p.sessions.len() == MAX_SESSIONS);
    fill(h, MAX_SESSIONS as u32);
    Box::new(|_, _| {})
}

/// Four splits, two by two, each with a full screen and a new line a frame.
fn four_terminals(h: &mut Harness) -> Between {
    start(h);
    h.key_now(SPLIT_CHORD, Key::Backslash);
    h.key_now(SPLIT_CHORD, Key::Minus);
    h.key_now(FOCUS_CHORD, Key::ArrowLeft);
    h.key_now(SPLIT_CHORD, Key::Minus);
    h.settle("four splits", |p| p.splits.len() == SPLITS as usize);
    let widths: Vec<u16> = (1..=SPLITS).map(|session| fill(h, session)).collect();
    Box::new(move |h, frame| {
        for (session, cols) in (1..).zip(&widths) {
            print_lines(h, session, *cols, FIRST_LATER_ROW + frame, 1);
        }
        h.let_output_arrive();
    })
}

fn check_four_terminals(h: &mut Harness, frames: usize) {
    assert_eq!(h.now().splits.len(), SPLITS as usize);
    for session in 1..=SPLITS {
        let cols = width_of(h, session);
        check_line(h, FIRST_LATER_ROW + frames - 1, cols);
    }
}
