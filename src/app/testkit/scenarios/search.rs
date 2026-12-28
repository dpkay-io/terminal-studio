//! The searches: within a terminal and a document, for a file by name and
//! across every session. The filter boxes of the side panels are with their
//! lists.

use egui::{Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Probe, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Search,
        &[
            ("finding_in_a_terminal", finding_in_a_terminal),
            ("finding_in_a_narrow_split", finding_in_a_narrow_split),
            ("finding_in_a_file", finding_in_a_file),
            ("finding_a_file_by_name", finding_a_file_by_name),
            ("going_to_a_result_by_mouse", going_to_a_result_by_mouse),
            ("the_session_filter_by_key", the_session_filter_by_key),
        ],
    )
}

const BAR_BOTTOM: f32 = 100.0;
const SHIFT: Modifiers = Modifiers::SHIFT;
/// A point of the terminal outside every dialog that is not full screen.
pub(super) const OUTSIDE: Pos2 = Pos2::new(230.0, 700.0);

pub(super) fn down(h: &mut Harness) {
    h.key(Modifiers::NONE, Key::ArrowDown);
}

/// How often `count` is on screen: once, while the search says it.
pub(super) fn says(h: &mut Harness, count: &str) -> usize {
    h.texts(count).len()
}

/// Clicks an arrow of the search bar, which is at the top of its pane: the
/// same glyphs head the sections of the side panels.
fn click_in_bar(h: &mut Harness, arrow: &str) {
    let found = h.texts(arrow);
    let in_bar = found.iter().find(|r| r.min.y < BAR_BOTTOM);
    let at = in_bar.expect("an arrow of the search bar").center();
    h.click(at, PointerButton::Primary);
}

/// The bug: the box was four points wide, or reached into the split beside
/// it. Without room for the count, a red edge says that nothing was found.
fn finding_in_a_narrow_split(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.press_shortcut(AppAction::SplitVertical);
    h.settle("a split", |p| p.splits.len() == 2);
    h.tile_window(egui::vec2(520.0, 700.0));
    h.show(3, "a needle\r\n");
    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("needle");
    assert_eq!(says(h, "1/1"), 0, "no room for it");
    h.record("found, in a box that fits its split");
    h.type_text("s");
    h.record("nothing found");
}

fn finding_in_a_terminal(h: &mut Harness) {
    h.start_in_alpha();
    let filler: String = (1..=60).map(|n| format!("line {n}\r\n")).collect();
    h.show(
        1,
        &format!("first needle\r\n{filler}second needle\r\nthird needle \u{1f525}\r\nts$ "),
    );
    h.press_shortcut(AppAction::SearchTerminal);
    assert!(h.dialog_open("find in terminal"));
    h.record("the search box");
    h.type_text("needle");
    assert_eq!(says(h, "1/3"), 1);
    assert!(h.probe().sessions[0].scrolled_back > 0, "up to the first");
    h.record("the first match, scrolled to");
    h.enter();
    assert_eq!(says(h, "2/3"), 1);
    assert_eq!(h.probe().sessions[0].scrolled_back, 0);
    h.record("the second");
    h.key(Modifiers::NONE, Key::F3);
    assert_eq!(says(h, "3/3"), 1);
    h.enter();
    assert_eq!(says(h, "1/3"), 1, "round to the first");
    h.key(SHIFT, Key::Enter);
    assert_eq!(says(h, "3/3"), 1, "and back round");
    h.key(SHIFT, Key::F3);
    assert_eq!(says(h, "2/3"), 1);
    click_in_bar(h, "\u{25bc}");
    assert_eq!(says(h, "3/3"), 1);
    click_in_bar(h, "\u{25b2}");
    assert_eq!(says(h, "2/3"), 1);

    h.type_text(" \u{1f525}");
    assert_eq!(says(h, "1/1"), 1, "an emoji is searched for too");
    h.type_text("x");
    assert_eq!(says(h, "0/0"), 1);
    h.record("nothing found");
    assert!(h.typed(1).is_empty(), "the shell heard none of it");

    h.escape();
    assert!(!h.dialog_open("find in terminal"));
    assert!(h.typed(1).is_empty(), "nor the Escape");
    h.record("closed");
    h.type_text("ls");
    assert_eq!(h.typed(1), b"ls", "the keyboard is back");

    h.press_shortcut(AppAction::SearchTerminal);
    assert!(h.dialog_open("find in terminal"));
    assert_eq!(says(h, "0/0"), 0, "an empty box again");
    h.press_shortcut(AppAction::SearchTerminal);
    assert!(
        !h.dialog_open("find in terminal"),
        "the chord closes it too"
    );
}

fn finding_in_a_file(h: &mut Harness) {
    let text = "a needle\nhay\nneedle and needle\n";
    h.write_file("alpha/stack.txt", text);
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} stack.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("hay"));

    h.press_shortcut(AppAction::SearchTerminal);
    assert!(h.dialog_open("find in text"));
    h.type_text("needle");
    assert_eq!(says(h, "1/3"), 1);
    h.record("the matches of a file");
    h.enter();
    assert_eq!(says(h, "2/3"), 1);
    h.key(SHIFT, Key::Enter);
    assert_eq!(says(h, "1/3"), 1);
    click_in_bar(h, "\u{25bc}");
    assert_eq!(says(h, "2/3"), 1);
    click_in_bar(h, "\u{25b2}");
    assert_eq!(says(h, "1/3"), 1);
    h.type_text("s");
    assert_eq!(says(h, "0/0"), 1);
    let editor = |h: &mut Harness| h.probe().panes[1].unsaved;
    assert!(!editor(h), "nothing was typed into the file");

    h.escape();
    assert!(!h.dialog_open("find in text"));
    h.record("closed");
    h.press_shortcut(AppAction::SearchTerminal);
    h.press_shortcut(AppAction::SearchTerminal);
    assert!(!h.dialog_open("find in text"), "the chord closes it too");
    let saved = std::fs::read_to_string(h.work().join("alpha/stack.txt"));
    assert_eq!(saved.expect("the file"), text);
}

