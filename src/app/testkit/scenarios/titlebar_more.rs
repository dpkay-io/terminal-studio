//! The window's own buttons and the empty room of the title bar, on a Mac,
//! where the app draws the three circles itself.

use egui::{vec2, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    let mut all = Scenario::list(
        Area::Windows,
        &[("closing_with_no_terminal_left", closing_with_no_terminal)],
    );
    // Only macOS has the circles.
    if cfg!(target_os = "macos") {
        all.extend(Scenario::list(
            Area::Windows,
            &[("the_circles_of_the_title_bar", the_circles)],
        ));
    }
    all
}

/// The close, minimize and full screen circles, from the left.
fn circle(h: &mut Harness, number: u8) -> Pos2 {
    let middle = h.find_text("\u{2190}").center().y;
    Pos2::new(18.0 + 20.0 * f32::from(number), middle)
}

fn the_circles(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let beside = circle(h, 0) + vec2(300.0, 0.0);
    h.drag(beside, beside + vec2(60.0, 40.0));
    h.record("the window taken by its title bar");

    let close = circle(h, 0);
    h.move_to(close);
    h.record("the circles take their colours under the pointer");
    h.click(close, PointerButton::Primary);
    assert!(h.dialog_open("quit"));
    h.record("asked before quitting");
    h.escape();

    let green = circle(h, 2);
    h.click(green, PointerButton::Primary);
    h.record("full screen");
    let beside = circle(h, 0) + vec2(300.0, 0.0);
    h.drag(beside, beside + vec2(60.0, 40.0));
    h.record("a full screen window is not dragged");

    h.card_menu("beta", "Open in new window");
    h.focus_window(2);
    let close = circle(h, 0);
    h.click(close, PointerButton::Primary);
    assert!(h.probe().extra_windows.is_empty() && h.probe().running);
    h.record("the circle of another window closes only that one");
}

fn closing_with_no_terminal(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::NewFile);
    let terminal = h.name_of(1);
    let row = h.in_list(&terminal);
    h.click(row, PointerButton::Middle);
    h.settle("only the new file left", |p| p.sessions.is_empty());
    let close = if cfg!(target_os = "macos") {
        circle(h, 0)
    } else {
        // The title bar's \u{d7} is the highest of them.
        let crosses = h.texts("\u{d7}").into_iter().map(|at| at.center());
        let highest = crosses.min_by(|a, b| a.y.total_cmp(&b.y));
        highest.expect("a close button")
    };
    h.click(close, PointerButton::Primary);
    h.settle("gone", |p| !p.running);
    h.record("with no terminal there is nothing to ask about");
}
