//! Whether the app has anything under way. A scenario only goes on, and only
//! records, once nothing is: never after a time that is usually enough.

use std::path::PathBuf;
use std::sync::mpsc;

use crate::app::pane::{PaneContent, SessionEntry};
use crate::app::testkit::console_screen;
use crate::app::testkit::shell_link::{InputMark, ShellLink, HAS_CONSOLE};
use crate::app::testkit::terminal_screen::TerminalScreen;
use crate::app::testkit::under_way;
use crate::app::App;

/// Why the terminal of `entry` does not show all its shell printed yet.
/// Behind a Windows console, that its last print was let in is not enough:
/// the console passes the mark on at once and draws the text in its own time.
pub(in crate::app::testkit) fn busy(entry: &SessionEntry, shells: &ShellLink) -> Option<String> {
    let shown = TerminalScreen::of(&entry.session.read());
    let why = shells.busy(entry.shell_pid, entry.id, &shown)?;
    Some(format!("session {}: {why}", entry.id))
}

/// What the app is still waiting for, one line each.
pub(in crate::app::testkit) fn pending(app: &App, shells: &ShellLink) -> Vec<String> {
    let mut waiting = Vec::new();
    match under_way::count() {
        0 => {}
        n => waiting.push(format!("{n} pieces of work on threads of their own")),
    }
    for entry in &app.session_state.sessions {
        let id = entry.id;
        if let Some(why) = busy(entry, shells) {
            waiting.push(why);
            continue;
        }
        if HAS_CONSOLE {
            console_screen::is_at_rest(id, &entry.session.read());
        }
        if app.session_state.uninit_sessions.contains(&id) {
            waiting.push(format!("session {id}: its folder is not known yet"));
        } else if !app.workers.foreground_worker.has_polled(id) {
            waiting.push(format!("session {id}: its program was not looked up"));
        }
    }
    if let Some(watch) = &app.watch_state {
        // Asked for when the active pane's folder changed.
        let missing = app
            .right_panel
            .followed_cwd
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
            PaneContent::FileDiff(diff) => diff.is_being_read(),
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
        (
            "folders in the file tree",
            app.right_panel.folder_listings.is_reading(),
        ),
        ("loaded files", !app.file_reads.lock().is_empty()),
        (
            "loaded Markdown",
            !app.right_panel.markdown_loads.is_empty(),
        ),
        ("a push", app.workers.git_worker.is_at_a_long_change()),
        (
            "the search through sessions",
            !app.workers.search_worker.results().completed,
        ),
        (
            "the search for files",
            app.workers.file_search_worker.is_searching()
                || app.workers.palette_file_search.is_searching(),
        ),
        (
            "texts of Markdown tabs",
            app.right_panel.markdown_texts.is_reading(),
        ),
    ] {
        if busy {
            waiting.push(what.into());
        }
    }
    waiting
}

/// Asked of every shell and background thread that does one thing after
/// another: whoever answers has done all it was told to before.
pub(in crate::app::testkit) struct Questions {
    shells: Vec<(u32, InputMark)>,
    threads: Vec<(&'static str, mpsc::Receiver<()>)>,
}

impl Questions {
    pub(in crate::app::testkit) fn ask(app: &App, shells: &ShellLink) -> Questions {
        let mark = |entry: &SessionEntry| shells.mark_input(entry.shell_pid, &entry.pty_tx);
        let sessions = app.session_state.sessions.iter();
        let mut threads = vec![
            ("the git thread", app.workers.git_worker.ask_worker()),
            ("the notes thread", app.note_store.ask_worker()),
            (
                "the scrollback thread",
                app.workers.scrollback_saver.ask_worker(),
            ),
        ];
        if let Some(watch) = &app.watch_state {
            threads.push(("the file watcher", watch.ask_worker()));
        }
        Questions {
            shells: sessions.map(|entry| (entry.id, mark(entry))).collect(),
            threads,
        }
    }

    /// Who has not answered yet, if anybody.
    pub(in crate::app::testkit) fn open(&mut self, shells: &ShellLink) -> Option<String> {
        self.threads
            .retain(|(_, answer)| matches!(answer.try_recv(), Err(mpsc::TryRecvError::Empty)));
        self.shells.retain(|(_, mark)| !shells.has_read(mark));
        if let Some((thread, _)) = self.threads.first() {
            return Some(format!("{thread} is still busy"));
        }
        let (session, _) = self.shells.first()?;
        Some(format!(
            "session {session}: its shell has not read what was typed"
        ))
    }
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
                "{} {:?} {:?} {:?}",
                dir.display(),
                data.listing.as_ref().map(|entries| entries.len()),
                data.git,
                data.git_unpushed,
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
