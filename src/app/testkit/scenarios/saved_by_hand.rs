//! Restoring what only a saved file can hold: commands to type again, Claude
//! conversations to go back to, diffs, and terminals closed before they ever
//! started.

use egui::PointerButton;
use serde_json::{json, Value};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Restore,
        &[
            ("commands_and_conversations", commands_and_conversations),
            ("closed_records_by_hand", closed_records),
            ("a_layout_that_names_a_tab_that_is_gone", broken_layout),
        ],
    )
}

/// A conversation whose transcript is where Claude keeps it.
pub(super) const KEPT: &str = "11111111-kept";
/// Conversations with no transcript left.
pub(super) const LOST: [&str; 3] = ["22222222-lost", "33333333-lost", "44444444-lost"];

/// What Claude names the folder of a project: every other character a dash.
fn project_folder(cwd: &str) -> String {
    let fill = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    cwd.chars().map(fill).collect()
}

pub(super) fn folder(h: &Harness, name: &str) -> String {
    h.work().join(name).to_string_lossy().into_owned()
}

pub(super) fn transcript(h: &mut Harness, cwd: &str) {
    let name = format!(
        "../home/.claude/projects/{}/{KEPT}.jsonl",
        project_folder(cwd)
    );
    h.write_file(&name, "{}\n");
}

pub(super) fn pane(content: Value) -> Value {
    json!({ "content": content, "manual_width": null, "workspace_id": 1 })
}

pub(super) fn terminal(session: usize) -> Value {
    pane(json!({ "Terminal": { "session_index": session } }))
}

fn waiting(cwd: &str, command: Option<&str>, title: &str) -> Value {
    pane(json!({ "DeferredTerminal": {
        "cwd": cwd, "command": command, "title": title, "title_pinned": true
    } }))
}

/// Shows the tab `name` and gives what its shell, `session`, was typed.
fn show_and_read(h: &mut Harness, name: &str, session: u32) -> String {
    let row = h.in_list(name);
    h.click(row, PointerButton::Primary);
    h.settle("its terminal", |p| p.session(session).is_some());
    String::from_utf8(h.typed(session)).expect("text")
}

/// The return the app types after a command.
pub(super) const RUN: &str = if cfg!(target_os = "windows") {
    "\r"
} else {
    "\n"
};

fn commands_and_conversations(h: &mut Harness) {
    h.workspace("alpha");
    h.workspace("beta");
    h.repository("alpha", &[("story.txt", "once\n")]);
    h.write_file("alpha/story.txt", "twice\n");
    let (alpha, beta) = (folder(h, "alpha"), folder(h, "beta"));
    transcript(h, &alpha);
    let story = format!("{alpha}/story.txt");
    let claude = |id: &str, cwd: &str, title: &str| json!({ "cwd": cwd, "title": title, "title_pinned": true, "claude_session_id": id });
    let resume_old = format!("claude --resume \"{KEPT}\"");
    let saved = json!({
        "sessions": [
            { "cwd": alpha, "command": "make watch", "title": "build", "title_pinned": true },
            claude(KEPT, &alpha, "kept"),
            claude(LOST[0], &beta, "one of two"),
            claude(LOST[1], &beta, "the other"),
        ],
        "panes": [
            terminal(0),
            terminal(1),
            terminal(2),
            terminal(3),
            waiting("", None, "nowhere"),
            pane(json!({ "FileDiff": { "path": story } })),
            pane(json!({ "FileDiff": { "path": format!("{alpha}/gone.txt") } })),
            waiting(&alpha, Some(&resume_old), "never started"),
        ],
        "active_pane_index": 0,
        "active_group": 1,
        "right_tab": "GitDiff",
    });
    h.data_file("session.json", &saved.to_string());
    h.start();

    h.settle("the first terminal and its command", |p| {
        p.sessions.len() == 1
    });
    assert_eq!(h.typed(1), format!("make watch{RUN}").as_bytes());
    let p = h.probe();
    // The saved git tab is dropped before the folder was ever read: see the
    // row on it in docs/restructure/bugs.md.
    assert_eq!(p.right_tab, "Directory");
    assert_eq!(
        p.panes.len(),
        7,
        "the diff of a file that is gone is left out"
    );
    h.record("the command typed again, the diff tab restored");

    let typed = show_and_read(h, "kept", 2);
    assert_eq!(typed, format!("claude --resume \"{KEPT}\"{RUN}"));
    let typed = show_and_read(h, "one of two", 3);
    assert_eq!(
        typed, "",
        "two conversations in one folder: neither guessed"
    );
    let typed = show_and_read(h, "nowhere", 4);
    assert_eq!(typed, "");
    let row = h.in_list("\u{21c4} story.txt");
    h.click(row, PointerButton::Primary);
    h.settle("the diff", |p| p.shows("twice"));
    h.record("conversations resumed where they can be, the diff read again");

    // Closed before it was ever shown: it is kept with its conversation.
    let row = h.in_list("never started");
    h.click(row, PointerButton::Middle);
    h.settle("gone", |p| p.panes.len() == 6);
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.settle("in the history", |p| p.shows("never started"));
    h.record("closed before it started");
    h.enter();
    h.settle("back", |p| p.panes.len() == 7 && p.sessions.len() == 5);
    assert_eq!(
        h.typed(5),
        format!("claude --resume \"{KEPT}\"{RUN}").as_bytes()
    );
    assert_eq!(h.name_of(5), "never started");
}

