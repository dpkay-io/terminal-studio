//! Inputs that come together: a press and a key, or two keys. Each is done
//! after the one before it (`typing_order`), and where one of them asks for
//! the next frame, that meets the key read there: the order in which what the
//! panes ask for is done, once they are drawn.

use egui::PointerButton;

use super::splits::{on_bar, place_of};
use super::tabs::in_bar;
use crate::app::features::panes::pty_resize::SETTLE;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Splits,
        &[
            (
                "a_split_by_the_bars_button_is_closed_by_the_next_key",
                split_then_closed,
            ),
            (
                "an_unsplit_by_the_bars_button_comes_before_the_next_keys_close",
                unsplit_then_closed,
            ),
            (
                "a_split_asked_after_a_tab_is_clicked_is_beside_that_tab",
                split_after_a_tab_click,
            ),
            (
                "a_numbered_tab_asked_after_a_click_is_of_the_split_clicked",
                numbered_after_a_click,
            ),
            ("split_by_key_after_the_bars_button", key_after_the_bar),
            (
                "a_restored_tab_picked_by_key_starts_in_that_frame",
                restored_by_key,
            ),
            ("try_again_starts_the_terminal_in_that_frame", tried_again),
        ],
    )
}

/// Lets go of the button held at `at` and presses the keys of `actions`, both
/// before one frame. A click is what the release makes of it, and the keys
/// wait for the frame after it.
fn click_as_keys_arrive(h: &mut Harness, at: egui::Pos2, actions: &[AppAction]) {
    h.move_to(at);
    h.probe();
    h.button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.shortcuts_at_once(actions);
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

/// The bar's split button asks for the next frame's split, and ⇧⌘W is read
/// in that frame: the split is made first, so the new terminal is the one
/// closed.
fn split_then_closed(h: &mut Harness) {
    h.start_in_alpha();
    let pane = place_of(h, 1);
    let to_the_right = on_bar(h, pane, "\u{229e}");
    click_as_keys_arrive(h, to_the_right, &[AppAction::CloseCurrentPane]);
    assert_eq!(sessions_in_splits(h), [vec![1]]);
    h.record("the new terminal closed again");
}

/// The bar's unsplit button and ⇧⌘W likewise: the split is left first, so the
/// tab shown where its tabs went is the one closed.
fn unsplit_then_closed(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.sessions.len() == 2);
    let pane = place_of(h, 2);
    let unsplit = on_bar(h, pane, "\u{22a1}");
    click_as_keys_arrive(h, unsplit, &[AppAction::CloseCurrentPane]);
    assert_eq!(sessions_in_splits(h), [vec![2]]);
    h.record("the tab kept in front closed");
}

/// A tab clicked in the tab bar, then a split asked by key: the new terminal
/// is beside the tab clicked and starts in its folder.
fn split_after_a_tab_click(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    h.start_in_alpha();
    let first = h.name_of(1);
    h.rename_tab(&first, "one");
    h.open_terminal();
    let elsewhere = h.work().join("alpha").join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("a folder");
    h.shell_goes_to(1, &elsewhere);
    let tab = in_bar(h, "one");
    click_as_keys_arrive(h, tab, &[AppAction::SplitHorizontal]);
    h.settle("two splits", |p| p.sessions.len() == 3);
    assert_eq!(sessions_in_splits(h), [vec![1, 2], vec![3]]);
    let p = h.probe();
    assert!(p.sessions[2].cwd.ends_with("elsewhere"), "{p:?}");
    let shown = p.splits[0].shows.and_then(|id| p.pane(id)?.session);
    assert_eq!(shown, Some(1));
    h.record("the tab clicked, then split beside it");
}

/// Another split's bar clicked, then a numbered tab asked by key: the number
/// is of the split clicked.
fn numbered_after_a_click(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.sessions.len() == 3);
    let left = place_of(h, 2);
    let bar = egui::Pos2::new(left.min.x + 20.0, left.max.y + 10.0);
    click_as_keys_arrive(h, bar, &[AppAction::SwitchToTab1]);
    let p = h.probe();
    let front = p.focused_pane.and_then(|id| p.pane(id)?.session);
    assert_eq!(front, Some(1), "the right split's first tab is session 3");
    h.record("the first tab of the split clicked");
}

/// The bar's split button asks for the next frame's split; a split key in
/// that frame is the one done.
fn key_after_the_bar(h: &mut Harness) {
    h.start_in_alpha();
    let pane = place_of(h, 1);
    let to_the_right = on_bar(h, pane, "\u{229e}");
    h.move_to(to_the_right);
    h.probe();
    h.button(PointerButton::Primary, true);
    h.button(PointerButton::Primary, false);
    h.shortcuts_at_once(&[AppAction::SplitVertical]);
    let p = h.probe();
    assert_eq!(p.splits.len(), 2);
    assert!(p.layout.contains('/'), "one above the other: {}", p.layout);
    h.record("one split, the key's way");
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
