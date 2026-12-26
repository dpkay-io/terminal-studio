use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub(super) const MAX_SESSIONS: usize = 30;

use crate::editor_group::EditorGroup;
use crate::notes::NoteStore;
use crate::pane_tree::{PaneNode, RemoveResult};
use crate::pty::foreground_worker::ForegroundWorker;
use crate::pty::{available_shells, default_shell, SessionManager, ShellKind};
use crate::shortcuts::ShortcutRegistry;
use crate::sys_monitor::SysMonitor;
use crate::theme;
use crate::updater::UpdateChecker;
use crate::workspace::{WindowId, Workspace, WorkspaceStore};

use super::drag;
use super::labels::LabelRegistry;
use super::multi_window::{
    ExtraWindow, PendingWindowFocus, SaveKind, SavedExtraWindow, WindowView,
};
use super::pane::{
    FileDiffState, FileEditorState, NoteEditorState, PaneContent, PaneEntry, RightTab, SessionEntry,
};
use super::pane_state::PaneState;
use super::persistence::{
    saved_nav_indices, session_data_path, AppSession, RestoredPaneIds, SavedEditorGroup,
    SavedGroupLayout, SavedPane, SavedPaneContent, SavedRightTab, SavedSession,
    SavedWindowNavOrder,
};
use super::run_again::command_to_run_again;
use super::session_state::SessionState;
use super::settings::{windows_data_path, AppSettings};
use super::ui::left_panel::nav_order::NavOrder;
use super::ui::left_panel::LEFT_PANEL_WIDTH_RANGE;
use super::ui::right_panel_size::restored_right_panel_width;
use super::watcher::WatchState;
use super::workspace_order_sync::restored_workspace_order;
use super::{App, CloseAllTarget};

/// Clamp a persisted panel ratio to a safe range, falling back to `default` for NaN/Infinity.
fn safe_ratio(v: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.05, 0.95)
    } else {
        default
    }
}

/// Folder holding the scrollback saved with the session file, which restored
/// sessions read back when they start.
pub(super) fn active_scrollback_dir() -> Option<PathBuf> {
    crate::util::data_dir().map(|d| d.join(ACTIVE_SCROLLBACK_DIR_NAME))
}

const ACTIVE_SCROLLBACK_DIR_NAME: &str = "active_scrollback";

/// Columns and rows a restored session's shell starts at, before the first
/// layout gives it its real size.
pub(super) const RESTORED_TERMINAL_SIZE: (u16, u16) = (80, 24);

/// Read and decompress one saved scrollback file. None when it is missing or
/// unreadable; the session then starts without its old output.
pub(super) fn read_active_scrollback(file: &str) -> Option<Vec<u8>> {
    let compressed = std::fs::read(active_scrollback_dir()?.join(file)).ok()?;
    zstd::decode_all(compressed.as_slice()).ok()
}

/// UI passes egui may run for one frame. egui (0.29+) runs a frame's UI
/// again when a widget asks to discard the first pass (`request_discard`),
/// but this app's UI code acts as it draws (key presses go to the PTY,
/// clicks spawn and close sessions), and that must happen once per frame.
const UI_PASSES_PER_FRAME: std::num::NonZeroUsize = std::num::NonZeroUsize::MIN;

/// Holds egui to `UI_PASSES_PER_FRAME`.
pub(super) fn limit_ui_passes(ctx: &egui::Context) {
    ctx.options_mut(|o| o.max_passes = UI_PASSES_PER_FRAME);
}

