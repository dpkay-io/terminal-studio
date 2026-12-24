//! Whether the app has anything under way. A scenario only goes on, and only
//! records, once nothing is: never after a time that is usually enough.

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::screen_rows;
use crate::app::pane::PaneContent;
use crate::app::testkit::shell_link::ShellLink;
use crate::app::testkit::under_way;
use crate::app::App;

/// Asked about in turn with real work, to know that it is done. Nobody has
/// such a folder.
const NO_FOLDER: &str = "ts-scenario-no-such-folder";

/// What the app is still waiting for, one line each.
pub(in crate::app::testkit) fn pending(app: &App, shells: &ShellLink) -> Vec<String> {
    let mut waiting = Vec::new();
    match under_way::count() {
        0 => {}
        n => waiting.push(format!("{n} pieces of work on threads of their own")),
    }
    for entry in &app.session_state.sessions {
        let id = entry.id;
        if let Some(why) = shells.busy(entry.shell_pid, &screen_rows(entry)) {
            waiting.push(format!("session {id}: {why}"));
        } else if app.session_state.uninit_sessions.contains(&id) {
            waiting.push(format!("session {id}: its folder is not known yet"));
        } else if !app.workers.foreground_worker.has_polled(id) {
            waiting.push(format!("session {id}: its program was not looked up"));
        }
    }
    if let Some(watch) = &app.watch_state {
        // Asked for when the active pane's folder changed.
        let missing = app
            .last_right_panel_cwd
            .as_ref()
            .filter(|cwd| cwd.is_dir() && !watch.dir_data.contains_key(*cwd));
        if let Some(cwd) = missing {
            waiting.push(format!("{} is not listed yet", cwd.display()));
        }
        for (dir, data) in &watch.dir_data {
            if data.git_refresh_at.is_some() {
                waiting.push(format!("git status of {} is due", dir.display()));
            }
        }
    }
    for pane in &app.pane_state.panes {
        let loading = match &pane.content {
            PaneContent::FileEditor(editor) => editor.loading || editor.stale,
            PaneContent::FileDiff(diff) => diff.loading,
            _ => false,
        };
        if loading {
            waiting.push(format!("pane {} is loading", pane.id));
        }
    }
    for workspace in &app.workspace_store.workspaces {
        if app.workers.workspace_git_worker.is_loading(workspace.id) {
            waiting.push(format!("git branch of {}", workspace.name));
        }
    }
    for (what, busy) in [
        ("folders in the file tree", !app.subdir_loading.is_empty()),
        ("loaded files", !app.file_load_results.lock().is_empty()),
        ("loaded Markdown", !app.md_load_results.lock().is_empty()),
        ("a push", app.push_in_progress),
        (
            "the search through sessions",
            !app.workers.search_worker.results().completed,
        ),
        (
            "the search for files",
            !app.workers.file_search_worker.results().completed,
        ),
    ] {
        if busy {
            waiting.push(what.into());
        }
    }
    waiting
}

/// Waits until every shell and background thread has done what it was asked
/// before this call. Their results show in the next frame.
pub(in crate::app::testkit) fn wait_for_workers(
    app: &App,
    shells: &ShellLink,
    deadline: Instant,
) -> Result<(), String> {
    for entry in &app.session_state.sessions {
        shells
            .wait_for_input(entry.shell_pid, &entry.pty_tx, deadline)
            .map_err(|why| format!("session {}: {why}", entry.id))?;
    }

    // Its jobs run one after another: this answer comes after all others.
    let git = &app.workers.git_worker;
    let nowhere = Path::new(NO_FOLDER);
    git.enqueue_last_commit_msg(nowhere);
    while git.take_last_commit_msg(nowhere).is_none() {
        if Instant::now() >= deadline {
            return Err("the git thread is still busy".into());
        }
        std::thread::sleep(super::super::harness::POLL);
    }

    let left = || deadline.saturating_duration_since(Instant::now());
    if app
        .watch_state
        .as_ref()
        .is_some_and(|w| !w.wait_for_worker(left()))
    {
        return Err("the file watcher is still busy".into());
    }
    if !app.note_store.wait_for_worker(left()) {
        return Err("the notes thread is still busy".into());
    }
    app.workers.scrollback_saver.flush(left());
    if left().is_zero() {
        return Err("the scrollback thread is still busy".into());
    }
    Ok(())
}

/// The folders the app hears of changes in.
pub(in crate::app::testkit) fn watched_folders(app: &App) -> Vec<PathBuf> {
    let watched = app.watch_state.iter().flat_map(|w| w.dir_data.keys());
    let mut folders: Vec<PathBuf> = watched.filter(|dir| dir.is_dir()).cloned().collect();
    folders.sort_unstable();
    folders
}

/// State that shows nowhere yet but leads to more work: compared, with what
/// is drawn, to tell whether anything still changes. Not recorded.
pub(in crate::app::testkit) fn hidden_state(app: &App) -> String {
    let mut folders: Vec<String> = app
        .watch_state
        .iter()
        .flat_map(|watch| &watch.dir_data)
        .map(|(dir, data)| {
            format!(
                "{} {} {:?} {:?} {}",
                dir.display(),
                data.dir_entries.len(),
                data.git_status,
                data.git_unpushed,
                data.git_diff.len()
            )
        })
        .collect();
    folders.sort_unstable();
    let git = &app.workers.workspace_git_worker;
    let branches: Vec<String> = app
        .workspace_store
        .workspaces
        .iter()
        .map(|w| {
            let read = git.read(w.id, |info| format!("{} {}", info.branch, info.diff_count));
            format!("{} {read:?}", w.name)
        })
        .collect();
    format!("{folders:?} {branches:?}")
}