/// Records of closed terminals that the app of today writes only now and
/// then: with no folder, no saved output, a name the shell may replace, and a
/// conversation.
fn closed_records(h: &mut Harness) {
    h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    let alpha = folder(h, "alpha");
    transcript(h, &alpha);
    let record = |id: u64, title: &str, cwd: &str, claude: Option<&str>| {
        json!({
            "id": id, "closed_at": 4_102_444_000u64 + id, "title": title,
            "cwd": cwd, "shell": "bash", "workspace_id": null, "workspace_name": null,
            "cols": 80, "rows": 24, "line_count": 0, "scrollback_file": null,
            "claude_session_id": claude
        })
    };
    let manifest = json!({ "version": 1, "next_id": 3, "records": [
        record(2, "with claude", &alpha, Some(KEPT)),
        record(1, "no folder", "", None),
    ] });
    h.data_file("closed_sessions/manifest.json", &manifest.to_string());
    h.start();

    h.press_shortcut(AppAction::ReopenClosedSession);
    h.click_text("with claude");
    h.settle("its conversation", |p| p.sessions.len() == 2);
    assert_eq!(
        h.typed(2),
        format!("claude --resume \"{KEPT}\"{RUN}").as_bytes()
    );
    h.press_shortcut(AppAction::ReopenClosedSession);
    h.click_text("no folder");
    h.settle("a terminal", |p| p.sessions.len() == 3);
    assert_eq!(h.typed(3), b"");
    h.record("both restored");
}

/// A split of the saved layout whose only tab can't be restored, beside a
/// Markdown tab of the right panel.
fn broken_layout(h: &mut Harness) {
    h.workspace("alpha");
    let alpha = folder(h, "alpha");
    let notes = format!("{alpha}/notes.md");
    h.write_file("alpha/notes.md", "# Read me\n");
    let group = |id: u32, pane: usize| json!({ "id": id, "pane_indices": [pane], "active_pane_index": pane });
    let leaf = |id: u32| json!({ "Leaf": { "group_id": id } });
    let saved = json!({
        "sessions": [{ "cwd": alpha }],
        "panes": [
            terminal(0),
            pane(json!({ "FileDiff": { "path": format!("{alpha}/gone.txt") } })),
        ],
        "group_layout": {
            "groups": [group(0, 0), group(1, 1)],
            "layout": { "Split": {
                "split_id": 1, "dir": "Horizontal", "ratio": 0.5, "a": leaf(0), "b": leaf(1)
            } },
            "focused_group_id": 1,
            "next_group_id": 2,
        },
        "active_group": 1,
        "right_tab": { "Markdown": notes },
        "shown_md_tabs": [notes],
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("one terminal", |p| p.sessions.len() == 1);
    let p = h.probe();
    assert_eq!(p.layout, "0", "the split with nothing left in it is gone");
    assert_eq!(p.focused_split, 0);
    assert!(p.right_tab.starts_with("Markdown"), "{}", p.right_tab);
    h.record("one split, and the Markdown tab as it was");
}
