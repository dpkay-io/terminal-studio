//! Inputs that come together: a press and a key in one slow frame, and clicks
//! close behind one another. Each is done in full after the one before it
//! (`typing_order`); where a click's work is put off a frame, the order in
//! which `apply_panes_drawn` does things shows.

use egui::{Event, Modifiers, PointerButton, Pos2};

use super::splits::{on_bar, place_of};
use super::tabs::in_bar;
use crate::app::features::panes::pty_resize::SETTLE;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

/// The split and unsplit buttons of a split's info bar.
const SPLIT_BUTTON: &str = "\u{229e}";
const UNSPLIT_BUTTON: &str = "\u{22a1}";

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Splits,
        &[
            (
                "a_split_key_after_the_split_button_splits_again",
                split_button_then_split,
            ),
            (
                "unsplit_after_the_split_button_takes_the_new_split_away",
                split_button_then_unsplit,
            ),
            (
                "a_split_key_after_the_unsplit_button_splits_what_is_left",
                unsplit_button_then_split,
            ),
            (
                "a_tab_clicked_right_after_the_split_button_is_gone_to_after_the_split",
                tab_click_after_the_split_button,
            ),
            (
                "a_restored_tab_picked_by_key_starts_in_that_frame",
                restored_by_key,
            ),
            ("try_again_starts_the_terminal_in_that_frame", tried_again),
        ],
    )
}

/// Lets go of the button on `glyph` of the bar of `session`'s split and
/// presses the chord of `action`, both before one frame.
fn bar_button_as_a_key_arrives(h: &mut Harness, session: u32, glyph: &str, action: AppAction) {
    let pane = place_of(h, session);
    let button = on_bar(h, pane, glyph);
    h.move_to(button);
    h.probe();
    h.button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.shortcuts_at_once(&[action]);
}

/// Alpha in two splits, side by side, the second focused.
fn two_splits(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.sessions.len() == 2);
}

/// The sessions of the tabs on screen or not, by their splits.
fn sessions_in_splits(h: &mut Harness) -> Vec<Vec<u32>> {
    let p = h.probe();
    let session = |id: &u32| p.pane(*id).and_then(|pane| pane.session);
    p.splits
        .iter()
        .map(|split| split.panes.iter().filter_map(session).collect())
        .collect()
}

/// The bar's split button and ⇧⌘- in one slow frame: both splits are made,
/// the button's first.
fn split_button_then_split(h: &mut Harness) {
    h.start_in_alpha();
    bar_button_as_a_key_arrives(h, 1, SPLIT_BUTTON, AppAction::SplitVertical);
    h.settle("three terminals", |p| p.sessions.len() == 3);
    assert_eq!(sessions_in_splits(h), [vec![1], vec![2], vec![3]]);
    h.record("split to the right, then down");
}

/// The split button and Unsplit likewise: the new split is the one that
/// goes, its terminal joining the old one.
fn split_button_then_unsplit(h: &mut Harness) {
    h.start_in_alpha();
    bar_button_as_a_key_arrives(h, 1, SPLIT_BUTTON, AppAction::Unsplit);
    h.settle("two terminals", |p| p.sessions.len() == 2);
    assert_eq!(sessions_in_splits(h), [vec![1, 2]]);
    let p = h.probe();
    let front = p.focused_pane.and_then(|id| p.pane(id)?.session);
    assert_eq!(front, Some(1));
    h.record("split, then back to one");
}

/// The unsplit button and ⇧⌘- likewise: the tabs are in one split before it
/// is split.
fn unsplit_button_then_split(h: &mut Harness) {
    two_splits(h);
    bar_button_as_a_key_arrives(h, 2, UNSPLIT_BUTTON, AppAction::SplitVertical);
    h.settle("a third terminal", |p| p.sessions.len() == 3);
    assert_eq!(sessions_in_splits(h), [vec![1, 2], vec![3]]);
    let p = h.probe();
    assert!(p.layout.contains('/'), "one above the other: {}", p.layout);
    h.record("unsplit, then split down");
}

/// The bar's split button, and a tab clicked before the next frame: that
/// frame makes the split first, beside the tab that was in front, so the new
/// terminal starts in its folder, then goes to the tab clicked.
fn tab_click_after_the_split_button(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    h.start_in_alpha();
    let first = h.name_of(1);
    h.rename_tab(&first, "one");
    h.open_terminal();
    let elsewhere = h.work().join("alpha").join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("a folder");
    h.shell_goes_to(1, &elsewhere);
    let pane = place_of(h, 2);
    let to_the_right = on_bar(h, pane, SPLIT_BUTTON);
    let tab = in_bar(h, "one");
    h.move_to(to_the_right);
    h.probe();
    h.button(PointerButton::Primary, true);
    // The button is let go and the tab pressed before one frame.
    h.send_button(PointerButton::Primary, false);
    press_at(h, tab, true);
    h.frame();
    press_at(h, tab, false);
    h.frame();
    assert_eq!(sessions_in_splits(h), [vec![1, 2], vec![3]]);
    let p = h.probe();
    let front = p.focused_pane.and_then(|id| p.pane(id)?.session);
    assert_eq!(front, Some(1), "the tab clicked has the keyboard");
    let new = &p.sessions[2].cwd;
    assert!(
        !new.ends_with("elsewhere"),
        "split beside the other tab: {new}"
    );
    h.record("split, then gone to the tab");
}

/// Presses or lets go of the pointer's button at `at`, moving it there,
/// without drawing.
fn press_at(h: &mut Harness, at: Pos2, pressed: bool) {
    h.send(Event::PointerMoved(at));
    h.send(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

/// After a restart the tab behind has not started. A key that goes to it
/// starts it in that frame, so the next one draws its terminal.
fn restored_by_key(h: &mut Harness) {
    restarted_with_a_tab_behind(h);
    h.shortcuts_at_once(&[AppAction::SwitchToTab1]);
    h.record_frame("the frame after the switch");
    h.settle("started", |p| p.sessions.len() == 2);
}

/// Alpha's two terminals after a restart: the tab in front has started.
fn restarted_with_a_tab_behind(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.restart();
    h.settle("the tab in front", |p| p.sessions.len() == 1);
}

/// "Try Again" on a terminal that could not be started is heeded before the
/// restored terminals on screen are started, so it runs in that frame; and
/// those are started before the panes are measured, so the size it is given
/// has settled `SETTLE` after that frame.
fn tried_again(h: &mut Harness) {
    h.start_in_alpha();
    h.break_shells();
    h.restart();
    h.settle("said so", |p| p.shows("could not be started"));
    h.bring_back_shells();
    let again = h.find_text("Try Again").center();
    h.move_to(again);
    h.probe();
    h.button(PointerButton::Primary, true);
    h.button(PointerButton::Primary, false);
    let p = h.now();
    assert_eq!(p.sessions.len(), 1, "started as it was asked");
    let started_at = p.sessions[0].size;
    h.advance(SETTLE);
    assert_ne!(h.now().sessions[0].size, started_at, "resized by now");
    h.record("at its pane's size");
}
