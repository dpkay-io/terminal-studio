//! Corners of closing, showing and restoring that the other scenarios leave.

use egui::{PointerButton, Pos2};
use serde_json::json;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use super::saved_by_hand::{folder, terminal};
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    #[cfg(unix)]
    let unix_only = Scenario::list(
        Area::Failures,
        &[("closed_output_that_cannot_be_kept", closed_output_not_kept)],
    );
    #[cfg(not(unix))]
    let unix_only: Vec<Scenario> = Vec::new();
    let mut all = Scenario::list(
        Area::Failures,
        &[
            (
                "a_markdown_tab_of_a_file_that_cannot_be_read",
                unreadable_markdown,
            ),
            (
                "a_right_click_on_a_terminal_not_started",
                right_click_unstarted,
            ),
            (
                "a_saved_order_of_a_window_that_is_gone",
                order_of_a_gone_window,
            ),
        ],
    );
    all.extend(unix_only);
    all
}

fn unreadable_markdown(h: &mut Harness) {
    h.start_in_alpha();
    h.write_file("alpha/notes.md", "# Before\n");
    h.show(1, "wrote notes.md\r\n");
    h.settle("its tab", |p| p.shows("Before"));
    // A folder takes the file's place.
    let path = h.work().join("alpha/notes.md");
    std::fs::remove_file(&path).expect("removed");
    std::fs::create_dir(&path).expect("made");
    h.settle("it cannot be read", |p| p.shows("can't be read"));
    h.record("why it cannot be shown");
}

fn right_click_unstarted(h: &mut Harness) {
    h.start_in_alpha();
    // Started again where no shell can be: its tab has none.
    h.break_shells();
    h.restart();
    assert!(h.probe().sessions.is_empty());
    h.click(Pos2::new(600.0, 400.0), PointerButton::Secondary);
    assert!(
        !h.probe().shows("Select All"),
        "there is no terminal to ask about"
    );
    h.record("no menu");
    h.bring_back_shells();
}

#[cfg(unix)]
fn closed_output_not_kept(h: &mut Harness) {
    // A folder stands where each closed terminal's output would be written.
    h.start_in_alpha();
    h.shell_prints(1, b"\x1b]0;first\x07old output\r\n");
    h.open_terminal();
    h.open_terminal();
    h.shell_prints(2, b"\x1b]0;second\x07more\r\n");
    h.settle("its name", |p| p.shows("second"));
    // Restarted, so that the second is a tab with no shell yet.
    h.restart();
    // From now on nothing can be written where their output would go.
    let folder = h.data_folder().join("closed_sessions");
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&folder, mode).expect("set");
    };
    std::fs::create_dir_all(&folder).expect("made");
    allow(0o500);
    let second = h.in_list("second");
    h.click(second, PointerButton::Middle);
    h.settle("it is closed", |p| p.panes.len() == 2);
    h.record("a tab with no shell yet");
    let first = h.in_list("first");
    h.click(first, PointerButton::Primary);
    h.settle("its shell", |p| p.sessions.len() == 2);
    let first = h.in_list("first");
    h.click(first, PointerButton::Middle);
    h.settle("it is closed", |p| p.panes.len() == 1);
    h.settle("it is said", |p| p.shows("is lost") || p.shows("output"));
    h.record("and one that was running");
    allow(0o700);
}

fn order_of_a_gone_window(h: &mut Harness) {
    h.workspace("alpha");
    let alpha = folder(h, "alpha");
    let saved = json!({
        "sessions": [{ "cwd": alpha, "title": "one", "title_pinned": true }],
        "panes": [terminal(0)],
        "active_pane_index": 0,
        "window_nav_orders": [{ "window": 99, "order": [], "workspace_order": [] }],
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    assert!(h.probe().extra_windows.is_empty());
    h.settle("the terminal", |p| p.sessions.len() == 1);
    h.record("the order of a window that is not there");
}
