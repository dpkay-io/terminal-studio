//! Windows: a workspace in one of its own, what each does by itself, how they
//! come back, the main window's size and full screen, and quitting.

use egui::{vec2, Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Windows,
        &[
            ("a_window_of_its_own", a_window_of_its_own),
            ("working_in_the_second_window", working_in_the_second_window),
            ("taking_a_workspace_back", taking_a_workspace_back),
            ("windows_come_back", windows_come_back),
            ("size_and_full_screen", size_and_full_screen),
            ("resized_with_a_dialog_open", resized_with_a_dialog_open),
            ("a_second_window_zoomed", a_second_window_zoomed),
            ("quitting", quitting),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// The dialogs and the switcher stay in the middle and inside the window, and
/// what is under the mouse is highlighted, without the mouse moving again.
fn resized_with_a_dialog_open(h: &mut Harness) {
    h.start_in_alpha();
    let dialogs = [
        AppAction::OpenQuickSwitcher,
        AppAction::OpenSettings,
        AppAction::ToggleShortcutHelp,
    ];
    for dialog in dialogs {
        h.press_shortcut(dialog);
        for size in [vec2(700.0, 420.0), vec2(1180.0, 760.0)] {
            h.resize_window(size);
            h.record(&format!("{dialog:?} in {} by {}", size.x, size.y));
        }
        h.escape();
    }
}

/// A second window keeps the size the user gives it, zoomed or not.
fn a_second_window_zoomed(h: &mut Harness) {
    two_windows(h);
    h.press_shortcut(AppAction::ZoomWindowOut);
    h.record("zoomed out");
    h.resize_window(vec2(900.0, 600.0));
    h.record("and made smaller");
    h.press_shortcut(AppAction::ZoomWindowReset);
    h.record("back to its usual size");
}

/// The workspaces alpha and beta, with beta in a second window that has the
/// keyboard.
pub(super) fn two_windows(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
}

/// Opening a workspace in its own window: each window's keys reach its own
/// terminal.
fn a_window_of_its_own(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Secondary);
    h.record("a card's menu");
    h.click_text("Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.record("beta in a window of its own, no tab in it yet");
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.record("a terminal in it");

    h.type_text("to beta");
    h.focus_window(1);
    h.type_text("to alpha");
    assert_eq!(h.typed(1), b"to alpha");
    assert_eq!(h.typed(2), b"to beta");

    // The card of a workspace that has its window brings that one forward.
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.type_text(" again");
    assert_eq!(
        h.typed(2),
        b" again",
        "its card brought that window forward"
    );
    h.record("its card clicked in the first window");
    h.focus_window(1);
    h.card_menu("beta", "Focus window");
    h.type_text("!");
    assert_eq!(h.typed(2), b"!", "and so did its menu");
}

/// Tabs, splits, renaming, dragging, a file and files from the system, all in
/// the second window.
fn working_in_the_second_window(h: &mut Harness) {
    two_windows(h);
    h.key(CHORD, Key::N);
    h.settle("a second terminal there", |p| p.sessions.len() == 3);
    h.shell_prints(2, b"\x1b]0;first\x07");
    h.shell_prints(3, b"\x1b]0;second\x07");
    h.key(CHORD, Key::Backslash);
    h.settle("a split there", |p| p.sessions.len() == 4);
    h.record("tabs and a split in the second window");

    let from = h.in_list("first");
    let to = Pos2::new(870.0, 400.0);
    h.drag_and_hold(from, to);
    h.record("a tab dragged there");
    h.button(PointerButton::Primary, false);
    h.record("and dropped");

    let note = h.write_file("beta/seen.txt", "seen");
    h.drop_files(Pos2::new(600.0, 14.0), &[note]);
    h.settle("the file opened there", |p| p.panes.len() == 5);
    h.record("a file dropped on it");

    // Ctrl+Tab from the editor, which keeps the other keys to itself.
    h.type_text("edit ");
    h.key(Modifiers::CTRL, Key::Tab);
    h.type_text("back");
    let typed: Vec<u8> = [2, 3, 4].iter().flat_map(|&s| h.typed(s)).collect();
    assert_eq!(typed, b"back");
    h.key(Harness::history_modifiers(), Key::OpenBracket);
    h.record("back to the editor it came from");
    assert!(h.typed(1).is_empty(), "nothing reached the first window");
}

/// A workspace comes back to the main window, from its card or by closing its
/// window.
fn taking_a_workspace_back(h: &mut Harness) {
    two_windows(h);
    h.focus_window(1);
    h.card_menu("beta", "Open here");
    h.settle("one window again", |p| p.extra_windows.is_empty());
    h.record("taken back from its card");

    h.card_menu("beta", "Open in new window");
    h.settle("a window again", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.close_window();
    h.settle("closed", |p| p.extra_windows.is_empty());
    h.record("taken back by closing its window");
    let p = h.probe();
    assert_eq!((p.sessions.len(), p.panes.len()), (2, 2), "nothing closed");
    h.focus_window(1);
    h.type_text("here");
    let typed: Vec<u8> = [1, 2].iter().flat_map(|&s| h.typed(s)).collect();
    assert_eq!(typed, b"here", "a terminal has the keyboard");
}

/// Both windows, their tabs and splits after the app starts again.
fn windows_come_back(h: &mut Harness) {
    two_windows(h);
    h.key(CHORD, Key::Backslash);
    h.settle("a split there", |p| p.sessions.len() == 3);
    h.shell_prints(3, b"output of the second window\r\n");
    h.record("before");
    h.restart();
    h.settle("both windows", |p| p.extra_windows.len() == 1);
    h.record("the first window again");
    h.focus_window(2);
    h.record("the second window again");
}

/// The window made small and large, and full screen.
fn size_and_full_screen(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    h.resize_window(vec2(700.0, 450.0));
    h.settle("smaller grids", |p| p.sessions[0].size.0 < 52);
    h.record("small");
    h.resize_window(vec2(1600.0, 1000.0));
    h.settle("larger grids", |p| p.sessions[0].size.0 > 52);
    h.record("large");

    let full = if cfg!(target_os = "macos") {
        (Modifiers::CTRL.plus(Modifiers::COMMAND), Key::F)
    } else {
        (Modifiers::NONE, Key::F11)
    };
    h.key(full.0, full.1);
    h.record("full screen");
    h.key(full.0, full.1);
    h.record("a window again");
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// Closing the main window asks first, whichever way it is answered.
fn quitting(h: &mut Harness) {
    two_windows(h);
    h.focus_window(1);
    h.close_window();
    assert!(h.probe().dialog("quit"));
    h.record("asked whether to quit");
    h.click_text("Cancel");
    assert!(h.probe().running);
    h.close_window();
    h.key(Modifiers::NONE, Key::Escape);
    assert!(!h.probe().dialog("quit"), "Escape keeps it running");
    h.close_window();
    h.click_text("Quit");
    h.settle("gone", |p| !p.running);
}
