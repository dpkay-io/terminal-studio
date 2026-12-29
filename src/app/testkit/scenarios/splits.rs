//! Splits: making, sizing, turning and closing them, the bars each one has,
//! and the zoom of one of them and of the window.

use egui::{vec2, Key, Modifiers, PointerButton, Pos2, Rect};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Splits,
        &[
            ("splitting_and_moving_around", splitting_and_moving_around),
            ("resizing_and_flipping", resizing_and_flipping),
            (
                "a_divider_let_go_before_a_frame_is_drawn",
                divider_let_go_at_once,
            ),
            ("unsplitting", unsplitting),
            ("tab_bar_and_info_bar", tab_bar_and_info_bar),
            ("zooming", zooming),
            ("headers_and_moving_tabs", headers_and_moving_tabs),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const GROUPS: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);
const MOVE: Modifiers = GROUPS.plus(Modifiers::SHIFT);
const UNSPLIT: Modifiers = CHORD.plus(Modifiers::ALT);

/// Two splits side by side, the right one with the keyboard.
fn side_by_side(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    h.settle("two splits", |p| p.splits.len() == 2);
}

/// What `glyph`'s button is on the info bar of the split showing `pane`.
pub(super) fn on_bar(h: &mut Harness, pane: Rect, glyph: &str) -> Pos2 {
    let found = h.texts(glyph);
    let button = found
        .iter()
        .find(|r| pane.x_range().contains(r.center().x) && r.center().x > 180.0);
    let button = button.unwrap_or_else(|| panic!("no {glyph:?} on that bar: {found:?}"));
    button.center()
}

/// Where the pane with `session`'s terminal is.
pub(super) fn place_of(h: &mut Harness, session: u32) -> Rect {
    let p = h.probe();
    let pane = p.panes.iter().find(|pane| pane.session == Some(session));
    pane.and_then(|pane| pane.rect).expect("it is on screen")
}

/// The session that has the keyboard.
fn focused_session(h: &mut Harness) -> u32 {
    let p = h.probe();
    let pane = p.focused_pane.and_then(|id| p.pane(id));
    pane.and_then(|pane| pane.session).expect("a terminal")
}

/// Splitting by key and by the info bar, moving the keyboard between splits
/// and tabs between splits.
fn splitting_and_moving_around(h: &mut Harness) {
    side_by_side(h);
    h.record("split to the side by key");
    h.key(CHORD, Key::Minus);
    h.settle("three splits", |p| p.splits.len() == 3);
    let right = place_of(h, 3);
    let split_down = on_bar(h, right, "\u{229f}");
    h.click(split_down, PointerButton::Primary);
    h.settle("four splits", |p| p.splits.len() == 4);
    let left = place_of(h, 1);
    let split_right = on_bar(h, left, "\u{229e}");
    h.click(split_right, PointerButton::Primary);
    h.settle("five splits", |p| p.splits.len() == 5);
    h.record("split again, by key and by the bar");

    assert_eq!(focused_session(h), 5);
    h.key(GROUPS, Key::ArrowLeft);
    assert_eq!(focused_session(h), 1, "the split before");
    h.key(GROUPS, Key::ArrowRight);
    assert_eq!(focused_session(h), 5);
    h.key(GROUPS, Key::ArrowRight);
    let next = focused_session(h);
    h.key(GROUPS, Key::ArrowDown);
    let below = focused_session(h);
    assert!(place_of(h, below).min.y > place_of(h, next).min.y);
    h.key(GROUPS, Key::ArrowUp);
    assert_eq!(focused_session(h), next);
    h.type_text("x");
    assert_eq!(h.typed(next), b"x");

    let lower = place_of(h, below).center();
    h.click(lower, PointerButton::Primary);
    assert_eq!(focused_session(h), below, "a click focuses its split");
}

