//! What a restart or a reopening is given that is out of the ordinary: a
//! conversation in the tab in front, nothing saved at all, a record that is
//! gone.

use egui::{Key, Modifiers};
use serde_json::json;

#[cfg(unix)]
use super::saved_by_hand::LOST;
use super::saved_by_hand::{folder, terminal, transcript, KEPT, RUN};
#[cfg(unix)]
use crate::app::testkit::Probe;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    #[cfg(unix)]
    let unix_only = Scenario::list(Area::Restore, &[("claude_at_work", claude_at_work)]);
    #[cfg(not(unix))]
    let unix_only: Vec<Scenario> = Vec::new();
    let mut all = Scenario::list(
        Area::Restore,
        &[
            ("a_conversation_in_the_tab_in_front", conversation_in_front),
            ("a_session_file_with_nothing_in_it", nothing_saved),
            ("a_file_saved_in_front", file_in_front),
            ("a_terminal_saved_with_no_record", terminal_with_no_record),
            ("a_closed_record_that_is_gone", closed_record_gone),
        ],
    );
    all.extend(unix_only);
    all
}

/// The tab in front is a Claude conversation: it is resumed at once. The one
/// behind has no folder saved, and the left panel a width that is no number.
fn conversation_in_front(h: &mut Harness) {
    h.workspace("alpha");
    let alpha = folder(h, "alpha");
    transcript(h, &alpha);
    let saved = json!({
        "sessions": [
            { "cwd": alpha, "title": "talk", "title_pinned": true,
              "claude_session_id": KEPT },
            { "cwd": "", "title": "nowhere", "title_pinned": true },
        ],
        "panes": [terminal(0), terminal(1)],
        "active_pane_index": 0,
        "active_group": 1,
        "left_panel_width": 1e39,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("the conversation", |p| p.sessions.len() == 1);
    assert_eq!(
        String::from_utf8(h.typed(1)).expect("text"),
        format!("claude --resume \"{KEPT}\"{RUN}")
    );
    let row = h.in_list("nowhere");
    h.click(row, egui::PointerButton::Primary);
    h.settle("the other terminal", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(2), b"");
    h.record("resumed in front, the other started, the panel at its width");
}

fn nothing_saved(h: &mut Harness) {
    h.data_file("session.json", r#"{ "sessions": [], "panes": [] }"#);
    h.start();
    assert_eq!(h.probe().sessions.len(), 1, "a terminal all the same");
    h.record("started as new");
}

/// The saved tab in front is not a terminal: no shell is started ahead, and
/// the terminal behind waits until it is shown.
fn file_in_front(h: &mut Harness) {
    h.workspace("alpha");
    let alpha = folder(h, "alpha");
    h.write_file("alpha/plan.txt", "a plan\n");
    let file = json!({ "content": { "FileEditor": {
        "path": format!("{alpha}/plan.txt"), "content": "", "dirty": false,
        "workspace_id": 1
    } }, "manual_width": null, "workspace_id": 1 });
    let saved = json!({
        "sessions": [{ "cwd": alpha, "title": "behind", "title_pinned": true }],
        "panes": [file, terminal(0)],
        "active_pane_index": 0,
        "active_group": 1,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("the file", |p| p.shows("a plan"));
    assert!(h.probe().sessions.is_empty());
    h.record("the file in front, no shell yet");
}

/// A saved layout naming a terminal that was not saved.
fn terminal_with_no_record(h: &mut Harness) {
    let saved = json!({
        "sessions": [],
        "panes": [terminal(3)],
        "active_pane_index": 0,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    let p = h.probe();
    assert_eq!(p.sessions.len(), 1, "a terminal all the same");
    h.record("a terminal in the home folder");
}

/// A closed tab forgotten on disk while the list still shows it.
fn closed_record_gone(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::W);
    h.settle("one tab", |p| p.sessions.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.data_file(
        "closed_sessions/manifest.json",
        r#"{ "version": 1, "next_id": 9, "records": [] }"#,
    );
    h.enter();
    assert_eq!(h.probe().sessions.len(), 1, "nothing to bring back");
    h.record("nothing is opened");
}

/// A terminal running Claude: its conversation is noted while it runs, a
/// closed one is not guessed at beside it, and the note goes with it.
#[cfg(unix)]
fn claude_at_work(h: &mut Harness) {
    h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    let alpha = folder(h, "alpha");
    transcript(h, &alpha);
    let record = json!({
        "id": 1, "closed_at": 4_102_444_001u64, "title": "lost one",
        "cwd": alpha, "shell": "bash", "workspace_id": null,
        "workspace_name": null, "cols": 80, "rows": 24, "line_count": 0,
        "scrollback_file": null, "claude_session_id": LOST[0]
    });
    let manifest = json!({ "version": 1, "next_id": 2, "records": [record] });
    h.data_file("closed_sessions/manifest.json", &manifest.to_string());
    h.write_file(
        "../home/.claude/sessions/1.json",
        &json!({ "sessionId": KEPT, "cwd": alpha, "status": "idle" }).to_string(),
    );
    h.start();

    h.program_runs(1, "claude");
    h.draw_until("the conversation noted", |p| noted(p) == Some(KEPT));
    // The saver's thread writes the file: at rest it has.
    h.probe();
    let saved = h.data_file_text("session.json").expect("saved");
    assert!(saved.contains(KEPT), "written at once: {saved}");

    h.press_shortcut(AppAction::ReopenClosedSession);
    h.click_text("lost one");
    h.settle("a terminal", |p| p.sessions.len() == 2);
    assert_eq!(h.typed(2), b"", "not `--continue`: another is at work here");
    h.record("opened with nothing typed");

    h.program_ends(1);
    h.draw_until("the note taken back", |p| noted(p).is_none());
}

/// The Claude conversation the first terminal is noted to hold.
#[cfg(unix)]
fn noted(p: &Probe) -> Option<&str> {
    p.session(1).and_then(|s| s.conversation.as_deref())
}
