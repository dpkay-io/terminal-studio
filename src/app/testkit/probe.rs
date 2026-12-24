//! What a scenario knows about the app, beyond what it draws. This file and
//! [`idle`] are the only ones that read the app's private state, so moving
//! that state about changes nothing else here.

mod idle;

use std::fmt::Write as _;

use egui::{Color32, Rect};

use super::windows::Windows;
use crate::app::cursor_blink::CURSOR_SHOWN;
use crate::app::pane::{PaneContent, PaneEntry, SessionEntry};
use crate::app::App;
use crate::editor_group::GroupNode;
use crate::pane_tree::SplitDir;
use crate::terminal::Session;

pub(super) use idle::{hidden_state, pending, wait_for_workers, watched_folders};

/// The app at one moment.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    /// False once it has quit.
    pub running: bool,
    pub panes: Vec<PaneInfo>,
    /// The main window's splits, in layout order.
    pub splits: Vec<SplitInfo>,
    /// How the splits are arranged: `(1 | 2 at 0.50)` side by side, `(1 / 2
    /// at 0.50)` one above the other.
    pub layout: String,
    /// The main window's pane with the keyboard, and its split.
    pub focused_pane: Option<u32>,
    pub focused_split: u32,
    pub sessions: Vec<SessionInfo>,
    /// The dialogs, overlays and menus of the main window that are open.
    pub dialogs: Vec<&'static str>,
    pub left_panel: bool,
    pub right_panel: bool,
    pub right_tab: String,
    /// Every workspace's name, and the one new tabs go to.
    pub workspaces: Vec<String>,
    pub active_workspace: Option<String>,
    /// The titles of the open windows, the main one first.
    pub windows: Vec<String>,
    /// The workspace shown by each further window, and its focused pane.
    pub extra_windows: Vec<(String, Option<u32>)>,
    /// The cursor drawn in the focused window: its text box's, else its
    /// terminal's.
    pub cursor: Option<Rect>,
    /// Every piece of text on screen, window by window.
    pub texts: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct PaneInfo {
    pub id: u32,
    /// `terminal`, `waiting terminal`, `editor`, `diff`, `notes`, `conflicts`.
    pub kind: &'static str,
    /// As its tab shows it.
    pub label: String,
    pub session: Option<u32>,
    pub workspace: Option<String>,
    pub unsaved: bool,
    pub labels: Vec<u32>,
    /// Its content's place in the main window, while that is the only window
    /// and the pane is on screen.
    pub rect: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct SplitInfo {
    pub id: u32,
    pub panes: Vec<u32>,
    pub shows: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct SessionInfo {
    pub id: u32,
    pub shell: String,
    pub title: String,
    pub cwd: String,
    /// Columns and rows.
    pub size: (usize, usize),
    /// Lines the view is scrolled back.
    pub scrolled_back: usize,
    /// The rows on screen, without trailing blanks.
    pub screen: Vec<String>,
}

impl Probe {
    pub(super) fn of(app: Option<&App>, windows: &Windows) -> Probe {
        let Some(app) = app else {
            return Probe::default();
        };
        let rects_are_mains = app.extra_windows.is_empty();
        let panes = app.pane_state.panes.iter().enumerate().map(|(at, pane)| {
            let mut info = pane_info(app, at, pane);
            info.rect = info.rect.filter(|_| rects_are_mains);
            info
        });
        let ws_name = |id: Option<u64>| Some(app.workspace_store.find(id?)?.name.clone());
        Probe {
            running: true,
            panes: panes.collect(),
            splits: splits(app),
            layout: layout(&app.pane_state.group_layout),
            focused_pane: app.pane_state.active_pane_id,
            focused_split: app.pane_state.focused_group_id,
            sessions: app
                .session_state
                .sessions
                .iter()
                .map(session_info)
                .collect(),
            dialogs: open_dialogs(app),
            left_panel: app.show_left_panel,
            right_panel: app.show_right_panel,
            right_tab: format!("{:?}", app.right_tab),
            workspaces: app
                .workspace_store
                .workspaces
                .iter()
                .map(|w| w.name.clone())
                .collect(),
            active_workspace: ws_name(app.active_group),
            windows: windows.open.iter().map(|w| w.title().to_owned()).collect(),
            extra_windows: app
                .extra_windows
                .iter()
                .map(|w| {
                    let name = ws_name(Some(w.workspace_id)).unwrap_or_default();
                    (name, w.view.active_pane_id)
                })
                .collect(),
            // Drawn, so the harness knows them.
            cursor: None,
            texts: Vec::new(),
        }
    }

    pub fn pane(&self, id: u32) -> Option<&PaneInfo> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub fn session(&self, id: u32) -> Option<&SessionInfo> {
        self.sessions.iter().find(|s| s.id == id)
    }

    /// Whether `text` is drawn, alone or as part of a longer text.
    pub fn shows(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.contains(text))
    }

    pub fn dialog(&self, name: &str) -> bool {
        self.dialogs.contains(&name)
    }

    /// For the recording's `state` section: a line per thing.
    pub(super) fn describe(&self) -> Vec<String> {
        if !self.running {
            return vec!["the app has quit".into()];
        }
        let mut lines = vec![
            format!(
                "focus: pane {} in split {}",
                number(self.focused_pane),
                self.focused_split
            ),
            format!("splits: {}", self.layout),
        ];
        lines.extend(self.splits.iter().map(|s| {
            let shows = number(s.shows);
            format!("split {}: panes {:?}, shows {shows}", s.id, s.panes)
        }));
        lines.extend(self.panes.iter().map(PaneInfo::describe));
        lines.extend(self.sessions.iter().map(SessionInfo::describe));
        lines.push(format!(
            "panels: left {}, right {} with {}",
            shown(self.left_panel),
            shown(self.right_panel),
            self.right_tab
        ));
        let active = self.active_workspace.as_deref().unwrap_or("none");
        let names = self.workspaces.join(", ");
        lines.push(format!("workspaces: {names}; active: {active}"));
        for (workspace, pane) in &self.extra_windows {
            let pane = number(*pane);
            lines.push(format!("window of {workspace}: focus on pane {pane}"));
        }
        if !self.dialogs.is_empty() {
            lines.push(format!("open: {}", self.dialogs.join(", ")));
        }
        lines
    }
}

impl PaneInfo {
    fn describe(&self) -> String {
        let mut line = format!("pane {}: {} {:?}", self.id, self.kind, self.label);
        if let Some(session) = self.session {
            write!(line, ", session {session}").ok();
        }
        let workspace = self.workspace.as_deref().unwrap_or("no workspace");
        write!(line, ", in {workspace}").ok();
        if !self.labels.is_empty() {
            write!(line, ", labels {:?}", self.labels).ok();
        }
        if self.unsaved {
            line.push_str(", unsaved");
        }
        line
    }
}

impl SessionInfo {
    fn describe(&self) -> String {
        let (cols, rows) = self.size;
        let mut line = format!(
            "session {}: {} {:?} {cols}×{rows} in {}",
            self.id, self.shell, self.title, self.cwd
        );
        if self.scrolled_back > 0 {
            write!(line, ", scrolled back {}", self.scrolled_back).ok();
        }
        line
    }
}

fn number(id: Option<u32>) -> String {
    id.map_or("none".into(), |id| id.to_string())
}

fn shown(on: bool) -> &'static str {
    if on {
        "shown"
    } else {
        "hidden"
    }
}