/// Dragging the divider, and turning a pair from side by side to one above
/// the other and back.
fn resizing_and_flipping(h: &mut Harness) {
    side_by_side(h);
    let left = place_of(h, 1);
    let divider = Pos2::new(left.max.x + 2.0, left.center().y);
    h.move_to(divider);
    h.record("the pointer on the divider");
    h.drag_and_hold(divider, divider - vec2(200.0, 0.0));
    h.record("the divider being dragged");
    h.button(PointerButton::Primary, false);
    h.settle("the grids followed", |p| {
        p.sessions[0].size.0 < p.sessions[1].size.0
    });
    h.record("resized");

    let left = place_of(h, 1);
    let divider = Pos2::new(left.max.x + 2.0, left.center().y);
    h.click(divider, PointerButton::Secondary);
    h.record("the divider's menu");
    h.click_text("Switch to Top and Bottom");
    h.settle("one above the other", |p| {
        p.layout.contains('/') && p.sessions[0].size.0 == p.sessions[1].size.0
    });
    h.record("one above the other");

    // Under the upper split's bar, just above the lower terminal.
    let lower = place_of(h, 2);
    let divider = Pos2::new(lower.center().x, lower.min.y - 2.0);
    h.drag(divider, Pos2::new(lower.center().x, 2000.0));
    let layout = h.probe().layout;
    assert!(layout.contains("0.90"), "no further than this: {layout}");
    let lower = place_of(h, 2);
    h.click(
        Pos2::new(lower.center().x, lower.min.y - 2.0),
        PointerButton::Secondary,
    );
    h.click_text("Switch to Side by Side");
    assert!(h.probe().layout.contains('|'));
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// The bug: a divider pressed from the first column of the terminal beside it,
/// moved and let go before one frame, selected that terminal's text.
fn divider_let_go_at_once(h: &mut Harness) {
    side_by_side(h);
    let right = place_of(h, 2);
    // Still the terminal's, and near enough to grab the divider.
    let edge = Pos2::new(right.min.x + 5.0, right.center().y);
    let far = edge + vec2(200.0, 100.0);
    h.move_to(edge);
    h.send_button(PointerButton::Primary, true);
    h.send_move(far);
    h.send_button(PointerButton::Primary, false);
    h.record("let go in the terminal");
    h.copy("as before");
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "as before", "nothing is selected");

    // Away from the edge the same selects.
    h.move_to(far);
    h.send_button(PointerButton::Primary, true);
    h.send_move(edge);
    h.send_button(PointerButton::Primary, false);
    h.frame();
    h.key(Modifiers::COMMAND, Key::C);
    assert_ne!(h.clipboard(), "as before", "blank, but selected");
}

/// Every way out of split mode: nothing closes.
fn unsplitting(h: &mut Harness) {
    h.start_in_alpha();
    for _ in 0..4 {
        h.key(CHORD, Key::Backslash);
    }
    h.settle("five splits", |p| p.splits.len() == 5);
    h.record("five splits");

    h.key(UNSPLIT, Key::Backslash);
    h.settle("one fewer, by key", |p| p.splits.len() == 4);
    let focused = focused_session(h);
    let bar = place_of(h, focused);
    let button = on_bar(h, bar, "\u{22a1}");
    h.click(button, PointerButton::Primary);
    h.settle("one fewer, by the bar", |p| p.splits.len() == 3);
    h.record("two unsplit");

    let header = h.in_list_starting("Split");
    h.click(header, PointerButton::Secondary);
    h.record("the menu of a split's header");
    h.click_text("Unsplit");
    h.settle("one fewer, by the header", |p| p.splits.len() == 2);

    let focused = focused_session(h);
    let bar = place_of(h, focused);
    let button = on_bar(h, bar, "\u{22a1}");
    h.click(button, PointerButton::Secondary);
    h.record("the menu of the bar's button");
    h.click_text("Unsplit All");
    h.settle("one split", |p| p.splits.len() == 1);
    assert_eq!(h.probe().panes.len(), 5, "nothing closed");
    h.record("all in one split");

    h.key(CHORD, Key::Backslash);
    h.key(CHORD, Key::P);
    h.type_text("unsplit all");
    h.key(Modifiers::NONE, Key::Enter);
    h.settle("one split, from the palette", |p| p.splits.len() == 1);
    assert_eq!(h.probe().panes.len(), 6);
}

