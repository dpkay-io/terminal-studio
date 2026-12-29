//! The app from start to quit, touching each part of the harness once.

use egui::{vec2, Key, Modifiers, MouseWheelUnit, PointerButton};

use crate::app::features::panes::pty_resize;
use crate::app::testkit::{Area, Harness, Play, Probe, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "start_type_split_save",
            area: Area::Smoke,
            run: Play::App(start_type_split_save),
        },
        Scenario {
            name: "mouse_files_and_restart",
            area: Area::Smoke,
            run: Play::App(mouse_files_and_restart),
        },
        Scenario {
            name: "restored_output",
            area: Area::Smoke,
            run: Play::App(restored_output),
        },
    ]
}

/// Start, type into the shell, split, open a second window, quit.
fn start_type_split_save(h: &mut Harness) {
    h.workspace("alpha");
    h.workspace("beta");
    h.setting("default_workspace_id", 1);
    h.start();
    h.settle("the first terminal and its prompt", |p| {
        p.panes.len() == 1 && p.sessions[0].screen[0] == "ts$"
    });
    let prompt = h.find_text("ts$");
    let cursor = h.probe().cursor.expect("the terminal's cursor is shown");
    assert!(prompt.y_range().contains(cursor.center().y), "{cursor}");
    assert!(cursor.center().x > prompt.center().x, "{cursor}");
    h.record("started");

    h.run_command(1, "echo hi", "hi\r\n");
    h.settle("the command's output", |p| {
        p.sessions[0].screen[..3] == ["ts$ echo hi", "hi", "ts$"]
    });
    h.record("ran a command");

    let held = h.press_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.record_frame("asked for a split");
    h.record_frame("the split's first frame");
    h.record_around("the terminals follow their size", pty_resize::SETTLE);
    h.release_key(held, Key::Backslash);
    h.settle("two splits side by side", |p| {
        p.layout == "(1 | 2 at 0.50)" && p.sessions.len() == 2
    });
    h.record("split side by side");

    let beta = h.find_text("beta").center();
    h.click(beta, PointerButton::Secondary);
    let entry = h.find_text("Open in new window").center();
    h.move_to(entry);
    h.button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.record_frame("chose to open beta in a window of its own");
    h.record_frame("the window's first frame");
    h.settle("a second window", |p| p.windows.len() == 2);
    h.record("opened beta in a window of its own");

    h.focus_window(1);
    h.close_window();
    h.settle("the question whether to quit", |p| p.dialog("quit"));
    h.record("asked to quit");

    h.click_text("Quit");
    h.settle("the end", |p| !p.running);
    h.record("quit");
}

/// Notches of the mouse wheel: more than there are lines.
const FAR: f32 = 1000.0;

fn more_than_fits() -> String {
    (1..=80).map(|n| format!("line {n}\r\n")).collect()
}

/// More output than fits, from before a restart: all of it can be scrolled to.
///
/// The terminal starts small, and once it has its size it shows lines again
/// that had scrolled out. On Windows only for a moment: the console behind it
/// knows of none of them and moves them out again, so there the last lines
/// stand at the top and the rows below the prompt are empty.
fn restored_output(h: &mut Harness) {
    h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    h.start();
    h.run_command(1, "seq 80", &more_than_fits());
    h.restart();
    let line = |p: &Probe, text: &str| p.sessions[0].screen.iter().any(|row| row == text);
    h.settle("the output and a new prompt", |p| {
        p.sessions.len() == 1 && line(p, "line 80") && line(p, "ts$")
    });
    h.record("started again");

    let terminal = h.probe().panes[0].rect.expect("it is on screen");
    // Not in the middle, where the split's divider will be.
    let at = terminal.left_center() + vec2(100.0, 0.0);
    h.scroll(at, vec2(0.0, FAR), MouseWheelUnit::Line);
    h.settle("the first line there is", |p| {
        let session = &p.sessions[0];
        session.history > 0 && session.scrolled_back == session.history
    });
    h.record("scrolled up as far as it goes");

    h.scroll(at, vec2(0.0, -FAR), MouseWheelUnit::Line);
    h.settle("the prompt again", |p| p.sessions[0].scrolled_back == 0);
    h.run_command(1, "seq 80", &more_than_fits());
    h.settle("as much again", |p| !line(p, "line 1") && line(p, "ts$"));
    h.record("the new output has pushed the old one out");

    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    // The new shell may not even have started yet.
    h.shell_prints(2, b"early");
    h.settle("a terminal beside it", |p| {
        p.sessions.len() == 2 && p.sessions[1].screen[0] == "ts$ early"
    });
    h.record("split, and the new shell printed at once");
}

/// Every other way in: dragging, the wheel, copy and paste, files dropped and
/// picked, a shell that ends, and a restart on what was saved.
fn mouse_files_and_restart(h: &mut Harness) {
    let alpha = h.workspace("alpha");
    let readme = h.write_file("alpha/read me.txt", "first line\nsecond line\n");
    h.setting("default_workspace_id", 1);
    h.start();
    h.run_command(1, "seq 80", &more_than_fits());
    let terminal = |h: &mut Harness| h.probe().panes[0].rect.expect("it is on screen");
    let middle = terminal(h).center();
    h.scroll(middle, vec2(0.0, 5.0), MouseWheelUnit::Line);
    h.settle("a view scrolled back", |p| p.sessions[0].scrolled_back > 0);
    h.record("scrolled back");

    let word = h.find_text("line 40");
    // From its third letter: the first ones are where the panel's edge is
    // grabbed.
    h.drag(word.left_center() + vec2(20.0, 0.0), word.right_center());
    h.key(Modifiers::COMMAND, Key::C);
    assert_eq!(h.clipboard(), "ne 40");
    h.copy("pasted");
    h.key(Modifiers::COMMAND, Key::V);
    h.record("copied from a line, then pasted from elsewhere");

    h.hold_files(middle, std::slice::from_ref(&readme));
    h.record("held a file over the terminal");
    h.drop_files(middle, std::slice::from_ref(&readme));
    h.record("dropped it: its path is typed");

    let outside = h.find_text("Directory").center();
    h.drop_files(outside, &[readme]);
    h.settle("the file in an editor", |p| p.panes.len() == 2);
    h.type_text("new ");
    h.settle("an edit", |p| p.panes[1].unsaved);
    h.record("dropped it beside the terminal and typed");
    h.key(Modifiers::COMMAND, Key::S);
    h.settle("the saved file", |p| !p.panes[1].unsaved);

    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Backslash);
    h.settle("a terminal beside it", |p| {
        p.splits.len() == 2 && p.sessions.len() == 2
    });
    let left = h.probe().panes[1].rect.expect("it is on screen");
    let divider = left.right_center() + vec2(2.0, 0.0);
    h.drag(divider, divider - vec2(150.0, 0.0));
    h.record("saved, split, and moved the divider");

    h.restart();
    h.settle("the same tabs", |p| {
        p.panes.len() == 3 && p.splits.len() == 2
    });
    h.record("started again");

    let last = h.probe().sessions.last().expect("one is running").id;
    h.shell_exits(last);
    h.settle("its tab closed", |p| p.panes.len() == 2);
    h.record("the shell ended");
    assert!(alpha.join("read me.txt").is_file());
}