fn pane_info(app: &App, at: usize, pane: &PaneEntry) -> PaneInfo {
    let (kind, session, unsaved) = match &pane.content {
        PaneContent::Terminal(session) => ("terminal", Some(*session), false),
        PaneContent::DeferredTerminal { .. } => ("waiting terminal", None, false),
        PaneContent::FileEditor(editor) => ("editor", None, editor.has_unsaved_changes()),
        PaneContent::FileDiff(_) => ("diff", None, false),
        PaneContent::NoteEditor(_) => ("notes", None, false),
        PaneContent::ConflictResolver(_) => ("conflicts", None, false),
    };
    let sessions = &app.session_state.sessions;
    let workspace = App::pane_workspace(sessions, &app.workspace_store, pane);
    let rects = &app.drop_pane_rects;
    PaneInfo {
        id: pane.id,
        kind,
        label: app.tab_display_text(at),
        session,
        workspace: workspace.map(|w| w.name.clone()),
        unsaved,
        labels: pane.labels.clone(),
        rect: rects.iter().find(|(id, _)| *id == pane.id).map(|(_, r)| *r),
    }
}

fn session_info(entry: &SessionEntry) -> SessionInfo {
    let session = entry.session.read();
    let grid = session.term.grid();
    SessionInfo {
        id: entry.id,
        shell: entry.shell.name().to_owned(),
        title: session.title(),
        cwd: session.cwd.display().to_string(),
        size: (session.term.columns(), session.term.screen_lines()),
        scrolled_back: grid.display_offset(),
        screen: screen_rows(entry),
    }
}

