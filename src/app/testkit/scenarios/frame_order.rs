//! Several things asked for before one frame: the order in which what the
//! panes ask for is done, once they are drawn.

use egui::PointerButton;

use super::same_frame::editing;
use super::splits::{on_bar, place_of};
use super::tabs::{in_bar, tabs};
use crate::app::features::panes::pty_resize::SETTLE;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Splits,
        &[
            ("split_and_closed_at_once", split_and_closed),
            ("split_and_unsplit_at_once", split_and_unsplit),
            ("unsplit_and_closed_at_once", unsplit_and_closed),
            ("a_tab_clicked_as_its_split_is_split", tab_clicked_as_split),
            (
                "a_numbered_tab_asked_as_another_split_is_clicked",
                numbered_as_clicked,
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

/// Holds the button down at `at`, and lets it go before the frame that gets
/// the keys of `actions` too. A click is what the release makes of it, and
/// typed input never shares a frame with a press (`typing_order`).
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

/// Alpha with a file in an editor that has the keyboard. Only an editor
/// hands a frame several layout keys at once: a terminal keeps what follows
/// the first for the next frame.
fn layout_keys_at_once(h: &mut Harness, actions: &[AppAction]) {
    editing(h, "story.txt");
    h.shortcuts_at_once(actions);
}

/// A split and ⇧⌘W before one frame: the split is made first, so the new
/// terminal is the one closed.
fn split_and_closed(h: &mut Harness) {
    layout_keys_at_once(
        h,
        &[AppAction::SplitHorizontal, AppAction::CloseCurrentPane],
    );
    assert_eq!(sessions_in_splits(h), [vec![1]]);
    assert_eq!(h.probe().panes.len(), 2, "the editor is still there");
    h.record("the new terminal closed again");
}

/// A split and Unsplit before one frame: the split is made first, and the
/// split that was focused then joins it.
fn split_and_unsplit(h: &mut Harness) {
    layout_keys_at_once(h, &[AppAction::SplitHorizontal, AppAction::Unsplit]);
    let p = h.probe();
    assert_eq!((p.splits.len(), p.panes.len()), (1, 3));
    h.record("one split with all three");
}

/// Unsplit and ⇧⌘W before one frame: the split is left first, so the tab
/// shown where its tabs went is the one closed.
fn unsplit_and_closed(h: &mut Harness) {
    editing(h, "story.txt");
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.splits.len() == 2);
    h.press_shortcut(AppAction::FocusPrevGroup);
    h.shortcuts_at_once(&[AppAction::Unsplit, AppAction::CloseCurrentPane]);
    assert_eq!(sessions_in_splits(h), [vec![1]]);
    assert_eq!(h.probe().panes.len(), 2, "the editor is still there");
    h.record("the tab kept in front closed");
}

/// A tab clicked in the tab bar in the frame that splits: the split is made
/// first, beside the tab that was in front, so the new terminal starts in its
/// folder; the click then brings its own split back into focus.
fn tab_clicked_as_split(h: &mut Harness) {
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
    let p = h.probe();
    assert_eq!(p.splits.len(), 2);
    assert!(!p.sessions[2].cwd.ends_with("elsewhere"), "{p:?}");
    assert_eq!(tabs(h).1, "one");
    h.record("split, then gone to the tab clicked");
}

/// A numbered tab asked for by key in the frame that clicks another split's
/// bar: the key wins over the click.
fn numbered_as_clicked(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.splits.len() == 2);
    h.open_terminal();
    let left = place_of(h, 1);
    let bar = egui::Pos2::new(left.min.x + 20.0, left.max.y + 10.0);
    click_as_keys_arrive(h, bar, &[AppAction::SwitchToTab1]);
    let p = h.probe();
    let front = p.focused_pane.and_then(|id| p.pane(id)?.session);
    assert_eq!(front, Some(2));
    h.record("the key's tab, in its split");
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
