//! Closing and quitting at awkward moments: with nothing open, while a tab's
//! text, diff or picker answer is still on its way, and across windows.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use super::git_steps::open_git;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("quitting_with_nothing_open", quitting_with_nothing_open),
            ("closing_a_zoomed_tab", closing_a_zoomed_tab),
            (
                "a_split_asked_for_after_the_last_tab_went",
                split_after_the_last_tab,
            ),
            ("closed_before_it_was_read", closed_before_it_was_read),
            ("closed_while_git_reads_it", closed_while_git_reads),
            (
                "closed_while_asking_where_to_save",
                closed_while_asking_where_to_save,
            ),
            ("a_split_with_no_shell_to_start", a_split_with_no_shell),
            ("a_tab_closed_as_it_is_gone_to", closed_as_it_is_gone_to),
            (
                "a_shell_that_exits_in_another_window",
                exits_in_another_window,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const NEW_FILE: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
/// Longer than the wait for a second click on a changed file.
const DOUBLE_CLICK: Duration = Duration::from_millis(350);

/// Clicks without waiting for anything, so what the click starts is still
/// under way afterwards.
fn click_now(h: &mut Harness, at: egui::Pos2) {
    h.move_to(at);
    h.button(PointerButton::Primary, true);
    h.button(PointerButton::Primary, false);
}

fn quitting_with_nothing_open(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::W);
    h.settle("no tab left", |p| p.panes.is_empty());
    h.record("nothing open");
    // Only New terminal's chord is heard with no tab: see
    // docs/restructure/bugs.md.
    h.press_shortcut(AppAction::CommandPalette);
    assert!(h.probe().dialogs.is_empty());
    h.close_window();
    // Nothing would be lost, so nothing is asked.
    assert!(!h.probe().running, "it quit at once");
}

/// The palette stays open when the last shell exits under it; the split
/// picked in it then has nothing to split.
fn split_after_the_last_tab(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("split horizontal");
    h.shell_exits(1);
    h.settle("no tab left", |p| p.panes.is_empty());
    h.enter();
    let p = h.probe();
    assert!(p.panes.is_empty() && p.splits.iter().all(|s| s.panes.is_empty()));
    assert!(p.dialogs.is_empty());
    h.record("nothing to split");
}

fn closing_a_zoomed_tab(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    h.settle("two splits", |p| p.sessions.len() == 2);
    h.press_shortcut(AppAction::ZoomPane);
    let p = h.probe();
    assert_eq!(p.zoomed, p.focused_pane);
    assert!(p.zoomed.is_some());
    h.key(CHORD, Key::W);
    h.settle("one split", |p| p.splits.len() == 1);
    assert_eq!(h.probe().zoomed, None, "forgotten with its tab");
    h.record("the zoomed tab closed");
}

fn closed_before_it_was_read(h: &mut Harness) {
    h.write_file("alpha/late.txt", "read too late\n");
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} late.txt");
    // The ✖ of the split's bar, which stays where it is.
    let close = h.find_text("\u{2716}").center();
    click_now(h, entry);
    assert_eq!(h.now().panes.len(), 2, "open, its text on the way");
    click_now(h, close);
    h.settle("closed", |p| p.panes.len() == 1);
    assert!(!h.probe().shows("read too late"));
    h.record("closed before its text came");
}

fn closed_while_git_reads(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "once\n")]);
    h.write_file("alpha/story.txt", "twice\n");
    open_git(h);
    let file = h.in_panel("story.txt");

    click_now(h, file);
    h.advance(DOUBLE_CLICK);
    assert_eq!(h.now().panes.len(), 2, "the diff's tab, still loading");
    h.key_now(CHORD, Key::W);
    h.settle("closed", |p| p.panes.len() == 1);
    assert!(!h.probe().shows("twice"));
    h.record("closed while git read it");

    // Git answers between the frame that closes the tab and the next one.
    click_now(h, file);
    h.advance(DOUBLE_CLICK);
    let held = h.press_down_now(CHORD, Key::W);
    h.work_unseen();
    h.release_key(held, Key::W);
    h.settle("closed", |p| p.panes.len() == 1);
    assert!(!h.probe().shows("twice"));
    h.record("closed just before git answered");

    // Closed and asked for again: two answers come, the tab takes one.
    click_now(h, file);
    h.advance(DOUBLE_CLICK);
    h.key_now(CHORD, Key::W);
    click_now(h, file);
    h.advance(DOUBLE_CLICK);
    h.settle("the diff", |p| p.shows("twice"));
    assert_eq!(h.probe().panes.len(), 2);
    h.record("asked for again while the first answer was on its way");
}

fn closed_while_asking_where_to_save(h: &mut Harness) {
    h.start_in_alpha();
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.type_text("never kept");
    // Where the dialog's buttons will be.
    h.key(CHORD, Key::W);
    let discard = h.in_dialog("Don't Save");
    h.escape();
    let target = h.work().join("alpha/picked.txt");
    h.answer_picker(std::slice::from_ref(&target));
    h.key_now(Modifiers::COMMAND, Key::S);
    h.key_now(CHORD, Key::W);
    click_now(h, discard);
    assert_eq!(h.now().panes.len(), 1, "closed before the answer");
    h.settle("closed", |p| p.panes.len() == 1);
    assert_eq!(h.asked().len(), 1, "the picker was asked once");
    assert!(!target.exists(), "discarded, so not written");
    h.record("discarded while the picker was open");
}

fn a_split_with_no_shell(h: &mut Harness) {
    h.start_in_alpha();
    h.break_shells();
    h.key(CHORD, Key::Backslash);
    let p = h.probe();
    assert_eq!((p.splits.len(), p.sessions.len()), (1, 1));
    h.record("nothing to split with");
}

/// The main window goes to beta's tab, in its own window, in the very frame
/// that window closes it.
fn closed_as_it_is_gone_to(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.shell_prints(2, b"\x1b]0;bee\x07");
    h.settle("its name", |p| p.shows("bee"));
    h.focus_window(1);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    let bee = h.in_dialog("bee");
    h.move_to(bee);
    h.button(PointerButton::Primary, true);
    h.press_in_window(2, CHORD, Key::W);
    h.button(PointerButton::Primary, false);
    h.settle("closed", |p| p.panes.len() == 1);
    let p = h.probe();
    assert_eq!(p.sessions.len(), 1);
    assert_eq!(p.extra_windows.len(), 1);
    h.record("gone before the window could show it");
}

fn exits_in_another_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.shell_exits(2);
    h.settle("its tab gone", |p| p.sessions.len() == 1);
    // Today's behaviour, the other window taking the main one's terminal: see
    // docs/restructure/bugs.md.
    assert_eq!(h.probe().extra_windows, [("beta".to_string(), Some(0))]);
    h.record("the other window's shell has ended");
}