use alacritty_terminal::grid::Dimensions;

fn screen_rows(entry: &SessionEntry) -> Vec<String> {
    rows(&entry.session.read())
}

/// The rows of the live screen (not what is scrolled into view).
pub(super) fn rows(session: &Session) -> Vec<String> {
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::term::cell::Flags;
    let term = &session.term;
    let rows = i32::try_from(term.screen_lines()).unwrap_or_default();
    let row_text = |line: i32| {
        let row = &term.grid()[Line(line)];
        let cells = (0..term.columns()).map(|col| &row[Column(col)]);
        let text: String = cells
            .filter(|cell| !cell.flags.contains(Flags::WIDE_CHAR_SPACER))
            .map(|cell| cell.c)
            .collect();
        text.trim_end().to_owned()
    };
    (0..rows).map(row_text).collect()
}

/// Whether the terminal's cursor is blinked off just now.
pub(super) fn terminal_cursor_is_hidden(app: &App) -> bool {
    app.cursor_alpha < CURSOR_SHOWN
}

/// As the terminal paints it (`renderer::terminal_pass`).
pub(super) fn terminal_cursor_color() -> Color32 {
    let color = crate::theme::active().cursor_color;
    crate::theme::with_alpha(color, color.a())
}

/// Each session and its shell's process id.
pub(super) fn shells(app: &App) -> Vec<(u32, u32)> {
    let sessions = app.session_state.sessions.iter();
    sessions.map(|entry| (entry.id, entry.shell_pid)).collect()
}

/// Every character on the terminals' screens: what [`super::drawing`] needs
/// to read a terminal's glyphs back. With the size they are drawn in.
pub(super) fn terminal_characters(app: &App) -> (Vec<char>, f32) {
    let mut characters: Vec<char> = Vec::new();
    for entry in &app.session_state.sessions {
        let session = entry.session.read();
        characters.extend(session.term.grid().display_iter().map(|cell| cell.c));
    }
    characters.sort_unstable();
    characters.dedup();
    (characters, app.settings.font_size)
}

fn splits(app: &App) -> Vec<SplitInfo> {
    let state = &app.pane_state;
    let ids = state.group_layout.group_ids();
    ids.iter()
        .filter_map(|id| state.groups.get(id))
        .map(|group| SplitInfo {
            id: group.id,
            panes: group.pane_ids.clone(),
            shows: group.active_pane_id,
        })
        .collect()
}

fn layout(node: &GroupNode) -> String {
    match node {
        GroupNode::Leaf { group_id } => group_id.to_string(),
        GroupNode::Split {
            dir, ratio, a, b, ..
        } => {
            let sign = match dir {
                SplitDir::Horizontal => '|',
                SplitDir::Vertical => '/',
            };
            format!("({} {sign} {} at {ratio:.2})", layout(a), layout(b))
        }
    }
}

fn open_dialogs(app: &App) -> Vec<&'static str> {
    [
        ("new workspace", app.workspace_dialog.is_some()),
        ("edit workspace", app.workspace_edit_dialog.is_some()),
        ("open folders", app.open_folder_dialog.is_some()),
        ("new label", app.show_new_label_dialog.is_some()),
        ("settings", app.show_settings),
        ("shortcuts", app.show_shortcut_help),
        ("switcher", app.show_quick_switcher),
        ("closed sessions", app.show_closed_sessions),
        ("palette", app.palette_open),
        ("search everywhere", app.show_global_search),
        ("find in terminal", app.term_search.active),
        ("find in text", app.text_search.active),
        ("close all", app.show_close_all_confirm),
        ("save changes", app.pending_tab_close.is_some()),
        ("commit", app.show_commit_dialog),
        ("push", app.show_push_dialog),
        ("stage all", app.show_stage_all_confirm),
        ("revert file", app.revert_confirm_file.is_some()),
        ("delete file", app.delete_confirm_file.is_some()),
        ("quit", app.show_quit_confirm),
        ("rename", app.rename_pane_id.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, open)| open.then_some(name))
    .collect()
}