/// Styles egui after the active app theme: widget colours and radii, the
/// scroll bars, and which of egui's two styles (dark, light) is in use. That
/// choice follows the app theme rather than the OS, so the OS switching
/// between dark and light can't swap in egui's unstyled default.
pub(super) fn apply_theme_visuals(ctx: &egui::Context) {
    use egui::{CornerRadius, Shadow, Stroke, Visuals};
    let t = theme::active();
    // First, so the visuals and style below go to the style in use.
    ctx.set_theme(if t.is_light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
    let mut vis = if t.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    vis.panel_fill = t.bg_panel_fill;
    vis.window_fill = t.bg_term;
    vis.window_corner_radius = CornerRadius::same(theme::R_LG);
    vis.window_shadow = Shadow::NONE;
    vis.popup_shadow = Shadow::NONE;
    vis.widgets.noninteractive.bg_fill = t.surface0;
    vis.widgets.inactive.bg_fill = t.surface0;
    vis.widgets.hovered.bg_fill = t.surface1;
    vis.widgets.active.bg_fill = t.surface2;
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.subtext0);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.overlay0);
    vis.selection.bg_fill = t.selection_bg;
    for state in [
        &mut vis.widgets.noninteractive,
        &mut vis.widgets.inactive,
        &mut vis.widgets.hovered,
        &mut vis.widgets.active,
        &mut vis.widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(theme::R_MD);
    }
    vis.override_text_color = Some(t.text);
    // A text box's placeholder is drawn in egui's weak text colour, and
    // egui 0.28 drew placeholders in the text colour (`override_text_color`
    // reached them); 0.29+ dims them. The app shows no other weak text.
    vis.weak_text_color = vis.override_text_color;
    ctx.set_visuals(vis);

    let mut style = (*ctx.global_style()).clone();
    theme::apply_widget_metrics(&mut style);
    style.always_scroll_the_only_direction = true;
    ctx.set_global_style(style);
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        let ctx = cc.egui_ctx.clone();

        // The app's menu bar, quit and full-screen hooks belong to a real
        // window; there is none when tests run the app.
        #[cfg(target_os = "macos")]
        if eframe::wgpu::rwh::HasWindowHandle::window_handle(cc).is_ok() {
            super::macos_quit::install(&ctx);
            super::macos_menu::install(&ctx);
            super::macos_fullscreen::install();
        }

        // Reset egui's persisted widget data if the app version changed.
        // This prevents corrupted state from old crashed sessions.
        {
            let version_key = egui::Id::unique("__ts_version");
            let stored: Option<String> = cc.egui_ctx.data_mut(|d| d.get_persisted(version_key));
            let current = env!("CARGO_PKG_VERSION").to_string();
            if stored.as_deref() != Some(&current) {
                cc.egui_ctx.memory_mut(|mem| mem.data.clear());
                cc.egui_ctx
                    .data_mut(|d| d.insert_persisted(version_key, current));
            }
        }

        limit_ui_passes(&cc.egui_ctx);
        super::window_zoom::disable_builtin_shortcuts(&cc.egui_ctx);
        apply_theme_visuals(&cc.egui_ctx);

        cc.egui_ctx.set_fonts(super::fonts::definitions());

        let mgr = SessionManager::new(ctx.clone());
        let loaded_settings = AppSettings::load();
        let last_update_check = loaded_settings.last_update_check;
        let show_sys_monitor = loaded_settings.show_sys_monitor;
        let scrollback_saver =
            super::scrollback_saver::ScrollbackSaver::spawn(active_scrollback_dir(), ctx.clone());
        scrollback_saver.set_enabled(loaded_settings.save_scrollback_on_exit);
        let (subdir_load_tx, subdir_load_rx) = std::sync::mpsc::channel();
        let workspace_store = WorkspaceStore::load();
        let note_store = NoteStore::load(&ctx, &workspace_store.workspaces);
        let mut app = App {
            session_manager: mgr,
            session_state: SessionState::new(),
            pane_state: PaneState::new(),
            right_tab: RightTab::Directory,
            shown_md_tabs: HashMap::new(),
            watch_state: WatchState::new(ctx.clone()),
            workspace_store,
            active_group: None,
            last_pane_per_group: HashMap::new(),
            workspace_dialog: None,
            workspace_edit_dialog: None,
            open_folder_dialog: None,
            open_queue: Default::default(),
            note_file_picks: Default::default(),
            drop_pane_rects: Vec::new(),
            workspace_panel_ratio: 0.35,
            workspace_panel_collapsed: false,
            workspace_search_query: String::new(),
            note_store,
            label_registry: LabelRegistry::load(),
            notes_panel_ratio: 0.35,
            notes_panel_collapsed: false,
            notes_panel_preview: false,
            left_panel_width: theme::LEFT_SIDEBAR_W,
            right_panel_width: theme::RIGHT_SIDEBAR_W,
            show_left_panel: true,
            show_right_panel: true,
            show_settings: false,
            settings_saved_at: None,
            show_shortcut_help: false,
            show_quick_switcher: false,
            quick_switcher_query: String::new(),
            quick_switcher_selected_ws: None,
            quick_switcher_search_active: false,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            recent_files: crate::app::persistence::load_recent_files(),
            palette_debouncer: crate::app::ui::debounce::Debouncer::new(
                std::time::Duration::from_millis(150),
            ),
            pending_palette_open_file: None,
            show_closed_sessions: false,
            closed_sessions_query: String::new(),
            closed_sessions_selected: 0,
            closed_sessions_cache: None,
            shortcut_registry: ShortcutRegistry::new(),
            settings: loaded_settings,
            active_term_geo: None,
            last_focused_sid: None,
            focus_history: Default::default(),
            not_started: Default::default(),
            active_term_ui_id: None,
            resize_debounce: Default::default(),
            scroll_accum: HashMap::new(),
            workers: super::worker_manager::WorkerManager {
                foreground_worker: ForegroundWorker::spawn(),
                git_worker: super::git_worker::GitWorker::spawn(ctx.clone()),
                workspace_git_worker: super::workspace_git_worker::WorkspaceGitWorker::spawn(
                    ctx.clone(),
                ),
                search_worker: crate::search_worker::SearchWorker::spawn(ctx.clone()),
                file_search_worker: crate::file_search_worker::FileSearchWorker::spawn(ctx.clone()),
                palette_file_search: crate::file_search_worker::FileSearchWorker::spawn(
                    ctx.clone(),
                ),
                sys_monitor: if show_sys_monitor {
                    SysMonitor::spawn(ctx.clone(), Duration::from_secs(2))
                } else {
                    None
                },
                update_checker: UpdateChecker::spawn(ctx.clone(), last_update_check),
                scrollback_saver,
            },
            was_focused: true,
            other_widget_had_keyboard: false,
            first_frame: true,
            available_shells: available_shells(),
            cursor_alpha: super::cursor_blink::CURSOR_SHOWN,
            cursor_blink: super::cursor_blink::CursorBlink::new(crate::clock::now()),
            last_egui_gc: crate::clock::now(),
            term_selection: None,
            term_selecting: false,
            selection_term_geo: None,
            selection_autoscroll: Default::default(),
            term_selection_sid: None,
            raw_intercepted_keys: Vec::new(),
            held_text_deleting_keys: Vec::new(),
            parked_focus: None,
            extra_windows: Vec::new(),
            next_window_id: 1,
            current_window_id: None,
            deferred_saves: Default::default(),
            cached_cell_size: None,
            subdir_cache: HashMap::new(),
            subdir_load_tx,
            subdir_load_rx,
            subdir_loading: HashSet::new(),
            last_title_sent: None,
            session_search_query: String::new(),
            session_search_active: false,
            dir_search_query: String::new(),
            dir_search_active: false,
            dir_search_debouncer: crate::app::ui::debounce::Debouncer::new(Duration::from_millis(
                150,
            )),
            dir_search_changed_at: crate::clock::now(),
            md_prefer_preview: false,
            term_search: crate::search::SearchState::new(),
            text_search: crate::search::TextSearchState::new(),
            show_global_search: false,
            global_search_query: String::new(),
            global_search_debouncer: crate::app::ui::debounce::Debouncer::new(
                Duration::from_millis(200),
            ),
            global_search_selected: 0,
            global_search_takes_keyboard: false,
            nav_order: Default::default(),
            nav_list_hovered: false,
            nav_panes_buf: Vec::new(),
            workspace_order: Default::default(),
            workspace_list_hovered: false,
            session_sort: Default::default(),
            workspace_sort: Default::default(),
            session_time_order: Default::default(),
            workspace_time_order: Default::default(),
            workspace_items_buf: Vec::new(),
            nav_sections_buf: HashMap::new(),
            session_list_bufs: Default::default(),
            workspace_list_bufs: Default::default(),
            shown_panes_buf: Vec::new(),
            list_matcher: Default::default(),
            detected_urls: Vec::new(),
            detected_md_paths: Vec::new(),
            detection_lines_hash: HashMap::new(),
            auto_opened_md: HashSet::new(),
            terminal_md_content: HashMap::new(),
            drag_state: drag::DragState::new(),
            deferred_spawn: None,
            deferred_new_file: false,
            deferred_duplicate: false,
            deferred_split: None,
            deferred_close_pane: false,
            deferred_unsplit: None,
            rename_pane_id: None,
            rename_text: String::new(),
            rename_site: Default::default(),
            tab_bar_actions: Default::default(),
            scroll_to_pane: None,
            reveal_file_path: None,
            reveal_highlight: None,
            deferred_open_workspace: None,
            show_close_all_confirm: false,
            pending_tab_close: None,
            close_all_frames_open: 0,
            close_all_target: CloseAllTarget::default(),
            show_quit_confirm: false,
            quit_confirmed: false,
            session_workspace_filter: None,
            session_label_filter: None,
            new_label_dialog: None,
            pending_window_focus: None,
            pending_diff_panes: HashMap::new(),
            pending_diff_click: None,
            file_load_results: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            md_load_results: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            flash: super::feedback::FlashManager::new(),
            last_synced_editor_paths: std::collections::HashSet::new(),
            last_click_time: crate::clock::now(),
            last_click_cell: (0, 0),
            click_count: 0,
            command_start_times: HashMap::new(),
            completed_badges: std::collections::HashSet::new(),
            zoomed_pane_id: None,
            show_commit_dialog: false,
            commit_message: String::new(),
            commit_amend: false,
            commit_dialog_focus_requested: false,
            show_push_dialog: false,
            push_force: false,
            push_in_progress: false,
            push_error: None,
            show_stage_all_confirm: false,
            revert_confirm_file: None,
            delete_confirm_file: None,
            optimistic_git_overrides: std::collections::HashMap::new(),
            context_menu_pos: None,
            last_right_panel_cwd: None,
            spawn_guard: super::spawn_guard::SpawnGuard::default(),
            restart_attempted: false,
            restart_requested: false,
        };

        let (init_cols, init_rows) = {
            const CELL_W: f32 = 8.4;
            const CELL_H: f32 = 18.0;
            let est_w = (1280.0 - theme::LEFT_SIDEBAR_W - 300.0 - 4.0).max(100.0);
            let est_h = (800.0 - theme::TITLEBAR_H - theme::HEADER_H - 4.0).max(50.0);
            let cols = ((est_w / CELL_W) as u16).max(80);
            let rows = ((est_h / CELL_H) as u16).max(24);
            (cols, rows)
        };

        app.load_windows();

        let did_restore = app.settings.restore_last_session && app.restore_session();
        if !did_restore {
            let cwd = app
                .settings
                .default_workspace_id
                .and_then(|id| app.workspace_store.workspaces.iter().find(|w| w.id == id))
                .map(|w| w.path.clone());
            app.spawn_session(&app.configured_shell(), init_cols, init_rows, cwd);
            if let Some(ws_id) = app.settings.default_workspace_id {
                app.active_group = Some(ws_id);
            }
        }
        app
    }

    pub(super) fn spawn_session(
        &mut self,
        shell: &ShellKind,
        cols: u16,
        rows: u16,
        cwd: Option<PathBuf>,
    ) -> Option<u32> {
        self.spawn_session_inner(shell, cols, rows, cwd, None)
    }

    pub(super) fn spawn_session_with_scrollback(
        &mut self,
        shell: &ShellKind,
        cols: u16,
        rows: u16,
        cwd: Option<PathBuf>,
        scrollback: Option<&[u8]>,
    ) -> Option<u32> {
        self.spawn_session_inner(shell, cols, rows, cwd, scrollback)
    }

    fn spawn_session_inner(
        &mut self,
        shell: &ShellKind,
        cols: u16,
        rows: u16,
        cwd: Option<PathBuf>,
        pre_inject: Option<&[u8]>,
    ) -> Option<u32> {
        let live_count = self.session_state.sessions.len();
        if live_count >= MAX_SESSIONS {
            log::error!("session cap reached ({live_count}/{MAX_SESSIONS}), refusing to spawn");
            self.flash.trigger(
                super::feedback::FlashTarget::Global,
                super::feedback::FlashKind::Error,
            );
            return None;
        }

        use super::spawn_guard::{
            SpawnDecision, MAX_SPAWNS_IN_WINDOW, SPAWN_RATE_WINDOW, STRIKES_TO_TRIP,
        };
        let refused = match self.spawn_guard.check(crate::clock::now()) {
            SpawnDecision::Allow => false,
            SpawnDecision::RateLimited {
                strikes,
                new_strike,
            } => {
                if new_strike {
                    log::warn!(
                        "spawn rate limit hit ({MAX_SPAWNS_IN_WINDOW} spawns in {SPAWN_RATE_WINDOW:?}), strike {strikes}/{STRIKES_TO_TRIP}"
                    );
                }
                true
            }
            SpawnDecision::Tripped { just_now } => {
                if just_now {
                    log::error!(
                        "spawn circuit breaker tripped: sessions kept spawning for {STRIKES_TO_TRIP} windows; spawning disabled until restart"
                    );
                }
                true
            }
        };
        if refused {
            self.flash.trigger(
                super::feedback::FlashTarget::Global,
                super::feedback::FlashKind::Error,
            );
            return None;
        }

        match self.session_manager.spawn(
            cols,
            rows,
            cwd,
            shell,
            self.settings.scrollback_lines,
            pre_inject,
        ) {
            Ok((
                id,
                session,
                master,
                pty_tx,
                shell_pid,
                alive,
                is_active,
                injected_lines,
                hangup,
            )) => {
                let scrollback_tracking = self.workers.scrollback_saver.track(id, &session);
                let entry = SessionEntry {
                    id,
                    session,
                    pty_tx,
                    master,
                    shell_pid,
                    alive,
                    is_active,
                    pending_command: None,
                    shell: shell.clone(),
                    restore_scroll_ready: false,
                    restore_scroll_lines: if injected_lines > 0 {
                        Some(injected_lines)
                    } else {
                        None
                    },
                    restore_title: None,
                    claude_session_id: None,
                    hangup,
                    render_snapshot: Default::default(),
                    _scrollback_tracking: scrollback_tracking,
                };
                if self.session_state.active_id.is_none() {
                    self.session_state.active_id = Some(id);
                }
                self.session_state.uninit_sessions.insert(id);
                self.session_state.sessions.push(entry);
                if self.pane_state.panes.is_empty() {
                    let pane_id = self.pane_state.next_pane_id;
                    self.pane_state.next_pane_id += 1;
                    self.pane_state.panes.push(PaneEntry {
                        id: pane_id,
                        content: PaneContent::Terminal(id),
                        manual_width: None,
                        last_size: (cols, rows),
                        labels: vec![],
                        last_active_at: crate::util::now_millis(),
                        workspace_id: self.active_group,
                    });
                    self.pane_state.pane_trees.insert(
                        pane_id,
                        PaneNode::Leaf {
                            pane_id,
                            last_size: (cols, rows),
                        },
                    );
                    if self.pane_state.groups.is_empty() {
                        let gid = self.pane_state.create_group(pane_id);
                        self.pane_state.group_layout =
                            crate::editor_group::GroupNode::Leaf { group_id: gid };
                        self.pane_state.focused_group_id = gid;
                    } else {
                        self.pane_state.add_pane_to_group(
                            self.pane_state.focused_group_id,
                            pane_id,
                            None,
                        );
                    }
                    self.pane_state.active_pane_id = Some(pane_id);
                }
                Some(id)
            }
            Err(e) => {
                log::error!("Failed to spawn session: {e}");
                self.flash.trigger(
                    super::feedback::FlashTarget::Global,
                    super::feedback::FlashKind::Error,
                );
                None
            }
        }
    }

    pub(super) fn configured_shell(&self) -> ShellKind {
        if let Some(name) = &self.settings.default_shell {
            self.available_shells
                .iter()
                .find(|s| s.display_name() == name)
                .cloned()
                .unwrap_or_else(default_shell)
        } else {
            default_shell()
        }
    }

    /// Derive CWD from the active pane, regardless of its content type.
    /// The folder the git panel's file paths are relative to: the active
    /// pane's repository root (a terminal may be in a folder inside it), or
    /// its folder outside a repository. Read from the watcher's data: no file
    /// system access here.
    pub(super) fn active_git_base(&self) -> Option<PathBuf> {
        let cwd = self.active_pane_cwd()?;
        let root = self
            .watch_state
            .as_ref()
            .and_then(|ws| ws.dir_data.get(&cwd))
            .and_then(|d| d.git_root.as_deref());
        Some(super::git_paths::status_base(&cwd, root))
    }

    pub(super) fn active_pane_cwd(&self) -> Option<PathBuf> {
        let pane = self
            .pane_state
            .active_pane_id
            .and_then(|id| self.pane_state.find(id))?;
        match &pane.content {
            PaneContent::Terminal(sid) => self
                .session_state
                .sessions
                .iter()
                .find(|e| e.id == *sid)
                .and_then(|e| {
                    let cwd = e.session.read().cwd.clone();
                    if cwd.as_os_str().is_empty() {
                        None
                    } else {
                        Some(cwd)
                    }
                }),
            PaneContent::DeferredTerminal { cwd, .. } => cwd.clone(),
            PaneContent::FileEditor(ed) => self
                .workspace_path(ed.workspace_id)
                .or_else(|| crate::util::parent_dir(&ed.path)),
            PaneContent::FileDiff(d) => {
                let ws = self.workspace_store.find_for_cwd(&d.path);
                ws.map(|w| w.path.clone())
                    .or_else(|| d.path.parent().map(|p| p.to_path_buf()))
            }
            PaneContent::NoteEditor(ne) => self.workspace_path(ne.workspace_id),
            PaneContent::ConflictResolver(cr) => cr.path.parent().map(|p| p.to_path_buf()),
        }
    }

    pub(super) fn active_pane_file_path(&self) -> Option<PathBuf> {
        let pane = self
            .pane_state
            .active_pane_id
            .and_then(|id| self.pane_state.find(id))?;
        match &pane.content {
            PaneContent::FileEditor(ed) => Some(ed.path.clone()),
            PaneContent::FileDiff(d) => Some(d.path.clone()),
            PaneContent::ConflictResolver(cr) => Some(cr.path.clone()),
            _ => None,
        }
    }

    fn workspace_path(&self, ws_id: Option<u64>) -> Option<PathBuf> {
        ws_id.and_then(|wid| {
            self.workspace_store
                .workspaces
                .iter()
                .find(|w| w.id == wid)
                .map(|w| w.path.clone())
        })
    }

    /// The workspace a pane belongs to: the single rule behind tab grouping,
    /// the workspace filter, every workspace colour (session list, tab bar,
    /// split header, title bar) and the workspace cards.
    pub(super) fn pane_group(
        sessions: &[SessionEntry],
        ws_store: &WorkspaceStore,
        pane: &PaneEntry,
    ) -> Option<u64> {
        Self::pane_group_by(ws_store, pane, |sid| {
            sessions
                .iter()
                .find(|e| e.id == sid)
                .map(|e| e.session.read().cwd.clone())
        })
    }

    /// [`Self::pane_group`] with the terminal's live folder looked up by
    /// `terminal_cwd`. In order: the workspace holding the pane's folder (its
    /// shell's directory, a deferred terminal's saved one, a file's path),
    /// then the workspace recorded on the content, then the one it was opened
    /// in. A recorded workspace that has been deleted is skipped, so its
    /// panes join "Other" instead of a group nothing else shows.
    pub(super) fn pane_group_by(
        ws_store: &WorkspaceStore,
        pane: &PaneEntry,
        terminal_cwd: impl FnOnce(u32) -> Option<PathBuf>,
    ) -> Option<u64> {
        let by_folder = |path: &Path| {
            (!path.as_os_str().is_empty())
                .then(|| ws_store.find_for_cwd(path))
                .flatten()
                .map(|w| w.id)
        };
        let existing = |id: Option<u64>| id.filter(|&id| ws_store.find(id).is_some());
        let own = match &pane.content {
            PaneContent::Terminal(sid) => terminal_cwd(*sid).as_deref().and_then(by_folder),
            PaneContent::DeferredTerminal { cwd, .. } => cwd.as_deref().and_then(by_folder),
            PaneContent::FileEditor(ed) => by_folder(&ed.path).or(existing(ed.workspace_id)),
            PaneContent::FileDiff(d) => by_folder(&d.path).or(existing(d.workspace_id)),
            PaneContent::NoteEditor(ne) => existing(ne.workspace_id),
            PaneContent::ConflictResolver(cr) => by_folder(&cr.path),
        };
        own.or_else(|| existing(pane.workspace_id))
    }

    /// The workspace a pane belongs to now (by `pane_group`: its folder
    /// first, then the workspace it was opened in), if that still exists.
    pub(super) fn pane_workspace<'a>(
        sessions: &[SessionEntry],
        ws_store: &'a WorkspaceStore,
        pane: &PaneEntry,
    ) -> Option<&'a Workspace> {
        ws_store.find(Self::pane_group(sessions, ws_store, pane)?)
    }

    pub(super) fn pane_matches_tab_filter(
        pane: &PaneEntry,
        sessions: &[SessionEntry],
        ws_store: &WorkspaceStore,
        ws_filter: Option<Option<u64>>,
        label_filter: Option<super::labels::LabelId>,
    ) -> bool {
        if let Some(ws_filter) = ws_filter {
            let pane_ws = Self::pane_group(sessions, ws_store, pane);
            if pane_ws != ws_filter {
                return false;
            }
        }
        if let Some(label_filter) = label_filter {
            if !pane.labels.contains(&label_filter) {
                return false;
            }
        }
        true
    }

    pub(super) fn pane_passes_tab_filter(&self, pane: &PaneEntry) -> bool {
        Self::pane_matches_tab_filter(
            pane,
            &self.session_state.sessions,
            &self.workspace_store,
            self.session_workspace_filter,
            self.session_label_filter,
        )
    }

    /// Ids of every pane the active tab filter lets through — the candidate set
    /// for Ctrl+Tab cycling.
    pub(super) fn tab_cycle_candidates(&self) -> Vec<u32> {
        self.pane_state
            .panes
            .iter()
            .filter(|p| self.pane_passes_tab_filter(p))
            .map(|p| p.id)
            .collect()
    }

    /// Where a new tab goes so the session list's filters still show it.
    pub(super) fn new_pane_scope(&self) -> super::new_pane_scope::NewPaneScope {
        super::new_pane_scope::NewPaneScope::from_filters(
            self.session_workspace_filter,
            self.session_label_filter,
            self.active_group,
        )
    }

    pub(super) fn has_active_tab_filter(&self) -> bool {
        self.session_workspace_filter.is_some() || self.session_label_filter.is_some()
    }

    pub(super) fn ensure_active_pane_visible(&mut self) {
        if !self.has_active_tab_filter() {
            return;
        }
        let ws_filter = self.session_workspace_filter;
        let label_filter = self.session_label_filter;

        let group_ids: Vec<crate::editor_group::GroupId> =
            self.pane_state.groups.keys().copied().collect();
        for gid in group_ids {
            let (active_pid, pane_ids) = match self.pane_state.groups.get(&gid) {
                Some(g) => match g.active_pane_id {
                    Some(pid) => (pid, g.pane_ids.clone()),
                    None => continue,
                },
                None => continue,
            };

            let active_passes = self
                .pane_state
                .panes
                .iter()
                .find(|p| p.id == active_pid)
                .map(|p| {
                    Self::pane_matches_tab_filter(
                        p,
                        &self.session_state.sessions,
                        &self.workspace_store,
                        ws_filter,
                        label_filter,
                    )
                })
                .unwrap_or(false);

            if active_passes {
                continue;
            }

            let first_visible = pane_ids
                .iter()
                .find(|&&pid| {
                    self.pane_state
                        .panes
                        .iter()
                        .find(|p| p.id == pid)
                        .map(|p| {
                            Self::pane_matches_tab_filter(
                                p,
                                &self.session_state.sessions,
                                &self.workspace_store,
                                ws_filter,
                                label_filter,
                            )
                        })
                        .unwrap_or(false)
                })
                .copied();

            if let Some(new_pid) = first_visible {
                if let Some(g) = self.pane_state.groups.get_mut(&gid) {
                    g.activate(new_pid);
                }
                if self.pane_state.focused_group_id == gid {
                    self.pane_state.active_pane_id = Some(new_pid);
                }
            }
        }
    }

    pub(super) fn active_workspace(&self) -> Option<&Workspace> {
        self.workspace_store.find(self.active_group?)
    }

    /// The workspace of what is on screen: the focused pane's (by
    /// `pane_group`, so it follows a `cd` at once), or the selected group
    /// when no pane is focused. The title bar and the workspace cards show
    /// this, so they always agree with the focused tab's row, tab and header.
    pub(super) fn shown_group(&self) -> Option<u64> {
        let focused = self
            .pane_state
            .active_pane_id
            .and_then(|pid| self.pane_state.find(pid));
        match focused {
            Some(pane) => {
                Self::pane_group(&self.session_state.sessions, &self.workspace_store, pane)
            }
            None => self.active_group,
        }
    }

    /// The workspace behind [`Self::shown_group`], if it exists.
    pub(super) fn shown_workspace(&self) -> Option<&Workspace> {
        self.workspace_store.find(self.shown_group()?)
    }

    pub(super) fn open_workspace_in_new_window(&mut self, _ctx: &egui::Context, ws_id: u64) {
        if self.extra_windows.iter().any(|w| w.workspace_id == ws_id) {
            return;
        }

        let ws_name = match self
            .workspace_store
            .workspaces
            .iter()
            .find(|w| w.id == ws_id)
        {
            Some(ws) => ws.name.clone(),
            None => return,
        };

        let win_id = WindowId(self.next_window_id);
        self.next_window_id += 1;

        let viewport_id = egui::ViewportId::from_hash_of(("extra_window", win_id.0));
        let title = format!("{} — Terminal Studio", ws_name);

        if let Some(ws) = self
            .workspace_store
            .workspaces
            .iter_mut()
            .find(|w| w.id == ws_id)
        {
            ws.host_window_id = Some(win_id.clone());
        }
        self.workspace_store.save();

        let mut view = WindowView::new_for_workspace(ws_id);
        view.session_workspace_filter = Some(Some(ws_id));
        let initial_pane = self
            .pane_state
            .panes
            .iter()
            .find(|p| {
                Self::pane_group(&self.session_state.sessions, &self.workspace_store, p)
                    == Some(ws_id)
            })
            .map(|p| p.id);
        view.active_pane_id = initial_pane;
        if let Some(pid) = initial_pane {
            view.last_pane_per_group.insert(Some(ws_id), pid);
            if let Some(pane) = self.pane_state.panes.iter().find(|p| p.id == pid) {
                if let PaneContent::Terminal(sid) = pane.content {
                    view.active_id = Some(sid);
                }
            }
        }

        self.extra_windows.push(ExtraWindow {
            id: win_id,
            workspace_id: ws_id,
            viewport_id,
            title,
            inner_size: [1280.0, 800.0],
            view,
            close_requested: false,
        });
        self.save_windows();

        if self.current_window_id.is_none() && self.active_group == Some(ws_id) {
            self.active_group = None;
            self.pane_state.active_pane_id = None;
            self.session_state.active_id = None;
        }
    }

    pub(super) fn swap_view(&mut self, view: &mut WindowView) {
        use std::mem::swap;
        swap(&mut self.active_group, &mut view.active_group);
        swap(
            &mut self.pane_state.active_pane_id,
            &mut view.active_pane_id,
        );
        swap(&mut self.session_state.active_id, &mut view.active_id);
        swap(&mut self.last_pane_per_group, &mut view.last_pane_per_group);
        swap(&mut self.last_focused_sid, &mut view.last_focused_sid);
        swap(&mut self.focus_history, &mut view.focus_history);
        swap(&mut self.last_title_sent, &mut view.last_title_sent);
        swap(&mut self.not_started, &mut view.not_started);
        swap(&mut self.right_tab, &mut view.right_tab);
        swap(&mut self.shown_md_tabs, &mut view.shown_md_tabs);
        swap(
            &mut self.workspace_panel_ratio,
            &mut view.workspace_panel_ratio,
        );
        swap(
            &mut self.workspace_panel_collapsed,
            &mut view.workspace_panel_collapsed,
        );
        swap(&mut self.notes_panel_ratio, &mut view.notes_panel_ratio);
        swap(
            &mut self.notes_panel_collapsed,
            &mut view.notes_panel_collapsed,
        );
        swap(&mut self.notes_panel_preview, &mut view.notes_panel_preview);
        swap(&mut self.left_panel_width, &mut view.left_panel_width);
        swap(&mut self.right_panel_width, &mut view.right_panel_width);
        swap(&mut self.show_left_panel, &mut view.show_left_panel);
        swap(&mut self.show_right_panel, &mut view.show_right_panel);
        swap(&mut self.show_settings, &mut view.show_settings);
        swap(&mut self.show_shortcut_help, &mut view.show_shortcut_help);
        swap(&mut self.show_quick_switcher, &mut view.show_quick_switcher);
        swap(
            &mut self.quick_switcher_query,
            &mut view.quick_switcher_query,
        );
        swap(
            &mut self.quick_switcher_selected_ws,
            &mut view.quick_switcher_selected_ws,
        );
        swap(
            &mut self.quick_switcher_search_active,
            &mut view.quick_switcher_search_active,
        );
        swap(&mut self.workspace_dialog, &mut view.workspace_dialog);
        swap(
            &mut self.workspace_edit_dialog,
            &mut view.workspace_edit_dialog,
        );
        swap(&mut self.active_term_geo, &mut view.active_term_geo);
        swap(&mut self.active_term_ui_id, &mut view.active_term_ui_id);
        swap(&mut self.was_focused, &mut view.was_focused);
        swap(
            &mut self.other_widget_had_keyboard,
            &mut view.other_widget_had_keyboard,
        );
        swap(
            &mut self.session_workspace_filter,
            &mut view.session_workspace_filter,
        );
        swap(&mut self.nav_order, &mut view.nav_order);
        swap(&mut self.nav_list_hovered, &mut view.nav_list_hovered);
        swap(&mut self.workspace_order, &mut view.workspace_order);
        swap(&mut self.session_sort, &mut view.session_sort);
        swap(&mut self.workspace_sort, &mut view.workspace_sort);
        swap(&mut self.session_time_order, &mut view.session_time_order);
        swap(
            &mut self.workspace_time_order,
            &mut view.workspace_time_order,
        );
        swap(
            &mut self.workspace_list_hovered,
            &mut view.workspace_list_hovered,
        );
        {
            let temp = view.focused_group_id;
            view.focused_group_id = Some(self.pane_state.focused_group_id);
            if let Some(gid) = temp {
                self.pane_state.focused_group_id = gid;
            }
        }
    }

    pub(super) fn save_windows(&self) {
        if !self
            .deferred_saves
            .may_save_now(self.current_window_id.is_some(), SaveKind::Windows)
        {
            return;
        }
        let Some(path) = windows_data_path() else {
            return;
        };
        let saved: Vec<SavedExtraWindow> = self
            .extra_windows
            .iter()
            .map(|w| SavedExtraWindow {
                id: w.id.clone(),
                workspace_id: w.workspace_id,
                inner_size: w.inner_size,
                workspace_panel_ratio: Some(w.view.workspace_panel_ratio),
                workspace_panel_collapsed: Some(w.view.workspace_panel_collapsed),
                notes_panel_ratio: Some(w.view.notes_panel_ratio),
                notes_panel_collapsed: Some(w.view.notes_panel_collapsed),
                notes_panel_preview: Some(w.view.notes_panel_preview),
                left_panel_width: Some(w.view.left_panel_width),
                right_panel_width: Some(w.view.right_panel_width),
            })
            .collect();
        if let Ok(text) = serde_json::to_string_pretty(&saved) {
            if let Err(e) = crate::util::atomic_write(&path, &text) {
                log::error!("failed to save windows data: {e}");
            }
        }
    }

    pub(super) fn load_windows(&mut self) {
        let Some(path) = windows_data_path() else {
            return;
        };
        let Some(saved) = crate::util::safe_json_load::<Vec<SavedExtraWindow>>(&path) else {
            return;
        };
        let mut max_id: u64 = self.next_window_id.saturating_sub(1);
        for s in saved {
            let ws_exists = self
                .workspace_store
                .workspaces
                .iter()
                .any(|w| w.id == s.workspace_id);
            if !ws_exists {
                continue;
            }
            max_id = max_id.max(s.id.0);
            if let Some(ws) = self
                .workspace_store
                .workspaces
                .iter_mut()
                .find(|w| w.id == s.workspace_id)
            {
                ws.host_window_id = Some(s.id.clone());
            }
            let ws_name = self
                .workspace_store
                .workspaces
                .iter()
                .find(|w| w.id == s.workspace_id)
                .map(|w| w.name.clone())
                .unwrap_or_default();
            let title = format!("{} — Terminal Studio", ws_name);
            let mut view = WindowView::new_for_workspace(s.workspace_id);
            view.session_workspace_filter = Some(Some(s.workspace_id));
            if let Some(v) = s.workspace_panel_ratio {
                view.workspace_panel_ratio = v;
            }
            if let Some(v) = s.workspace_panel_collapsed {
                view.workspace_panel_collapsed = v;
            }
            if let Some(v) = s.notes_panel_ratio {
                view.notes_panel_ratio = v;
            }
            if let Some(v) = s.notes_panel_collapsed {
                view.notes_panel_collapsed = v;
            }
            if let Some(v) = s.notes_panel_preview {
                view.notes_panel_preview = v;
            }
            if let Some(v) = s.left_panel_width {
                view.left_panel_width = v.clamp(
                    *LEFT_PANEL_WIDTH_RANGE.start(),
                    *LEFT_PANEL_WIDTH_RANGE.end(),
                );
            }
            if let Some(v) = s.right_panel_width {
                view.right_panel_width = restored_right_panel_width(v);
            }
            let viewport_id = egui::ViewportId::from_hash_of(("extra_window", s.id.0));
            self.extra_windows.push(ExtraWindow {
                id: s.id,
                workspace_id: s.workspace_id,
                viewport_id,
                title,
                inner_size: s.inner_size,
                view,
                close_requested: false,
            });
        }
        self.next_window_id = max_id + 1;
        self.workspace_store.save();
    }

    pub(super) fn activate_pane(&mut self, pid: u32) {
        self.pane_state.active_pane_id = Some(pid);
        if let Some(gid) = self.pane_state.group_of(pid) {
            self.pane_state.focused_group_id = gid;
            if let Some(g) = self.pane_state.groups.get_mut(&gid) {
                g.activate(pid);
            }
        }
        let now = crate::util::now_millis();
        if let Some(pane) = self.pane_state.panes.iter_mut().find(|p| p.id == pid) {
            pane.last_active_at = now;
            match &pane.content {
                PaneContent::Terminal(sid) => {
                    let sid = *sid;
                    self.session_state.active_id = Some(sid);
                    self.update_is_active_flags();
                }
                // Nothing to reveal for an untitled buffer: it has no file yet.
                PaneContent::FileEditor(ed) if ed.untitled => {}
                PaneContent::FileEditor(ed) => {
                    self.reveal_file_path = Some(ed.path.clone());
                }
                PaneContent::FileDiff(d) => {
                    self.reveal_file_path = Some(d.path.clone());
                }
                PaneContent::ConflictResolver(cr) => {
                    self.reveal_file_path = Some(cr.path.clone());
                }
                _ => {}
            }
        }
    }

    pub(super) fn activate_and_scroll_to_pane(&mut self, pid: u32) {
        self.activate_pane(pid);
        self.scroll_to_pane = Some(pid);
    }

    pub(super) fn switch_group(&mut self, group: Option<u64>, cols: u16, rows: u16) {
        self.active_group = group;
        self.auto_opened_md.clear();

        if let Some(ws_id) = group {
            let now = crate::clock::system_now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if let Some(ws) = self
                .workspace_store
                .workspaces
                .iter_mut()
                .find(|w| w.id == ws_id)
            {
                ws.last_activated = now;
            }
            self.workspace_store.save();
        }

        let panes_in_group: Vec<u32> = self
            .pane_state
            .panes
            .iter()
            .filter(|p| {
                Self::pane_group(&self.session_state.sessions, &self.workspace_store, p) == group
            })
            .map(|p| p.id)
            .collect();

        if let Some(&last_pid) = self.last_pane_per_group.get(&group) {
            if panes_in_group.contains(&last_pid) {
                self.activate_pane(last_pid);
                return;
            }
        }

        if let Some(&first_pid) = panes_in_group.first() {
            self.activate_pane(first_pid);
            return;
        }

        let cwd = group.and_then(|ws_id| {
            self.workspace_store
                .workspaces
                .iter()
                .find(|w| w.id == ws_id)
                .map(|w| w.path.clone())
        });
        if let Some(sid) = self.spawn_session(&self.configured_shell(), cols, rows, cwd) {
            self.session_state.active_id = Some(sid);
            if !self
                .pane_state
                .panes
                .iter()
                .any(|p| matches!(&p.content, PaneContent::Terminal(s) if *s == sid))
            {
                let pane_id = self.pane_state.next_pane_id;
                self.pane_state.next_pane_id += 1;
                self.pane_state.panes.push(PaneEntry {
                    id: pane_id,
                    content: PaneContent::Terminal(sid),
                    manual_width: None,
                    last_size: (cols, rows),
                    labels: vec![],
                    last_active_at: crate::util::now_millis(),
                    workspace_id: self.active_group,
                });
                self.pane_state.pane_trees.insert(
                    pane_id,
                    PaneNode::Leaf {
                        pane_id,
                        last_size: (cols, rows),
                    },
                );
                self.pane_state
                    .add_pane_to_group(self.pane_state.focused_group_id, pane_id, None);
                self.activate_pane(pane_id);
            } else {
                self.update_is_active_flags();
            }
        }
    }

    /// Navigate to a workspace, respecting multi-window ownership.
    /// If the workspace is hosted in a different extra window, focuses that window.
    /// If in an extra window and the target isn't this window's workspace, routes
    /// to the correct window (main or another extra).
    pub(super) fn navigate_to_workspace(&mut self, ws_id_raw: u64) {
        let group = if ws_id_raw == u64::MAX {
            None
        } else {
            Some(ws_id_raw)
        };

        if let Some(ws_id) = group {
            if let Some((idx, viewport_id, ew_id)) = self
                .extra_windows
                .iter()
                .enumerate()
                .find(|(_, ew)| ew.workspace_id == ws_id)
                .map(|(idx, ew)| (idx, ew.viewport_id, ew.id.clone()))
            {
                if self.current_window_id.as_ref() != Some(&ew_id) {
                    let pane_id = self.extra_windows[idx].view.active_pane_id.or_else(|| {
                        self.pane_state
                            .panes
                            .iter()
                            .find(|p| {
                                Self::pane_group(
                                    &self.session_state.sessions,
                                    &self.workspace_store,
                                    p,
                                ) == group
                            })
                            .map(|p| p.id)
                    });
                    if let Some(pid) = pane_id {
                        self.pending_window_focus = Some(PendingWindowFocus {
                            target_viewport_id: viewport_id,
                            target_window_idx: Some(idx),
                            pane_id: pid,
                            group: Some(ws_id),
                        });
                    }
                    return;
                }
            } else if self.current_window_id.is_some() {
                if let Some(pane_id) = self
                    .pane_state
                    .panes
                    .iter()
                    .find(|p| {
                        Self::pane_group(&self.session_state.sessions, &self.workspace_store, p)
                            == group
                    })
                    .map(|p| p.id)
                {
                    self.pending_window_focus = Some(PendingWindowFocus {
                        target_viewport_id: egui::ViewportId::ROOT,
                        target_window_idx: None,
                        pane_id,
                        group: Some(ws_id),
                    });
                }
                return;
            }
        } else if self.current_window_id.is_some() {
            if let Some(pane_id) = self
                .pane_state
                .panes
                .iter()
                .find(|p| {
                    Self::pane_group(&self.session_state.sessions, &self.workspace_store, p)
                        .is_none()
                })
                .map(|p| p.id)
            {
                self.pending_window_focus = Some(PendingWindowFocus {
                    target_viewport_id: egui::ViewportId::ROOT,
                    target_window_idx: None,
                    pane_id,
                    group: None,
                });
            }
            return;
        }

        let (cols, rows) = self
            .pane_state
            .panes
            .first()
            .map(|p| p.last_size)
            .unwrap_or((80, 24));
        self.switch_group(group, cols, rows);
    }

    /// Navigate to a specific pane, respecting multi-window ownership.
    pub(super) fn navigate_to_pane(&mut self, pane_id: u32) {
        let group = self
            .pane_state
            .panes
            .iter()
            .find(|p| p.id == pane_id)
            .map(|p| Self::pane_group(&self.session_state.sessions, &self.workspace_store, p));
        let Some(group) = group else { return };

        if let Some(ws_id) = group {
            if let Some((idx, viewport_id, ew_id)) = self
                .extra_windows
                .iter()
                .enumerate()
                .find(|(_, ew)| ew.workspace_id == ws_id)
                .map(|(idx, ew)| (idx, ew.viewport_id, ew.id.clone()))
            {
                if self.current_window_id.as_ref() != Some(&ew_id) {
                    self.pending_window_focus = Some(PendingWindowFocus {
                        target_viewport_id: viewport_id,
                        target_window_idx: Some(idx),
                        pane_id,
                        group: Some(ws_id),
                    });
                    return;
                }
            } else if self.current_window_id.is_some() {
                self.pending_window_focus = Some(PendingWindowFocus {
                    target_viewport_id: egui::ViewportId::ROOT,
                    target_window_idx: None,
                    pane_id,
                    group: Some(ws_id),
                });
                return;
            }
        } else if self.current_window_id.is_some() {
            self.pending_window_focus = Some(PendingWindowFocus {
                target_viewport_id: egui::ViewportId::ROOT,
                target_window_idx: None,
                pane_id,
                group: None,
            });
            return;
        }

        if group != self.active_group {
            let (cols, rows) = self
                .pane_state
                .panes
                .first()
                .map(|p| p.last_size)
                .unwrap_or((80, 24));
            self.switch_group(group, cols, rows);
        }
        self.activate_pane(pane_id);
    }

    /// Close the extra window hosting a workspace and release ownership.
    pub(super) fn close_extra_window_for_workspace(&mut self, ws_id: u64) {
        if let Some(idx) = self
            .extra_windows
            .iter()
            .position(|ew| ew.workspace_id == ws_id)
        {
            self.extra_windows.remove(idx);
        }
        if let Some(ws) = self
            .workspace_store
            .workspaces
            .iter_mut()
            .find(|w| w.id == ws_id)
        {
            ws.host_window_id = None;
        }
        self.workspace_store.save();
        self.save_windows();
    }

    /// Check whether a pane is active in any window (main or extra).
    pub(super) fn is_pane_active_in_any_window(&self, pane_id: u32) -> bool {
        if self.pane_state.active_pane_id == Some(pane_id) {
            return true;
        }
        self.extra_windows
            .iter()
            .any(|ew| ew.view.active_pane_id == Some(pane_id))
    }

    pub(super) fn spawn_session_no_pane(
        &mut self,
        shell: &ShellKind,
        cols: u16,
        rows: u16,
        cwd: Option<PathBuf>,
    ) -> Option<u32> {
        self.spawn_session_inner(shell, cols, rows, cwd, None)
    }

    pub(super) fn restore_closed_session(&mut self, record_id: u64) {
        let manifest = super::closed_sessions::ClosedSessionManifest::load();
        let Some(record) = manifest.records.iter().find(|r| r.id == record_id) else {
            return;
        };

        let scrollback = record
            .scrollback_file
            .as_ref()
            .and_then(|f| super::closed_sessions::load_scrollback(f));

        let shell = crate::pty::ShellKind::from_name(&record.shell);
        let cwd = if record.cwd.as_os_str().is_empty() {
            None
        } else {
            Some(record.cwd.clone())
        };

        let cols = record.cols;
        let rows = record.rows;

        // How to bring back its Claude conversation, worked out first: the
        // terminal has to start in the folder that conversation began in.
        let claude_resume = record.claude_session_id.as_deref().and_then(|claude_id| {
            let cwd_key =
                super::claude_session::normalize_cwd_for_match(&record.cwd.to_string_lossy());
            let other_claude_sessions_here = self.session_state.sessions.iter().any(|e| {
                e.claude_session_id.is_some()
                    && super::claude_session::normalize_cwd_for_match(
                        &e.session.read().cwd.to_string_lossy(),
                    ) == cwd_key
            });
            super::claude_session::resume_plan(claude_id, &record.cwd, !other_claude_sessions_here)
        });
        let cwd = claude_resume.as_ref().and_then(|r| r.start_dir()).or(cwd);

        if let Some(sid) =
            self.spawn_session_with_scrollback(&shell, cols, rows, cwd, scrollback.as_deref())
        {
            if let Some(entry) = self.session_state.find_mut(sid) {
                if record.title_pinned {
                    entry.session.read().pin_title(Some(record.title.clone()));
                } else {
                    entry.restore_title = Some(record.title.clone());
                }
                if let Some(ref claude_id) = record.claude_session_id {
                    entry.pending_command = claude_resume.map(|r| r.command);
                    entry.claude_session_id = Some(claude_id.clone());
                }
            }
            self.session_state.active_id = Some(sid);

            if !self
                .pane_state
                .panes
                .iter()
                .any(|p| matches!(&p.content, PaneContent::Terminal(s) if *s == sid))
            {
                let pane_id = self.pane_state.next_pane_id;
                self.pane_state.next_pane_id += 1;
                self.pane_state.panes.push(PaneEntry {
                    id: pane_id,
                    content: PaneContent::Terminal(sid),
                    manual_width: None,
                    last_size: (cols, rows),
                    labels: vec![],
                    last_active_at: crate::util::now_millis(),
                    workspace_id: self.active_group,
                });
                self.pane_state.pane_trees.insert(
                    pane_id,
                    PaneNode::Leaf {
                        pane_id,
                        last_size: (cols, rows),
                    },
                );
                self.pane_state
                    .add_pane_to_group(self.pane_state.focused_group_id, pane_id, None);
                self.activate_pane(pane_id);
            }
            self.update_is_active_flags();
            self.save_session();
        }
    }

    pub(super) fn update_is_active_flags(&self) {
        let active = self.session_state.active_id;
        for entry in &self.session_state.sessions {
            entry
                .is_active
                .store(active == Some(entry.id), Ordering::Relaxed);
        }
    }

    pub(super) fn save_session(&self) {
        if !self
            .deferred_saves
            .may_save_now(self.current_window_id.is_some(), SaveKind::Session)
        {
            return;
        }
        let Some(path) = session_data_path() else {
            return;
        };

        // Each running session's newest capture by the scrollback saver;
        // nothing is captured here, on the UI thread.
        let scrollback_files: HashMap<u32, String> = if self.settings.save_scrollback_on_exit {
            self.workers.scrollback_saver.latest_files()
        } else {
            HashMap::new()
        };

        let session_id_to_index: HashMap<u32, usize> = self
            .session_state
            .sessions
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        let saved_pane_ids: Vec<u32> = self
            .pane_state
            .panes
            .iter()
            .filter(|p| !matches!(p.content, PaneContent::ConflictResolver(_)))
            .map(|p| p.id)
            .collect();
        let pane_id_to_index: HashMap<u32, usize> = saved_pane_ids
            .iter()
            .enumerate()
            .map(|(i, &id)| (id, i))
            .collect();

        // The shell every saved terminal is started in again.
        let restored_in = self.configured_shell();
        let sessions = self
            .session_state
            .sessions
            .iter()
            .map(|e| {
                let s = e.session.read();
                let cwd = s.cwd.clone();
                let title_pinned = s.is_title_pinned();
                drop(s);
                let command = self
                    .workers
                    .foreground_worker
                    .get(e.id)
                    .and_then(|program| command_to_run_again(&program, &restored_in));
                // Saved as the row shows it; a user-given name word for word.
                let title = Some(self.session_label(e));
                let scrollback_file = scrollback_files.get(&e.id).cloned();
                let claude_session_id = self
                    .workers
                    .foreground_worker
                    .get_claude_session_id(e.id)
                    .or_else(|| {
                        // Only fall back to the entry's cached value when the
                        // worker hasn't polled this session yet (just restored).
                        // Once the worker has polled, its data is authoritative.
                        if !self.workers.foreground_worker.has_polled(e.id) {
                            e.claude_session_id.clone()
                        } else {
                            None
                        }
                    });
                SavedSession {
                    cwd,
                    command,
                    title,
                    title_pinned,
                    scrollback_file,
                    claude_session_id,
                }
            })
            .collect();

        let panes = self
            .pane_state
            .panes
            .iter()
            .filter_map(|p| {
                let content = match &p.content {
                    PaneContent::Terminal(sid) => {
                        let &idx = session_id_to_index.get(sid)?;
                        SavedPaneContent::Terminal { session_index: idx }
                    }
                    PaneContent::DeferredTerminal {
                        cwd,
                        pending_command,
                        saved_title,
                        title_pinned,
                        scrollback_file,
                    } => SavedPaneContent::DeferredTerminal {
                        cwd: cwd.clone().unwrap_or_default(),
                        command: pending_command.clone(),
                        title: saved_title.clone(),
                        title_pinned: *title_pinned,
                        // Kept on disk while this names it; dropped (and
                        // pruned) with scrollback saving off.
                        scrollback_file: scrollback_file
                            .clone()
                            .filter(|_| self.settings.save_scrollback_on_exit),
                    },
                    // Untitled buffers are kept with their text, the same as an
                    // edited file, so quitting never throws away typing.
                    PaneContent::FileEditor(ed) => SavedPaneContent::FileEditor {
                        path: ed.path.clone(),
                        content: ed.content.clone(),
                        dirty: ed.dirty,
                        workspace_id: ed.workspace_id,
                        untitled: ed.untitled,
                    },
                    PaneContent::FileDiff(d) => SavedPaneContent::FileDiff {
                        path: d.path.clone(),
                    },
                    PaneContent::NoteEditor(ne) => SavedPaneContent::NoteEditor {
                        workspace_id: ne.workspace_id,
                        show_preview: ne.show_preview,
                    },
                    PaneContent::ConflictResolver(_) => return None,
                };
                Some(SavedPane {
                    content,
                    manual_width: p.manual_width,
                    labels: p.labels.clone(),
                    last_active_at: p.last_active_at,
                    workspace_id: p.workspace_id,
                    zoom: self.pane_state.zoom.saved(p.id),
                })
            })
            .collect();

        let active_pane_index = self
            .pane_state
            .active_pane_id
            .and_then(|pid| pane_id_to_index.get(&pid).copied());
        let active_session_index = self
            .session_state
            .active_id
            .and_then(|sid| session_id_to_index.get(&sid).copied());
        let last_pane_per_group = self
            .last_pane_per_group
            .iter()
            .filter_map(|(&g, &pid)| pane_id_to_index.get(&pid).map(|&i| (g, i)))
            .collect();

        let right_tab = match &self.right_tab {
            RightTab::Directory => SavedRightTab::Directory,
            RightTab::GitDiff => SavedRightTab::GitDiff,
            RightTab::Markdown(p) => SavedRightTab::Markdown(p.clone()),
        };

        // Build group layout for persistence
        let group_layout = if !self.pane_state.groups.is_empty() {
            let saved_groups: Vec<SavedEditorGroup> = self
                .pane_state
                .groups
                .values()
                .map(|g| SavedEditorGroup {
                    id: g.id,
                    pane_indices: g
                        .pane_ids
                        .iter()
                        .filter_map(|&pid| pane_id_to_index.get(&pid).copied())
                        .collect(),
                    active_pane_index: g
                        .active_pane_id
                        .and_then(|pid| pane_id_to_index.get(&pid).copied()),
                    info_bar: g.info_bar,
                })
                .collect();
            Some(SavedGroupLayout {
                groups: saved_groups,
                layout: self.pane_state.group_layout.clone(),
                focused_group_id: self.pane_state.focused_group_id,
                next_group_id: self.pane_state.next_group_id,
                next_split_id: self.pane_state.next_split_id,
            })
        } else {
            None
        };

        let state = AppSession {
            sessions,
            panes,
            active_pane_index,
            active_session_index,
            active_group: self.active_group,
            last_pane_per_group,
            workspace_panel_ratio: self.workspace_panel_ratio,
            workspace_panel_collapsed: self.workspace_panel_collapsed,
            notes_panel_ratio: self.notes_panel_ratio,
            notes_panel_collapsed: self.notes_panel_collapsed,
            notes_panel_preview: self.notes_panel_preview,
            left_panel_width: self.left_panel_width,
            right_panel_width: self.right_panel_width,
            right_tab,
            shown_md_tabs: self
                .shown_md_tabs
                .values()
                .flat_map(|s| s.iter())
                .cloned()
                .collect(),
            group_layout,
            nav_order: saved_nav_indices(self.nav_order.order(), &pane_id_to_index),
            workspace_order: self.workspace_order.order().to_vec(),
            session_sort: self.session_sort,
            workspace_sort: self.workspace_sort,
            window_nav_orders: self
                .extra_windows
                .iter()
                // Never inside a window's frame (`deferred_saves`), so every
                // window's own view is in place.
                .map(|w| SavedWindowNavOrder {
                    window: w.id.clone(),
                    order: saved_nav_indices(w.view.nav_order.order(), &pane_id_to_index),
                    workspace_order: w.view.workspace_order.order().to_vec(),
                    session_sort: w.view.session_sort,
                    workspace_sort: w.view.workspace_sort,
                })
                .collect(),
        };

        match serde_json::to_string_pretty(&state) {
            // Written (and the scrollback folder pruned) off the UI thread.
            Ok(text) => {
                self.workers
                    .scrollback_saver
                    .write_session(path, text, state.scrollback_files())
            }
            Err(e) => log::error!("failed to serialize session state: {e}"),
        }
    }

    /// The save for quitting and restarting: capture every session whose
    /// output changed since its last capture, write the session file, and
    /// wait for both (up to `FINAL_SAVE_TIMEOUT` each); then write notes
    /// edited in the last moment (up to `notes::FLUSH_TIMEOUT`).
    pub(super) fn save_session_final(&self) {
        use super::scrollback_saver::FINAL_SAVE_TIMEOUT;
        let saver = &self.workers.scrollback_saver;
        if self.settings.save_scrollback_on_exit {
            saver.capture_all_now(FINAL_SAVE_TIMEOUT);
        }
        self.save_session();
        saver.flush(FINAL_SAVE_TIMEOUT);
        self.note_store.flush(crate::notes::FLUSH_TIMEOUT);
    }

    /// The scrollback saver wrote a file the session file doesn't name yet.
    /// Main window frame only, where a save is never held back.
    pub(super) fn save_session_if_saver_asked(&self) {
        if self.workers.scrollback_saver.take_session_save_request() {
            self.save_session();
        }
    }

    pub(super) fn restore_session(&mut self) -> bool {
        let Some(path) = session_data_path() else {
            return false;
        };
        let Some(state) = crate::util::safe_json_load::<AppSession>(&path) else {
            return false;
        };
        if state.sessions.is_empty() && state.panes.is_empty() {
            return false;
        }

        let active_session_idx: Option<usize> = state
            .active_pane_index
            .and_then(|pi| state.panes.get(pi))
            .and_then(|p| {
                if let SavedPaneContent::Terminal { session_index } = &p.content {
                    Some(*session_index)
                } else {
                    None
                }
            });

        // Count Claude sessions per CWD to determine whether --continue
        // fallback is safe (only when a single Claude session exists per CWD).
        let claude_sessions_per_cwd: HashMap<String, usize> = {
            let mut counts: HashMap<String, usize> = HashMap::new();
            for s in &state.sessions {
                if s.claude_session_id.is_some() {
                    let key =
                        super::claude_session::normalize_cwd_for_match(&s.cwd.to_string_lossy());
                    *counts.entry(key).or_insert(0) += 1;
                }
            }
            counts
        };
        let is_single_claude_session = |cwd: &Path| -> bool {
            let key = super::claude_session::normalize_cwd_for_match(&cwd.to_string_lossy());
            claude_sessions_per_cwd.get(&key).copied().unwrap_or(0) <= 1
        };
        // How to bring back a saved session's Claude conversation, and the
        // folder it has to start in.
        let claude_resume_for = |claude_id: &str, cwd: &Path| {
            super::claude_session::resume_plan(claude_id, cwd, is_single_claude_session(cwd))
        };

        let mut eagerly_spawned: HashMap<usize, u32> = HashMap::new();
        if let Some(active_idx) = active_session_idx {
            if let Some(s) = state.sessions.get(active_idx) {
                let claude_resume = s
                    .claude_session_id
                    .as_deref()
                    .and_then(|claude_id| claude_resume_for(claude_id, &s.cwd));
                let cwd = claude_resume
                    .as_ref()
                    .and_then(|r| r.start_dir())
                    .or_else(|| (!s.cwd.as_os_str().is_empty()).then(|| s.cwd.clone()));
                let scrollback = s
                    .scrollback_file
                    .as_deref()
                    .and_then(read_active_scrollback);
                // Only replay the command if there's no scrollback to restore.
                // When scrollback exists, the user sees the old session output
                // above the new prompt — replaying the command would wipe it
                // (full-screen TUIs like `claude` clear the screen on start).
                let replay_command = scrollback.is_none() || s.scrollback_file.is_none();
                if let Some(sid) = self.spawn_session_with_scrollback(
                    &self.configured_shell(),
                    RESTORED_TERMINAL_SIZE.0,
                    RESTORED_TERMINAL_SIZE.1,
                    cwd,
                    scrollback.as_deref(),
                ) {
                    // Its file stays until the output is captured again, as
                    // for the ones started later.
                    if let (Some(file), Some(_)) = (&s.scrollback_file, &scrollback) {
                        self.workers.scrollback_saver.adopt(sid, file.clone());
                    }
                    if let Some(entry) = self.session_state.find_mut(sid) {
                        if replay_command {
                            if let Some(cmd) = s.command.clone() {
                                entry.pending_command = Some(cmd);
                            }
                        }
                        let title = s.title.as_ref().filter(|t| !t.is_empty()).cloned();
                        if s.title_pinned {
                            entry.session.read().pin_title(title);
                        } else {
                            entry.restore_title = title;
                        }
                        if let Some(ref claude_id) = s.claude_session_id {
                            entry.pending_command = claude_resume.map(|r| r.command);
                            entry.claude_session_id = Some(claude_id.clone());
                        }
                    }
                    eagerly_spawned.insert(active_idx, sid);
                }
            }
        }

        // Clear any auto-created panes from spawn_session_inner — the
        // pane list is rebuilt from the persisted state below.
        self.pane_state.panes.clear();
        self.pane_state.pane_trees.clear();
        self.pane_state.active_pane_id = None;
        self.pane_state.next_pane_id = 0;

        let mut pane_ids = RestoredPaneIds::default();
        for saved in &state.panes {
            let content = match &saved.content {
                SavedPaneContent::Terminal { session_index } => {
                    if let Some(&sid) = eagerly_spawned.get(session_index) {
                        PaneContent::Terminal(sid)
                    } else {
                        let saved = state.sessions.get(*session_index);
                        let cwd = saved.and_then(|s| {
                            if s.cwd.as_os_str().is_empty() {
                                None
                            } else {
                                Some(s.cwd.clone())
                            }
                        });
                        let saved_title = saved.and_then(|s| s.title.clone());
                        let title_pinned = saved.is_some_and(|s| s.title_pinned);
                        let scrollback_file = saved.and_then(|s| s.scrollback_file.clone());
                        let claude_session_id = saved.and_then(|s| s.claude_session_id.clone());
                        let claude_resume = claude_session_id.as_deref().and_then(|cid| {
                            claude_resume_for(cid, cwd.as_deref().unwrap_or(Path::new("")))
                        });
                        let cwd = claude_resume.as_ref().and_then(|r| r.start_dir()).or(cwd);
                        let pending_command = if claude_session_id.is_some() {
                            claude_resume.map(|r| r.command)
                        } else if scrollback_file.is_some() {
                            None
                        } else {
                            saved.and_then(|s| s.command.clone())
                        };
                        PaneContent::DeferredTerminal {
                            cwd,
                            pending_command,
                            saved_title,
                            title_pinned,
                            scrollback_file,
                        }
                    }
                }
                SavedPaneContent::DeferredTerminal {
                    cwd,
                    command,
                    title,
                    title_pinned,
                    scrollback_file,
                } => PaneContent::DeferredTerminal {
                    cwd: if cwd.as_os_str().is_empty() {
                        None
                    } else {
                        Some(cwd.clone())
                    },
                    pending_command: command.clone(),
                    saved_title: title.clone(),
                    title_pinned: *title_pinned,
                    scrollback_file: scrollback_file.clone(),
                },
                SavedPaneContent::FileEditor {
                    path,
                    content,
                    dirty,
                    workspace_id,
                    untitled,
                } => {
                    let is_md = crate::util::is_markdown_path(path);
                    PaneContent::FileEditor(FileEditorState {
                        path: path.clone(),
                        content: content.clone(),
                        dirty: *dirty,
                        save_error: false,
                        workspace_id: *workspace_id,
                        show_preview: is_md,
                        // Read the file again in the background: it may have
                        // changed since the last run, and its text is what
                        // tells an edit apart from the saved version. Unsaved
                        // edits in the buffer are kept.
                        stale: !*untitled,
                        loading: false,
                        untitled: *untitled,
                        // A new buffer's "file" is empty.
                        saved_text_hash: untitled.then(|| super::pane::text_hash("")),
                    })
                }
                SavedPaneContent::FileDiff { path } => {
                    if !path.exists() {
                        pane_ids.skip();
                        continue;
                    }
                    PaneContent::FileDiff(FileDiffState {
                        path: path.clone(),
                        old_content: String::new(),
                        new_content: String::new(),
                        hunks: Vec::new(),
                        diff_mode: self.settings.diff_view_mode,
                        current_hunk: 0,
                        old_highlights: None,
                        new_highlights: None,
                        highlight_theme: crate::theme::active().id,
                        loading: true,
                        workspace_id: None,
                        scroll_to_first_hunk: false,
                    })
                }
                SavedPaneContent::NoteEditor {
                    workspace_id,
                    show_preview,
                } => PaneContent::NoteEditor(NoteEditorState {
                    workspace_id: *workspace_id,
                    show_preview: *show_preview,
                }),
            };
            let pane_id = self.pane_state.next_pane_id;
            self.pane_state.next_pane_id += 1;
            pane_ids.push(pane_id);
            if let Some(zoom) = saved.zoom {
                self.pane_state.zoom.restore(pane_id, zoom);
            }
            self.pane_state.panes.push(PaneEntry {
                id: pane_id,
                content,
                manual_width: saved.manual_width,
                last_size: (0, 0),
                labels: saved.labels.clone(),
                last_active_at: saved.last_active_at,
                workspace_id: saved.workspace_id,
            });
            self.pane_state.pane_trees.insert(
                pane_id,
                PaneNode::Leaf {
                    pane_id,
                    last_size: (0, 0),
                },
            );
        }

        for pane in &mut self.pane_state.panes {
            self.label_registry.strip_orphans(&mut pane.labels);
        }

        for pane in &self.pane_state.panes {
            if let PaneContent::FileDiff(d) = &pane.content {
                self.pending_diff_panes.insert(d.path.clone(), pane.id);
                self.workers.git_worker.enqueue_diff(d.path.clone());
            }
        }

        if let Some(idx) = state.active_pane_index {
            if let Some(pid) = pane_ids.get(idx) {
                self.activate_pane(pid);
            }
        }
        if self.pane_state.active_pane_id.is_none() {
            if let Some(pid) = pane_ids.first() {
                self.activate_pane(pid);
            }
        }
        if self.session_state.active_id.is_none() {
            if let Some(&sid) = eagerly_spawned.values().next() {
                self.session_state.active_id = Some(sid);
                self.update_is_active_flags();
            }
        }

        // Restore group layout
        if let Some(saved_gl) = &state.group_layout {
            // Clear any auto-created groups from the sync mechanism
            self.pane_state.groups.clear();

            for sg in &saved_gl.groups {
                let restored_pane_ids: Vec<u32> = sg
                    .pane_indices
                    .iter()
                    .filter_map(|&idx| pane_ids.get(idx))
                    .collect();
                if restored_pane_ids.is_empty() {
                    continue;
                }
                let active_pid = sg
                    .active_pane_index
                    .and_then(|idx| pane_ids.get(idx))
                    .or_else(|| restored_pane_ids.first().copied());

                let mut group = EditorGroup::new(sg.id, restored_pane_ids[0]);
                for &pid in &restored_pane_ids[1..] {
                    group.insert_pane(pid, None);
                }
                if let Some(apid) = active_pid {
                    group.activate(apid);
                }
                group.info_bar = sg.info_bar;
                self.pane_state.groups.insert(sg.id, group);
            }

            // The layout references group IDs directly, and we preserved them
            self.pane_state.group_layout = saved_gl.layout.clone();
            self.pane_state.focused_group_id = saved_gl.focused_group_id;
            self.pane_state.next_group_id = saved_gl.next_group_id;
            self.pane_state.next_split_id = saved_gl.next_split_id;

            // Fix corrupted data: deduplicate split_ids in the layout tree
            self.pane_state.dedup_split_ids();

            // Validate: prune layout nodes whose group IDs weren't restored,
            // and ensure focused_group_id exists.
            self.pane_state.sync_groups_with_panes();
        }

        // After the group layout: a pane's section is its group.
        let mut nav_panes = Vec::with_capacity(self.pane_state.panes.len());
        self.nav_panes_into(&mut nav_panes);
        self.nav_order = NavOrder::restore(&pane_ids.ids_at(&state.nav_order), &nav_panes);
        let mut workspace_items = Vec::with_capacity(self.workspace_store.workspaces.len());
        self.workspace_items_into(&mut workspace_items);
        self.workspace_order = restored_workspace_order(&state.workspace_order, &workspace_items);
        (self.session_sort, self.workspace_sort) = (state.session_sort, state.workspace_sort);
        // Extra windows are loaded (`load_windows`) before the session.
        for saved in &state.window_nav_orders {
            if let Some(w) = self.extra_windows.iter_mut().find(|w| w.id == saved.window) {
                w.view.nav_order = NavOrder::restore(&pane_ids.ids_at(&saved.order), &nav_panes);
                w.view.workspace_order =
                    restored_workspace_order(&saved.workspace_order, &workspace_items);
                (w.view.session_sort, w.view.workspace_sort) =
                    (saved.session_sort, saved.workspace_sort);
            }
        }

        self.active_group = state.active_group;
        for (group, pane_index) in &state.last_pane_per_group {
            if let Some(pid) = pane_ids.get(*pane_index) {
                self.last_pane_per_group.insert(*group, pid);
            }
        }

        self.workspace_panel_ratio = safe_ratio(state.workspace_panel_ratio, 0.35);
        self.workspace_panel_collapsed = state.workspace_panel_collapsed;
        self.notes_panel_ratio = safe_ratio(state.notes_panel_ratio, 0.35);
        self.notes_panel_collapsed = state.notes_panel_collapsed;
        self.notes_panel_preview = state.notes_panel_preview;
        self.left_panel_width = if state.left_panel_width.is_finite() {
            state.left_panel_width.clamp(
                *LEFT_PANEL_WIDTH_RANGE.start(),
                *LEFT_PANEL_WIDTH_RANGE.end(),
            )
        } else {
            theme::LEFT_SIDEBAR_W
        };
        self.right_panel_width = restored_right_panel_width(state.right_panel_width);

        self.right_tab = match &state.right_tab {
            SavedRightTab::Directory => RightTab::Directory,
            SavedRightTab::GitDiff => RightTab::GitDiff,
            SavedRightTab::Markdown(p) => RightTab::Markdown(p.clone()),
        };
        {
            let tabs: HashSet<PathBuf> = state.shown_md_tabs.into_iter().collect();
            if !tabs.is_empty() {
                self.shown_md_tabs.insert(self.active_group, tabs);
            }
        }

        true
    }

    pub(super) fn track_active_pane_group(&mut self) {
        if let Some(pid) = self.pane_state.active_pane_id {
            if let Some(pane) = self.pane_state.panes.iter().find(|p| p.id == pid) {
                let group =
                    Self::pane_group(&self.session_state.sessions, &self.workspace_store, pane);
                if group == self.active_group {
                    self.last_pane_per_group.insert(self.active_group, pid);
                }
            }
        }
    }

    /// Update `active_group` to match the workspace of the given pane.
    /// Records the pane as MRU for that workspace group.
    pub(super) fn sync_active_group_from_pane(&mut self, pane_id: u32) {
        if let Some(pane) = self.pane_state.panes.iter().find(|p| p.id == pane_id) {
            let group = Self::pane_group(&self.session_state.sessions, &self.workspace_store, pane);
            self.active_group = group;
            self.last_pane_per_group.insert(group, pane_id);
        }
    }

    pub(super) fn extract_selected_text(&self, session_idx: usize) -> String {
        match (
            &self.term_selection,
            self.session_state.sessions.get(session_idx),
        ) {
            (Some(sel), Some(entry)) => {
                crate::terminal::selection::selected_text(&entry.session.read().term, sel)
            }
            _ => String::new(),
        }
    }

    /// The title bar's system monitor: CPU and RAM, one 11 px row each
    /// (the bar is 28 px tall), with the network rate in its hover text.
    pub(super) fn paint_sys_monitor(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        rect: egui::Rect,
        fg: egui::Color32,
    ) {
        /// Space between the monitor's edge and its text and bars.
        const INSET: f32 = theme::SP_1;
        /// Room for a row's label ("C 100%") before its bar.
        const LABEL_W: f32 = 44.0;
        const BAR_H: f32 = 5.0;
        let stats = self
            .workers
            .sys_monitor
            .as_ref()
            .map(|m| m.stats())
            .unwrap_or_default();
        let font = egui::FontId::monospace(theme::FONT_UI_SM);
        let t = theme::active();
        let rows = [
            ("C", stats.cpu_percent, t.blue),
            ("M", stats.ram_percent, t.green),
        ];
        let row_h = theme::FONT_UI_SM;
        let x0 = rect.min.x + INSET;
        let y_start = rect.center().y - row_h * rows.len() as f32 / 2.0;
        for (i, (label, pct, color)) in rows.into_iter().enumerate() {
            let y = y_start + i as f32 * row_h;
            painter.text(
                egui::pos2(x0, y + row_h * 0.5),
                egui::Align2::LEFT_CENTER,
                format!("{label} {pct:2.0}%"),
                font.clone(),
                fg,
            );
            let track = egui::Rect::from_min_max(
                egui::pos2(x0 + LABEL_W, y + (row_h - BAR_H) / 2.0),
                egui::pos2(
                    (rect.max.x - INSET).max(x0 + LABEL_W),
                    y + (row_h + BAR_H) / 2.0,
                ),
            );
            painter.rect_filled(track, theme::R_SM, t.surface2);
            let fill_w = track.width() * (pct / 100.0).clamp(0.0, 1.0);
            if fill_w > 0.5 {
                let fill = egui::Rect::from_min_size(track.min, egui::vec2(fill_w, BAR_H));
                painter.rect_filled(fill, theme::R_SM, color);
            }
        }
        // Hover only: the title bar's drag area under it still drags.
        ui.interact(rect, self.vp_id("tb_sys_monitor"), egui::Sense::hover())
            .on_hover_text(format!(
                "CPU {:.0}%  ·  Memory {:.0}%\nNetwork ↓{} ↑{}",
                stats.cpu_percent,
                stats.ram_percent,
                crate::sys_monitor::format_bytes_rate(stats.net_rx_per_sec),
                crate::sys_monitor::format_bytes_rate(stats.net_tx_per_sec),
            ));
    }

    // ── Drag-and-drop action execution ──────────────────────────────────

    /// Collect one window's drag hit-test and input after its body rendered.
    /// `window_idx` is `None` for the main window, `Some(i)` for
    /// `extra_windows[i]`.
    pub(super) fn harvest_drag_input(&mut self, window_idx: Option<usize>, ctx: &egui::Context) {
        if self.drag_state.payload.is_none() {
            return;
        }
        let (pos, released, cancelled) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.any_released(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // `hover_pos` is per-viewport, and a button press captures the pointer
        // to the window it happened in, so every move during a drag started in
        // an extra window is delivered to *that* window. Sampling only the main
        // window's pointer therefore never advanced the 5px threshold for such
        // a drag: it stayed inactive, drew no drop targets, and its release
        // cancelled instead of dropping.
        if let Some(pos) = pos {
            self.drag_state.update_threshold(pos);
        }
        self.drag_state.harvest(window_idx, released, cancelled);
    }

    /// Resolve the frame's pending drop with `window_idx`'s view swapped in, so
    /// the drop lands in the window the pointer was actually over. `None` means
    /// the main window, whose view is already current.
    pub(super) fn resolve_drag_in_window(
        &mut self,
        window_idx: Option<usize>,
        ctx: &egui::Context,
    ) {
        let Some(idx) = window_idx else {
            let action =
                drag::resolve_drag(&mut self.drag_state, &self.pane_state, self.active_group);
            self.execute_drag_action(action, ctx);
            return;
        };
        // Unreachable today — harvest and resolve happen in the same frame and
        // windows only close afterwards — but a stale index must never index
        // out of bounds, so drop the drag instead.
        if idx >= self.extra_windows.len() {
            self.drag_state.clear();
            return;
        }

        self.with_window_view(idx, |app| {
            let action = drag::resolve_drag(&mut app.drag_state, &app.pane_state, app.active_group);
            app.execute_drag_action(action, ctx);
        });
    }

    /// Run `f` with extra window `idx`'s view swapped into `App`'s
    /// per-window fields (and `current_window_id` naming it), then swap it
    /// back and run the saves asked for meanwhile (`deferred_saves`).
    pub(super) fn with_window_view<R>(&mut self, idx: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        // The placeholder is dropped once the real view is back.
        let mut view = std::mem::replace(
            &mut self.extra_windows[idx].view,
            WindowView::new_for_workspace(0),
        );
        self.swap_view(&mut view);
        let prev_window = self
            .current_window_id
            .replace(self.extra_windows[idx].id.clone());

        let out = f(self);
        self.note_split_change();

        self.current_window_id = prev_window;
        self.swap_view(&mut view);
        self.extra_windows[idx].view = view;
        self.run_deferred_saves();
        out
    }

    /// The saves an extra window's frame asked for, now that its view is
    /// swapped back.
    fn run_deferred_saves(&self) {
        let pending = self.deferred_saves.take();
        if pending.session {
            self.save_session();
        }
        if pending.windows {
            self.save_windows();
        }
    }

    pub(super) fn execute_drag_action(&mut self, action: drag::DragAction, ctx: &egui::Context) {
        use drag::DragAction;
        match action {
            DragAction::Noop => {}
            DragAction::PlaceNavRow {
                pane_id,
                anchor,
                after,
            } => {
                self.nav_order.place(pane_id, anchor, after);
            }
            DragAction::ReorderTab {
                from_pane_id,
                to_index,
            } => {
                if let Some(from) = self
                    .pane_state
                    .panes
                    .iter()
                    .position(|p| p.id == from_pane_id)
                {
                    let pane = self.pane_state.panes.remove(from);
                    let insert_at = if to_index > from {
                        to_index - 1
                    } else {
                        to_index
                    };
                    let insert_at = insert_at.min(self.pane_state.panes.len());
                    self.pane_state.panes.insert(insert_at, pane);
                }
            }
            DragAction::ExtractFromSplitAndInsert { pane_id, to_index } => {
                if let Some(root) = self.pane_state.root_of(pane_id) {
                    if let Some(tree) = self.pane_state.pane_trees.get_mut(&root) {
                        let result = tree.remove_pane(pane_id);
                        if let RemoveResult::CollapseToSibling(replacement) = result {
                            *tree = replacement;
                            let new_root = tree.first_leaf_id();
                            if new_root != root {
                                if let Some(old_tree) = self.pane_state.pane_trees.remove(&root) {
                                    self.pane_state.pane_trees.insert(new_root, old_tree);
                                }
                            }
                        }
                    }
                }
                if let Some(from) = self.pane_state.panes.iter().position(|p| p.id == pane_id) {
                    let pane = self.pane_state.panes.remove(from);
                    let insert_at = to_index.min(self.pane_state.panes.len());
                    self.pane_state.panes.insert(insert_at, pane);
                }
                self.pane_state.pane_trees.insert(
                    pane_id,
                    PaneNode::Leaf {
                        pane_id,
                        last_size: (0, 0),
                    },
                );
                self.activate_pane(pane_id);
            }
            DragAction::InsertTerminalPane {
                session_id,
                at_index,
            } => {
                let pane_id = self.pane_state.next_pane_id;
                self.pane_state.next_pane_id += 1;
                let entry = PaneEntry {
                    id: pane_id,
                    content: PaneContent::Terminal(session_id),
                    manual_width: None,
                    last_size: (0, 0),
                    labels: vec![],
                    last_active_at: crate::util::now_millis(),
                    workspace_id: self.active_group,
                };
                self.insert_pane_entry(entry, at_index);
                self.pane_state
                    .add_pane_to_group(self.pane_state.focused_group_id, pane_id, None);
                self.activate_pane(pane_id);
            }
            DragAction::InsertFileEditorPane { path, at_index } => {
                let pane_id = self.pane_state.next_pane_id;
                self.pane_state.next_pane_id += 1;
                let is_md = crate::util::is_markdown_path(&path);
                let entry = PaneEntry {
                    id: pane_id,
                    content: PaneContent::FileEditor(FileEditorState {
                        path: path.clone(),
                        content: String::new(),
                        dirty: false,
                        save_error: false,
                        workspace_id: self.active_group,
                        show_preview: is_md && self.md_prefer_preview,
                        stale: false,
                        loading: true,
                        untitled: false,
                        saved_text_hash: None,
                    }),
                    manual_width: None,
                    last_size: (0, 0),
                    labels: vec![],
                    last_active_at: crate::util::now_millis(),
                    workspace_id: self.active_group,
                };
                self.insert_pane_entry(entry, at_index);
                self.pane_state
                    .add_pane_to_group(self.pane_state.focused_group_id, pane_id, None);
                self.activate_pane(pane_id);
                let results = std::sync::Arc::clone(&self.file_load_results);
                let ctx_clone = ctx.clone();
                crate::util::spawn_tracked(move || {
                    let content = std::fs::read_to_string(&path).unwrap_or_default();
                    results.lock().push((pane_id, content));
                    ctx_clone.request_repaint();
                });
            }
            DragAction::InsertDiffPane { rel_path, at_index } => {
                if let Some(base) = self.active_git_base() {
                    let full_path = base.join(&rel_path);
                    let pane_id = self.pane_state.next_pane_id;
                    self.pane_state.next_pane_id += 1;
                    let entry = PaneEntry {
                        id: pane_id,
                        content: PaneContent::FileDiff(FileDiffState {
                            path: full_path.clone(),
                            old_content: String::new(),
                            new_content: String::new(),
                            hunks: Vec::new(),
                            diff_mode: self.settings.diff_view_mode,
                            current_hunk: 0,
                            old_highlights: None,
                            new_highlights: None,
                            highlight_theme: crate::theme::active().id,
                            loading: true,
                            workspace_id: self.active_group,
                            scroll_to_first_hunk: false,
                        }),
                        manual_width: None,
                        last_size: (0, 0),
                        labels: vec![],
                        last_active_at: crate::util::now_millis(),
                        workspace_id: self.active_group,
                    };
                    self.insert_pane_entry(entry, at_index);
                    self.pane_state.add_pane_to_group(
                        self.pane_state.focused_group_id,
                        pane_id,
                        None,
                    );
                    self.pending_diff_panes.insert(full_path.clone(), pane_id);
                    self.workers.git_worker.enqueue_diff(full_path);
                    self.activate_pane(pane_id);
                }
            }
            DragAction::InsertNotePane {
                workspace_id,
                at_index,
            } => {
                let ws_id = if workspace_id == 0 {
                    None
                } else {
                    Some(workspace_id)
                };
                let existing = self
                    .pane_state
                    .panes
                    .iter()
                    .find(|p| {
                        matches!(&p.content, PaneContent::NoteEditor(ne) if ne.workspace_id == ws_id)
                    })
                    .map(|p| p.id);
                if let Some(pid) = existing {
                    self.activate_pane(pid);
                } else {
                    let pane_id = self.pane_state.next_pane_id;
                    self.pane_state.next_pane_id += 1;
                    let entry = PaneEntry {
                        id: pane_id,
                        content: PaneContent::NoteEditor(NoteEditorState {
                            workspace_id: ws_id,
                            show_preview: self.notes_panel_preview,
                        }),
                        manual_width: None,
                        last_size: (0, 0),
                        labels: vec![],
                        last_active_at: crate::util::now_millis(),
                        workspace_id: self.active_group,
                    };
                    self.insert_pane_entry(entry, at_index);
                    self.pane_state.add_pane_to_group(
                        self.pane_state.focused_group_id,
                        pane_id,
                        None,
                    );
                    self.activate_pane(pane_id);
                }
            }
            DragAction::FocusExistingTab { pane_id } => {
                self.activate_pane(pane_id);
            }
            DragAction::OpenWorkspaceWindow { workspace_id } => {
                if let Some(ew) = self
                    .extra_windows
                    .iter()
                    .find(|w| w.workspace_id == workspace_id)
                {
                    ctx.send_viewport_cmd_to(ew.viewport_id, egui::ViewportCommand::Focus);
                } else {
                    self.open_workspace_in_new_window(ctx, workspace_id);
                }
            }

            // Group-aware variants — will be wired in a follow-up task
            DragAction::ReorderTabInGroup {
                pane_id,
                group_id,
                to_index,
            } => {
                if let Some(group) = self.pane_state.groups.get_mut(&group_id) {
                    group.reorder(pane_id, to_index);
                }
                self.pane_state.focused_group_id = group_id;
                self.activate_pane(pane_id);
            }
            DragAction::MoveTabToGroup {
                pane_id,
                target_group_id,
                at_index,
            } => {
                self.pane_state
                    .move_pane_to_group(pane_id, target_group_id, at_index);
                self.pane_state.focused_group_id = target_group_id;
                self.activate_pane(pane_id);
            }
            DragAction::InsertTerminalInGroup {
                session_id,
                target_group_id,
                at_index,
            } => {
                if let Some(pane_id) = self.create_terminal_pane_for_session(session_id, 80, 24) {
                    self.pane_state
                        .add_pane_to_group(target_group_id, pane_id, at_index);
                    self.pane_state.focused_group_id = target_group_id;
                    self.activate_pane(pane_id);
                }
            }
            DragAction::InsertFileEditorInGroup {
                path,
                target_group_id,
                at_index,
            } => {
                if let Some(pane_id) = self.create_file_editor_pane(path, ctx) {
                    self.pane_state
                        .add_pane_to_group(target_group_id, pane_id, at_index);
                    self.pane_state.focused_group_id = target_group_id;
                    self.activate_pane(pane_id);
                }
            }
            DragAction::InsertDiffInGroup {
                rel_path,
                target_group_id,
                at_index,
            } => {
                if let Some(pane_id) = self.create_diff_pane(rel_path) {
                    self.pane_state
                        .add_pane_to_group(target_group_id, pane_id, at_index);
                    self.pane_state.focused_group_id = target_group_id;
                    self.activate_pane(pane_id);
                }
            }
            DragAction::InsertNoteInGroup {
                workspace_id,
                target_group_id,
                at_index,
            } => {
                if let Some(pane_id) = self.create_note_pane(workspace_id) {
                    self.pane_state
                        .add_pane_to_group(target_group_id, pane_id, at_index);
                    self.pane_state.focused_group_id = target_group_id;
                    self.activate_pane(pane_id);
                }
            }
            DragAction::SplitWithPayload {
                payload,
                group_id,
                dir,
                before,
            } => {
                let (cols, rows) = self
                    .pane_state
                    .groups
                    .get(&group_id)
                    .and_then(|g| g.active_pane_id)
                    .and_then(|pid| self.pane_state.panes.iter().find(|p| p.id == pid))
                    .map(|p| p.last_size)
                    .unwrap_or((80, 24));

                if let Some(new_pane_id) = self.create_pane_for_payload(payload, cols, rows, ctx) {
                    // Focus the target group so split_focused_group acts on it.
                    // Only after the pane exists: on the failure paths (stale
                    // tab id, diff with no cwd) moving focus here would leave
                    // focused_group_id pointing at a group that active_pane_id
                    // is not in, so the focus ring and the keyboard would
                    // disagree about which split is live.
                    self.pane_state.focused_group_id = group_id;
                    self.pane_state
                        .split_focused_group(new_pane_id, dir, before);
                    self.activate_pane(new_pane_id);
                }
            }
        }
        self.save_session();
    }

    fn insert_pane_entry(&mut self, entry: PaneEntry, at_index: Option<usize>) {
        let pane_id = entry.id;
        match at_index {
            Some(idx) => {
                let idx = idx.min(self.pane_state.panes.len());
                self.pane_state.panes.insert(idx, entry);
            }
            None => self.pane_state.panes.push(entry),
        }
        self.pane_state.pane_trees.insert(
            pane_id,
            PaneNode::Leaf {
                pane_id,
                last_size: (0, 0),
            },
        );
    }

    // ── Pane creation for drag payloads ─────────────────────────────────
    //
    // Each helper appends a `PaneEntry` to `pane_state.panes` and returns its
    // id. Placement (which group the pane lands in) is the caller's job.

    fn create_terminal_pane_for_session(
        &mut self,
        session_id: u32,
        cols: u16,
        rows: u16,
    ) -> Option<u32> {
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::Terminal(session_id),
            manual_width: None,
            last_size: (cols, rows),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        });
        Some(pane_id)
    }

    /// Create a file-editor pane and kick off the background file read.
    fn create_file_editor_pane(
        &mut self,
        path: std::path::PathBuf,
        ctx: &egui::Context,
    ) -> Option<u32> {
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        let is_md = crate::util::is_markdown_path(&path);
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::FileEditor(FileEditorState {
                path: path.clone(),
                content: String::new(),
                dirty: false,
                save_error: false,
                workspace_id: self.active_group,
                show_preview: is_md && self.md_prefer_preview,
                stale: false,
                loading: true,
                untitled: false,
                saved_text_hash: None,
            }),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        });
        let results = std::sync::Arc::clone(&self.file_load_results);
        let ctx_clone = ctx.clone();
        crate::util::spawn_tracked(move || {
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            results.lock().push((pane_id, content));
            ctx_clone.request_repaint();
        });
        Some(pane_id)
    }

    /// Create a diff pane for `rel_path` (a status path, from the active
    /// pane's repository root) and queue the diff job. Returns `None` when
    /// there is no active folder to resolve `rel_path` against.
    fn create_diff_pane(&mut self, rel_path: String) -> Option<u32> {
        let full_path = self.active_git_base()?.join(&rel_path);
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::FileDiff(FileDiffState {
                path: full_path.clone(),
                old_content: String::new(),
                new_content: String::new(),
                hunks: Vec::new(),
                diff_mode: self.settings.diff_view_mode,
                current_hunk: 0,
                old_highlights: None,
                new_highlights: None,
                highlight_theme: crate::theme::active().id,
                loading: true,
                workspace_id: self.active_group,
                scroll_to_first_hunk: false,
            }),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        });
        self.pending_diff_panes.insert(full_path.clone(), pane_id);
        self.workers.git_worker.enqueue_diff(full_path);
        Some(pane_id)
    }

    /// Create a note pane for `workspace_id` (0 meaning "no workspace"). Notes
    /// are unique per workspace: if one is already open it is activated in
    /// place and `None` is returned so the caller does not move it.
    fn create_note_pane(&mut self, workspace_id: u64) -> Option<u32> {
        let ws_id = if workspace_id == 0 {
            None
        } else {
            Some(workspace_id)
        };
        let existing = self
            .pane_state
            .panes
            .iter()
            .find(|p| matches!(&p.content, PaneContent::NoteEditor(ne) if ne.workspace_id == ws_id))
            .map(|p| p.id);
        if let Some(pid) = existing {
            self.activate_pane(pid);
            return None;
        }
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::NoteEditor(NoteEditorState {
                workspace_id: ws_id,
                show_preview: self.notes_panel_preview,
            }),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        });
        Some(pane_id)
    }

    /// Create a pane for a dragged payload without placing it in any group.
    ///
    /// Returns the new pane id, or `None` if the payload cannot become a pane
    /// (a `Workspace` drag), the underlying resource could not be opened, or
    /// the payload resolved to an already-open pane that was activated in
    /// place (a `Note`). For `Tab`, the pane already exists and is only
    /// detached from its old group here; the caller's `split_focused_group`
    /// re-homes it.
    fn create_pane_for_payload(
        &mut self,
        payload: super::drag::DragPayload,
        cols: u16,
        rows: u16,
        ctx: &egui::Context,
    ) -> Option<u32> {
        use super::drag::DragPayload;
        match payload {
            DragPayload::Tab(pane_id) => {
                // A stale id must not become a group naming a phantom pane.
                self.pane_state.find(pane_id)?;
                self.pane_state.detach_pane_from_group(pane_id);
                Some(pane_id)
            }
            DragPayload::Session(session_id) => {
                self.create_terminal_pane_for_session(session_id, cols, rows)
            }
            DragPayload::File(path) => self.create_file_editor_pane(path, ctx),
            DragPayload::Diff(rel_path) => self.create_diff_pane(rel_path),
            DragPayload::Note(workspace_id) => self.create_note_pane(workspace_id),
            DragPayload::Workspace(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pane::{PaneContent, PaneEntry, SessionEntry};
    use super::App;

    /// A widget asking egui to discard the pass (as a `Grid` does when first
    /// shown) still gets its frame's UI run once, so nothing it does — a key
    /// press written to a terminal — happens twice.
    #[test]
    fn a_discard_request_does_not_run_the_ui_twice() {
        let ctx = egui::Context::default();
        super::limit_ui_passes(&ctx);
        let mut passes = 0;
        let _ = crate::egui_test_frames::run_ui(&ctx, egui::RawInput::default(), |ui| {
            passes += 1;
            ui.ctx().request_discard("test");
        });
        assert_eq!(passes, 1);
    }

    /// Without the limit egui would run it again: the test above guards it.
    #[test]
    fn egui_reruns_a_discarded_pass_by_default() {
        let ctx = egui::Context::default();
        let mut passes = 0;
        let _ = crate::egui_test_frames::run_ui(&ctx, egui::RawInput::default(), |ui| {
            passes += 1;
            ui.ctx().request_discard("test");
        });
        assert!(passes > 1, "egui ran {passes} pass(es)");
    }

    /// The OS theme can't change egui's styling: egui's style choice is
    /// pinned to the app theme's (dark or light) and carries its visuals.
    #[test]
    fn egui_style_follows_the_app_theme_not_the_os() {
        let ctx = egui::Context::default();
        super::apply_theme_visuals(&ctx);
        let expected = if crate::theme::active().is_light {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        };
        assert_eq!(
            ctx.options(|o| o.theme_preference),
            egui::ThemePreference::from(expected)
        );
        assert_eq!(
            ctx.global_style().visuals.panel_fill,
            crate::theme::active().bg_panel_fill
        );
    }

    #[test]
    fn egui_style_keeps_the_app_widget_metrics() {
        use crate::theme;
        let ctx = egui::Context::default();
        super::apply_theme_visuals(&ctx);
        let style = ctx.global_style();
        assert_eq!(style.spacing.button_padding, theme::BUTTON_PAD);
        assert_eq!(style.spacing.interact_size, theme::WIDGET_MIN_SIZE);
        assert_eq!(
            egui::TextStyle::Button.resolve(&style).size,
            theme::FONT_EGUI_BODY
        );
        assert_eq!(
            egui::TextStyle::Monospace.resolve(&style).size,
            theme::FONT_EGUI_MONO
        );
        assert_eq!(style.override_text_valign, None);
        assert_eq!(style.visuals.weak_text_color(), theme::active().text);
        assert_eq!(style.animation_time, theme::EGUI_ANIMATION_S);
        assert_eq!(
            style.interaction.resize_grab_radius_side,
            theme::PANEL_RESIZE_GRAB
        );
        assert_eq!(
            style.spacing.scroll.bar_width,
            theme::scroll_style().bar_width
        );
    }
    use crate::workspace::{Workspace, WorkspaceStore};

    const STALE_WS: u64 = 1;
    const CWD_WS: u64 = 2;

    fn workspace(id: u64, path: &str) -> Workspace {
        Workspace {
            id,
            name: format!("ws-{id}"),
            path: std::path::PathBuf::from(path),
            color: [id as u8, 0, 0],
            host_window_id: None,
            last_activated: 0,
        }
    }

    fn two_workspaces() -> WorkspaceStore {
        WorkspaceStore {
            workspaces: vec![
                workspace(STALE_WS, "/projects/alpha"),
                workspace(CWD_WS, "/projects/beta"),
            ],
        }
    }

    /// A terminal pane opened while `STALE_WS` was active, now in `cwd`.
    fn pane_in(cwd: Option<&str>) -> PaneEntry {
        let mut pane = make_pane(1, Some(STALE_WS), vec![]);
        pane.content = PaneContent::DeferredTerminal {
            cwd: cwd.map(std::path::PathBuf::from),
            pending_command: None,
            saved_title: None,
            title_pinned: false,
            scrollback_file: None,
        };
        pane
    }

    #[test]
    fn pane_workspace_follows_the_folder_not_the_workspace_it_was_opened_in() {
        let store = two_workspaces();
        let pane = pane_in(Some("/projects/beta/src"));
        let ws = App::pane_workspace(&[], &store, &pane).map(|w| w.id);
        assert_eq!(ws, Some(CWD_WS));
    }

    #[test]
    fn pane_workspace_falls_back_to_the_opening_workspace_outside_any_project() {
        let store = two_workspaces();
        let pane = pane_in(Some("/tmp"));
        let ws = App::pane_workspace(&[], &store, &pane).map(|w| w.id);
        assert_eq!(ws, Some(STALE_WS));
    }

    #[test]
    fn pane_workspace_is_none_for_a_deleted_workspace() {
        let store = WorkspaceStore::default();
        let pane = pane_in(None);
        assert!(App::pane_workspace(&[], &store, &pane).is_none());
    }

    fn make_pane(id: u32, workspace_id: Option<u64>, labels: Vec<u32>) -> PaneEntry {
        PaneEntry {
            id,
            content: PaneContent::DeferredTerminal {
                cwd: None,
                pending_command: None,
                saved_title: None,
                title_pinned: false,
                scrollback_file: None,
            },
            manual_width: None,
            last_size: (80, 24),
            labels,
            last_active_at: 0,
            workspace_id,
        }
    }

    #[test]
    fn pane_passes_tab_filter_no_filter() {
        let pane = make_pane(1, Some(42), vec![10]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = WorkspaceStore::default();
        assert!(App::pane_matches_tab_filter(
            &pane, &sessions, &ws, None, None
        ));
    }

    /// A store holding workspace 42, the one the filter tests' panes were
    /// opened in (a workspace that no longer exists is no group at all).
    fn store_with_42() -> WorkspaceStore {
        WorkspaceStore {
            workspaces: vec![workspace(42, "/projects/forty-two")],
        }
    }

    #[test]
    fn a_pane_of_a_deleted_workspace_is_listed_under_other() {
        let pane = make_pane(1, Some(42), vec![]);
        let ws = WorkspaceStore::default();
        assert!(App::pane_matches_tab_filter(
            &pane,
            &[],
            &ws,
            Some(None),
            None
        ));
        assert!(!App::pane_matches_tab_filter(
            &pane,
            &[],
            &ws,
            Some(Some(42)),
            None
        ));
    }

    #[test]
    fn pane_passes_tab_filter_workspace_match() {
        let pane = make_pane(1, Some(42), vec![]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        // workspace_id=Some(42), filter=Some(Some(42)) → match
        assert!(App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            Some(Some(42)),
            None,
        ));
    }

    #[test]
    fn pane_passes_tab_filter_workspace_mismatch() {
        let pane = make_pane(1, Some(42), vec![]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        // workspace_id=Some(42), filter=Some(Some(99)) → no match
        assert!(!App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            Some(Some(99)),
            None,
        ));
    }

    #[test]
    fn pane_passes_tab_filter_label_match() {
        let pane = make_pane(1, None, vec![5, 10]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        assert!(App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            None,
            Some(10)
        ));
    }

    #[test]
    fn pane_passes_tab_filter_label_mismatch() {
        let pane = make_pane(1, None, vec![5, 10]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        assert!(!App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            None,
            Some(99)
        ));
    }

    #[test]
    fn pane_passes_tab_filter_both_filters_must_pass() {
        let pane = make_pane(1, Some(42), vec![10]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        // Both match → pass
        assert!(App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            Some(Some(42)),
            Some(10),
        ));
        // Workspace matches, label doesn't → fail
        assert!(!App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            Some(Some(42)),
            Some(99),
        ));
        // Workspace doesn't match, label does → fail
        assert!(!App::pane_matches_tab_filter(
            &pane,
            &sessions,
            &ws,
            Some(Some(99)),
            Some(10),
        ));
    }

    #[test]
    fn pane_passes_tab_filter_other_workspace() {
        // "Other" = Some(None) matches panes with no workspace
        let pane_no_ws = make_pane(1, None, vec![]);
        let pane_with_ws = make_pane(2, Some(42), vec![]);
        let sessions: Vec<SessionEntry> = vec![];
        let ws = store_with_42();
        // pane with no workspace → pane_group returns None → matches Some(None)
        assert!(App::pane_matches_tab_filter(
            &pane_no_ws,
            &sessions,
            &ws,
            Some(None),
            None,
        ));
        // pane with workspace → pane_group returns Some(42) → doesn't match Some(None)
        assert!(!App::pane_matches_tab_filter(
            &pane_with_ws,
            &sessions,
            &ws,
            Some(None),
            None,
        ));
    }

    #[test]
    fn a_saved_panel_ratio_that_is_no_number_falls_back() {
        for broken in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(super::safe_ratio(broken, 0.3), 0.3);
        }
        assert_eq!(super::safe_ratio(2.0, 0.3), 0.95);
    }
}