/// The tab bar turned on and off, and each split's info bar moved, hidden and
/// shown again.
fn tab_bar_and_info_bar(h: &mut Harness) {
    side_by_side(h);
    h.key(CHORD, Key::N);
    h.settle("a second tab on the right", |p| {
        p.splits[1].panes.len() == 2
    });
    h.key(MOVE, Key::T);
    h.record("the tab bar turned on");

    let right = place_of(h, 3);
    let up = on_bar(h, right, "\u{25b2}");
    h.click(up, PointerButton::Primary);
    h.record("the right split's bar moved to the top");
    assert!(place_of(h, 3).min.y > place_of(h, 1).min.y);

    let left = place_of(h, 1);
    let hide = on_bar(h, left, "\u{2212}");
    h.click(hide, PointerButton::Primary);
    h.record("the left split's bar hidden");
    let left = place_of(h, 1);
    h.move_to(left.right_top() + vec2(-12.0, 12.0));
    h.record("the pointer in its corner");
    h.click_text("\u{2139}");
    h.record("shown again, where bars were last put");

    // A new split starts where the user last moved a bar to.
    h.key(CHORD, Key::Minus);
    h.settle("a third split", |p| p.splits.len() == 3);
    h.record("a new split");
    let right = place_of(h, 3);
    let down = on_bar(h, right, "\u{25bc}");
    h.click(down, PointerButton::Primary);
    h.key(MOVE, Key::T);
    h.record("the bar moved down, the tab bar off");
}

/// The whole window bigger and smaller.
fn zooming(h: &mut Harness) {
    side_by_side(h);
    let before = h.probe().sessions.clone();
    let columns_of = |h: &mut Harness| h.probe().sessions[1].size.0;
    h.key(CHORD, Key::Z);
    h.settle("the split fills the window", |p| {
        p.sessions[1].size.0 > before[1].size.0
    });
    assert!(h.probe().zoomed.is_some());
    h.record("the focused split alone");
    let all = h.find_text("\u{2750}").center();
    h.click(all, PointerButton::Primary);
    h.settle("both splits", |p| p.zoomed.is_none());
    assert_eq!(columns_of(h), before[1].size.0, "as wide as it was");
    h.record("both again, by the bar's button");

    let columns = |h: &mut Harness| h.probe().sessions[0].size.0;
    let at_first = columns(h);
    h.key(Modifiers::COMMAND, Key::Equals);
    h.key(Modifiers::COMMAND, Key::Equals);
    assert!(columns(h) < at_first, "fewer, larger cells fit");
    h.record("the window zoomed in twice");
    h.key(Modifiers::COMMAND, Key::Minus);
    h.key(Modifiers::COMMAND, Key::Minus);
    h.key(Modifiers::COMMAND, Key::Minus);
    assert!(columns(h) > at_first, "more, smaller cells fit");
    h.record("and out past where it began");
    h.key(Modifiers::COMMAND, Key::Num0);
    assert_eq!(columns(h), at_first);
    h.record("back to 100 %");
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// The tabs of the split that shows `session`, by session.
fn tabs_beside(h: &mut Harness, session: u32) -> Vec<u32> {
    let p = h.probe();
    let of = |id: &u32| p.pane(*id).and_then(|pane| pane.session);
    let split = p
        .splits
        .iter()
        .find(|split| split.panes.iter().any(|id| of(id) == Some(session)));
    let panes = &split.expect("it is in a split").panes;
    panes.iter().filter_map(of).collect()
}

/// A new tab from a split's header in the list, and tabs moved from split to
/// split by key.
fn headers_and_moving_tabs(h: &mut Harness) {
    side_by_side(h);
    let plus = h.in_list("+");
    h.click(plus, PointerButton::Primary);
    h.settle("a terminal in the first split", |p| p.sessions.len() == 3);
    assert_eq!(tabs_beside(h, 1), [1, 3]);
    let header = h.in_list("Left");
    h.click(header, PointerButton::Secondary);
    h.record("the menu of a split's header");
    h.click_text("Bash");
    h.settle("another shell in that split", |p| p.panes.len() == 4);
    assert_eq!(h.probe().splits[0].panes.len(), 3);
    h.key(CHORD, Key::W);

    h.key(MOVE, Key::ArrowRight);
    assert_eq!(tabs_beside(h, 3), [2, 3], "moved to the next split");
    h.record("a tab moved to the next split");
    h.key(MOVE, Key::ArrowLeft);
    assert_eq!(tabs_beside(h, 3), [1, 3]);

    h.key(CHORD, Key::Minus);
    h.settle("a split below", |p| p.splits.len() == 3);
    h.key(MOVE, Key::ArrowUp);
    assert_eq!(tabs_beside(h, 5), [1, 3, 5], "moved to the split above");
    h.record("a tab moved up, and the split it emptied gone");
    h.key(CHORD, Key::Minus);
    h.key(GROUPS, Key::ArrowUp);
    h.key(MOVE, Key::ArrowDown);
    assert_eq!(tabs_beside(h, 6), [6, 5], "moved to the split below");
    h.record("a tab moved down");
    assert_eq!(h.probe().panes.len(), 5);
}
