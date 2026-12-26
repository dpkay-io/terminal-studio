//! The pointer at and past a terminal's edges: outside it while its program
//! asks for the mouse, double clicks on the part of a cell left over at the
//! right and the bottom, links pointed at from elsewhere, and the pointer where
//! a terminal would be that the list's filter hides.

use egui::{pos2, Event, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("the_mouse_outside_a_program_that_asks_for_it", outside),
            ("double_clicks_on_what_is_left_over", left_over),
            ("links_pointed_at_from_elsewhere", links_from_elsewhere),
            ("copy_with_nothing_selected", copy_with_nothing_selected),
            ("a_terminal_the_filter_hides", hidden_by_the_filter),
        ],
    )
}

/// In the session list, under its rows.
const OUTSIDE: Pos2 = Pos2::new(90.0, 400.0);
/// In the terminal, on its first line.
const INSIDE: Pos2 = Pos2::new(300.0, 38.0);
/// In the middle of the window, where the terminal would be.
const IN_THE_MIDDLE: Pos2 = Pos2::new(600.0, 300.0);

fn outside(h: &mut Harness) {
    h.start_in_alpha();
    // Clicks, and movement with or without a button, in the SGR form.
    h.shell_prints(1, b"\x1b[?1000h\x1b[?1003h\x1b[?1006h");
    h.move_to(INSIDE);
    h.probe();
    h.typed(1);
    h.move_to(OUTSIDE);
    h.button(PointerButton::Primary, true);
    h.move_to(OUTSIDE + egui::vec2(5.0, 5.0));
    h.button(PointerButton::Primary, false);
    h.probe();
    assert_eq!(h.typed(1), b"", "nothing outside is reported");
    h.record("moved and clicked outside");
    h.click(INSIDE, PointerButton::Primary);
    h.probe();
    assert!(h.typed(1).starts_with(b"\x1b[<"), "inside it is");
}

/// The text area is not a whole number of cells: its last strip at the right
/// and at the bottom belongs to no cell of the screen.
fn left_over(h: &mut Harness) {
    h.start_showing("words here");
    let area = h.probe().panes[0].rect.expect("one window");
    h.copy("as it was");
    for (at, step) in [
        // Inside the text area, right of its last whole cell.
        (pos2(area.right() - 9.5, INSIDE.y), "past the last column"),
        (pos2(INSIDE.x, 776.0), "below the last row"),
    ] {
        h.double_click(at);
        // Before copying, which clears a selection.
        h.record(step);
        h.key(Modifiers::COMMAND, egui::Key::C);
        assert_eq!(h.clipboard(), "as it was", "nothing was selected {step}");
    }
    // A word is selected by the same two clicks on it.
    let word = h.find_text("words here").left_center() + egui::vec2(10.0, 0.0);
    h.double_click(word);
    h.key(Modifiers::COMMAND, egui::Key::C);
    assert_eq!(h.clipboard(), "words");
}

fn links_from_elsewhere(h: &mut Harness) {
    h.write_file("alpha/notes.md", "read me\n");
    h.start_showing("see https://example.com/page and notes.md\r\n");
    h.settle("the file in the panel", |p| p.shows("read me"));
    let line = "see https://example.com/page and notes.md";
    let url = h.at_char(line, 10);
    h.asked();
    h.hold(Modifiers::COMMAND);
    h.move_to(url);
    h.record("over the link: underlined");
    h.move_to(OUTSIDE);
    h.record("elsewhere: not");
    h.click(OUTSIDE, PointerButton::Primary);
    // The pointer leaves in the frame that brings the release.
    h.move_to(url);
    h.button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.send(Event::PointerGone);
    h.frame();
    h.hold(Modifiers::NONE);
    assert_eq!(h.asked(), [""; 0], "nothing was opened");
    assert_eq!(h.probe().panes.len(), 1);
    h.hold(Modifiers::COMMAND);
    h.click(url, PointerButton::Primary);
    assert_eq!(h.asked().len(), 1, "on the link it opens");
}

/// Off macOS the key that copies is also the one that interrupts, when there
/// is nothing to copy.
fn copy_with_nothing_selected(h: &mut Harness) {
    h.start_in_alpha();
    // The console of Windows can take the very first key for itself when it is
    // the one that interrupts.
    h.type_text("a");
    h.send(Event::Copy);
    h.frame();
    let typed: &[u8] = if cfg!(target_os = "macos") {
        b"a"
    } else {
        b"a\x03"
    };
    assert_eq!(h.typed(1), typed);
    h.record("Copy with nothing selected");
}

/// The filter hides the only tab, and the middle says so. The hidden terminal
/// gets no mouse, but keeps the keyboard: see docs/restructure/bugs.md.
fn hidden_by_the_filter(h: &mut Harness) {
    h.start_in_alpha();
    let filter = h.find_text("All Workspaces").center();
    h.choose(filter, "Other");
    assert!(h.probe().shows("No sessions match the current filter"));
    for (program, step) in [
        (
            b"\x1b[?1000h\x1b[?1003h\x1b[?1006h",
            "with a program that asks for the mouse",
        ),
        (b"\x1b[?1000l\x1b[?1003l\x1b[?1006l", "without one"),
    ] {
        h.shell_prints(1, program);
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            h.click(IN_THE_MIDDLE, button);
        }
        h.scroll(IN_THE_MIDDLE, egui::vec2(0.0, 3.0), MouseWheelUnit::Line);
        assert_eq!(h.typed(1), b"", "no mouse {step}");
        assert!(!h.probe().shows("Select All"), "and no menu {step}");
        h.record(step);
    }
    h.type_text("unseen");
    h.enter();
    assert_eq!(h.typed(1), b"unseen\r", "typed and run");
}