/// Whether some text on screen is `text` and nothing more.
fn says_so(p: &Probe, text: &str) -> bool {
    p.texts.iter().any(|shown| shown.trim() == text)
}

/// The files of alpha that the finder looks through.
const FILES: [(&str, &str); 3] = [
    ("alpha/apple.txt", "an apple\n"),
    ("alpha/grape.txt", "a grape\n"),
    ("alpha/pear.txt", "a pear\n"),
];

fn finding_a_file_by_name(h: &mut Harness) {
    for (name, text) in FILES {
        h.write_file(name, text);
    }
    h.start_in_alpha();
    h.press_shortcut(AppAction::OpenFileFinder);
    assert!(h.dialog_open("palette"));
    h.record("nothing typed, no recent file");
    // "apple" begins with it and "grape" only holds it, so their order is
    // the finder's and not the folder's; "pear" does not match.
    h.type_text("ap");
    // The tree says "\u{2261} apple.txt": the name alone is the finder's.
    h.settle("the files found", |p| says_so(p, "apple.txt"));
    h.record("the files found by name");
    assert!(h.typed(1).is_empty());

    down(h);
    h.enter();
    assert!(!h.dialog_open("palette"));
    h.settle("the second in an editor", |p| p.panes.len() == 2);
    assert_eq!(h.probe().panes[1].label, "grape.txt", "the second found");

    h.press_shortcut(AppAction::OpenFileFinder);
    h.record("the file just opened is a recent one");
    h.enter();
    assert_eq!(h.probe().panes.len(), 2, "it is open already");

    h.press_shortcut(AppAction::OpenFileFinder);
    h.type_text("pear");
    h.settle("the file found", |p| says_so(p, "pear.txt"));
    let found = h.find_text("pear.txt").center();
    h.click(found, PointerButton::Primary);
    assert!(!h.dialog_open("palette"));
    h.settle("it in an editor", |p| p.panes.len() == 3);
    assert_eq!(h.probe().panes[2].label, "pear.txt");

    h.press_shortcut(AppAction::OpenFileFinder);
    // One that no tab holds, so that only the finder names it alone.
    h.type_text("apple");
    h.settle("the file found", |p| says_so(p, "apple.txt"));
    h.asked();
    h.key(Modifiers::COMMAND, Key::Enter);
    let asked = h.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].ends_with("apple.txt"), "{asked:?}");
    assert_eq!(h.probe().panes.len(), 3, "opened outside the app only");
    assert!(!h.dialog_open("palette"), "which closes the finder");

    h.press_shortcut(AppAction::OpenFileFinder);
    h.type_text("zzz");
    h.settle("nothing", |p| p.shows("No matching files"));
    h.record("no file of that name");
    h.enter();
    assert!(h.dialog_open("palette"), "nothing to open");
    h.escape();
    assert!(!h.dialog_open("palette"));
    h.press_shortcut(AppAction::OpenFileFinder);
    h.click(OUTSIDE, PointerButton::Primary);
    assert!(!h.dialog_open("palette"), "a click outside closes it");
    h.press_shortcut(AppAction::OpenFileFinder);
    h.press_shortcut(AppAction::OpenFileFinder);
    assert!(!h.dialog_open("palette"), "and so does the chord");
    assert!(h.typed(1).is_empty());
}

/// The keyboard's way through the results is with the session list.
fn going_to_a_result_by_mouse(h: &mut Harness) {
    const BOX: &str = "Search in all sessions\u{2026}";
    h.start_in_alpha();
    h.open_terminal();
    h.show(1, "the needle is here\r\n");
    h.show(2, "nothing to see\r\n");
    h.press_shortcut(AppAction::SearchAllSessions);
    // The box does not take the keyboard by itself, see
    // docs/restructure/bugs.md: it is clicked before anything is typed.
    h.click_text(BOX);
    h.type_text("needle");
    h.settle("the match", |p| p.shows("1 match"));
    h.record("a line of a session that is not in front");
    let line = h.in_list_starting("the needle");
    h.click(line, PointerButton::Primary);
    assert!(!h.dialog_open("search everywhere"));
    let first = h.probe().panes[0].id;
    assert_eq!(h.probe().focused_pane, Some(first));

    h.press_shortcut(AppAction::SearchAllSessions);
    assert_eq!(says(h, "1 match"), 0, "it starts over");
    h.press_shortcut(AppAction::SearchAllSessions);
    assert!(!h.dialog_open("search everywhere"), "the chord closes it");
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// The filter of the session list, reached and left by key.
fn the_session_filter_by_key(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::ToggleLeftSidebar);
    h.press_shortcut(AppAction::FocusSessionSearch);
    assert!(h.probe().left_panel);
    h.type_text("zz");
    assert!(h.probe().shows("zz"));
    h.record("the list shown and filtered");

    h.press_shortcut(AppAction::FocusTerminal);
    h.type_text("q");
    assert!(!h.probe().shows("zzq"), "the filter is as it was");
    assert_eq!(h.typed(1), b"q");
    h.record("typed after asking for the terminal");
}
