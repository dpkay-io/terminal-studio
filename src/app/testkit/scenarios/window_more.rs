//! What the window does by itself: a small window at the start, a minimized
//! one, the edges of a window without a frame, and the upkeep it does now and
//! then.

use std::time::Duration;

use egui::{pos2, vec2, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Windows,
        &[
            ("a_window_that_starts_too_small", starts_small),
            ("a_window_minimized_while_a_shell_prints", minimized),
            ("the_edges_of_a_window", edges),
            ("half_an_hour_later", half_an_hour_later),
        ],
    )
}

fn starts_small(h: &mut Harness) {
    h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    h.opening_size(vec2(500.0, 300.0));
    h.start();
    h.record("maximised");
}

fn minimized(h: &mut Harness) {
    h.start_in_alpha();
    h.minimize(true);
    h.shell_prints(1, b"printed while away\r\n");
    h.probe();
    h.record("minimized");
    h.minimize(false);
    assert!(h.probe().shows("printed while away"));
    h.record("restored");
}

/// Where the app resizes its own window (not on macOS, where the system does).
fn edges(h: &mut Harness) {
    h.start_in_alpha();
    for (at, edge) in [
        (pos2(2.0, 400.0), "left"),
        (pos2(1278.0, 400.0), "right"),
        (pos2(640.0, 798.0), "bottom"),
        (pos2(2.0, 798.0), "bottom left"),
        (pos2(1278.0, 798.0), "bottom right"),
    ] {
        h.move_to(at);
        h.record(edge);
    }
    h.button(PointerButton::Primary, true);
    h.button(PointerButton::Primary, false);
    h.record("pressed at a corner");
    h.send(egui::Event::PointerGone);
    h.frame();
}

/// Longer than the time between two clean-ups of what egui remembers.
const CLEAN_UP: Duration = Duration::from_secs(1801);

/// What egui keeps of widgets long gone is thrown away, and with it how far a
/// list was scrolled.
fn half_an_hour_later(h: &mut Harness) {
    for i in 0..60 {
        h.write_file(&format!("alpha/file{i:02}.txt"), "");
    }
    h.start_in_alpha();
    let first = h.find_text("\u{2261} file00.txt").min.y;
    let tree = Pos2::new(h.in_panel("\u{2261} file05.txt").x, 300.0);
    h.scroll(tree, vec2(0.0, -200.0), MouseWheelUnit::Point);
    let scrolled = h.texts("\u{2261} file20.txt")[0].min.y;
    h.record("scrolled down");
    h.advance(CLEAN_UP);
    assert_eq!(h.find_text("\u{2261} file00.txt").min.y, first);
    assert!(h.texts("\u{2261} file20.txt")[0].min.y > scrolled);
    h.record("back at the top");
}
