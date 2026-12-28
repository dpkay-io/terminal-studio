//! Corners of closing, showing and restoring that the other scenarios leave.

use egui::{PointerButton, Pos2};
use serde_json::{json, Value};

use super::saved_by_hand::{folder, terminal};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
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
            ("closed_output_that_cannot_be_kept", closed_output_not_kept),
            ("a_chord_the_system_takes", chord_taken_by_the_system),
        ],
    )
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

fn closed_output_not_kept(h: &mut Harness) {
    h.start_in_alpha();
    h.shell_prints(1, b"\x1b]0;first\x07old output\r\n");
    h.open_terminal();
    h.open_terminal();
    h.shell_prints(2, b"\x1b]0;second\x07more\r\n");
    h.settle("its name", |p| p.shows("second"));
    // Restarted, so that the second is a tab with no shell yet.
    h.restart();
    // From now on nothing can be written where their output would go.
    h.data_file("closed_sessions/there", "");
    let locked = h.lock_data_folder();
    let second = h.in_list("second");
    h.click(second, PointerButton::Middle);
    h.settle("it is closed", |p| p.panes.len() == 2);
    h.record("a tab with no shell yet");
    let first = h.in_list("first");
    h.click(first, PointerButton::Primary);
    h.settle("its shell", |p| p.sessions.len() == 2);
    // On Windows a new shell brings a name of its own.
    h.shell_prints(2, b"\x1b]0;started\x07");
    h.settle("its name", |p| p.shows("started"));
    let first = h.in_list("started");
    h.click(first, PointerButton::Middle);
    h.settle("it is closed", |p| p.panes.len() == 1);
    h.settle("it is said", |p| {
        p.shows("Could not keep the output of a terminal you closed")
    });
    h.record("and one that was running");

    // The folder can be written again: the output that was read, and could
    // not be recorded, is moved aside and said to be kept there.
    drop(locked);
    h.open_terminal();
    h.advance(std::time::Duration::from_secs(120));
    h.settle("where it is kept", |p| {
        p.shows("Output saved earlier is kept in")
    });
    assert!(!h.probe().shows("Could not read your saved terminal output"));
    h.record("said where the output is kept");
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
    h.advance(std::time::Duration::from_secs(120));
    h.restart();
    let saved = h.data_file_text("session.json").expect("saved");
    let saved: Value = serde_json::from_str(&saved).expect("JSON");
    let orders = saved["window_nav_orders"].as_array();
    assert!(orders.is_none_or(Vec::is_empty), "{orders:?}");
    h.record("it is not saved again");
}

fn chord_taken_by_the_system(h: &mut Harness) {
    h.system_takes(AppAction::ToggleLeftSidebar);
    h.start_in_alpha();
    let arrow = h.find_text("\u{2190}").center();
    // The sidebar's button is at the bar's left end.
    h.move_to(Pos2::new(
        if cfg!(target_os = "macos") {
            80.0
        } else {
            14.0
        },
        arrow.y,
    ));
    h.advance(std::time::Duration::from_secs(1));
    assert!(
        h.probe().shows("used by the system"),
        "{:#?}",
        h.probe().texts
    );
    h.record("its button says so");
    h.move_to(Pos2::new(600.0, 400.0));
    h.settle("the hover text gone", |p| !p.shows("used by the system"));
    h.press_shortcut(AppAction::ToggleShortcutHelp);
    h.settle("the sheet", |p| p.shows("used by the system"));
    h.record("and so does the list of shortcuts");
}
