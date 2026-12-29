//! Which layer each source file belongs to once the folders are sorted out:
//! the table under "Target structure" in
//! `docs/superpowers/specs/2026-12-24-restructure-design.md`. A row is a file,
//! or a folder ending in `/`. A new file outside those folders needs a row.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Core,
    Terminal,
    Ui,
    App,
}

impl Layer {
    /// Whether code of this layer may use our code of layer `other`. The
    /// design doesn't say what `ui` may use, so it uses nothing.
    pub fn may_use(self, other: Layer) -> bool {
        self == other || self == Layer::App || (self == Layer::Terminal && other == Layer::Core)
    }

    pub fn may_use_ui_crates(self) -> bool {
        matches!(self, Layer::Ui | Layer::App)
    }
}

pub struct LayerTable {
    pub layers: &'static [(Layer, &'static [&'static str])],
}

impl LayerTable {
    pub fn covers(row: &str, path: &str) -> bool {
        path == row || (row.ends_with('/') && path.starts_with(row))
    }

    pub fn of(&self, path: &str) -> Option<Layer> {
        let has = |rows: &[&str]| rows.iter().any(|row| Self::covers(row, path));
        self.layers
            .iter()
            .find(|(_, rows)| has(rows))
            .map(|(layer, _)| *layer)
    }

    pub fn rows(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.layers
            .iter()
            .flat_map(|(_, rows)| rows.iter().copied())
    }
}

pub const TABLE: LayerTable = LayerTable {
    layers: &[
        (Layer::Core, CORE),
        (Layer::Terminal, TERMINAL),
        (Layer::Ui, UI),
        (Layer::App, APP),
    ],
};

/// Utilities, logging, workspaces, notes, git and file watching, closed
/// sessions, file search, URL and Markdown path detection, system monitor,
/// updater.
const CORE: &[&str] = &[
    "src/app/closed_session_saves.rs",
    "src/app/closed_sessions.rs",
    "src/app/conflict_parser.rs",
    "src/app/diff_parser.rs",
    "src/app/file_browser.rs",
    "src/app/folder_identity.rs",
    "src/app/folder_listings.rs",
    "src/app/folder_watches.rs",
    "src/app/git_change.rs",
    "src/app/git_cmd.rs",
    "src/app/git_commits.rs",
    "src/app/git_file_diff.rs",
    "src/app/git_paths.rs",
    "src/app/git_state.rs",
    "src/app/git_worker.rs",
    "src/app/gitignore_file.rs",
    "src/app/watcher.rs",
    "src/app/workspace_git_worker.rs",
    "src/app_files.rs",
    "src/clock.rs",
    "src/clock/",
    "src/file_search_worker.rs",
    "src/git/",
    "src/logging.rs",
    "src/md_detector.rs",
    "src/notes/",
    "src/sys_monitor.rs",
    "src/updater/",
    "src/url_detector.rs",
    "src/util.rs",
    "src/workspace.rs",
];

/// The emulator session, selection, PTY and shells, foreground process, Claude
/// session lookup, scrollback capture, restore and saver, terminal search.
const TERMINAL: &[&str] = &[
    "src/app/claude_session.rs",
    "src/app/saved_output.rs",
    "src/app/scrollback_capture.rs",
    "src/app/scrollback_inject.rs",
    "src/app/scrollback_saver.rs",
    "src/pty/",
    "src/search.rs",
    "src/search_worker.rs",
    "src/terminal/",
];

/// Theme, components, syntax highlighting.
const UI: &[&str] = &["src/syntax.rs", "src/theme.rs", "src/ui_kit/"];

/// Everything else: windows, frame order, features, platform glue, the
/// renderer, settings, saved session types, panes and splits, shortcuts.
const APP: &[&str] = &[
    "src/app.rs",
    "src/app/actions.rs",
    "src/app/back_navigation.rs",
    "src/app/close_guard.rs",
    "src/app/commit_dialog.rs",
    "src/app/conflict_pane.rs",
    "src/app/content_zoom.rs",
    "src/app/cursor_blink.rs",
    "src/app/deferred_terminals.rs",
    "src/app/diff_scroll.rs",
    "src/app/disk_changes.rs",
    "src/app/drag.rs",
    "src/app/duplicate_tab.rs",
    "src/app/editor_texts.rs",
    "src/app/empty_preedits.rs",
    "src/app/features/",
    "src/app/feedback.rs",
    "src/app/file_text.rs",
    "src/app/find_in_tab.rs",
    "src/app/focus_history.rs",
    "src/app/folders_on_show.rs",
    "src/app/fonts.rs",
    "src/app/git_actions.rs",
    "src/app/git_dialogs.rs",
    "src/app/git_diff.rs",
    "src/app/global_search.rs",
    "src/app/global_shortcuts.rs",
    "src/app/input.rs",
    "src/app/key_capture.rs",
    "src/app/labels.rs",
    "src/app/layout_shortcuts.rs",
    "src/app/macos_fullscreen.rs",
    "src/app/macos_menu.rs",
    "src/app/macos_quit.rs",
    "src/app/markdown.rs",
    "src/app/markdown_loads.rs",
    "src/app/markdown_texts.rs",
    "src/app/multi_window.rs",
    "src/app/nav_order_sync.rs",
    "src/app/new_pane_scope.rs",
    "src/app/new_tab.rs",
    "src/app/next_frame.rs",
    "src/app/not_started.rs",
    "src/app/notes_link.rs",
    "src/app/open_paths.rs",
    "src/app/os_drop.rs",
    "src/app/pane.rs",
    "src/app/pane_state.rs",
    "src/app/pending_open.rs",
    "src/app/persistence.rs",
    "src/app/preview_shortcut.rs",
    "src/app/pty_resize.rs",
    "src/app/quit.rs",
    "src/app/restart.rs",
    "src/app/run_again.rs",
    "src/app/save_as.rs",
    "src/app/save_guard.rs",
    "src/app/session_state.rs",
    "src/app/settings.rs",
    "src/app/settling_frame.rs",
    "src/app/shortcut_tips.rs",
    "src/app/spawn_guard.rs",
    "src/app/split_terminal.rs",
    "src/app/state.rs",
    "src/app/tab_focus.rs",
    "src/app/term_context_menu.rs",
    "src/app/term_ime.rs",
    "src/app/term_links.rs",
    "src/app/term_mouse.rs",
    "src/app/term_selection_drag.rs",
    "src/app/term_typing.rs",
    "src/app/testkit/",
    "src/app/text_box_chords.rs",
    "src/app/title.rs",
    "src/app/typing_order.rs",
    "src/app/ui/",
    "src/app/unsplit.rs",
    "src/app/view_toggles.rs",
    "src/app/wheel_scroll.rs",
    "src/app/window_splits.rs",
    "src/app/window_state.rs",
    "src/app/window_tabs.rs",
    "src/app/window_zoom.rs",
    "src/app/worker_manager.rs",
    "src/app/workspace_colors.rs",
    "src/app/workspace_order_sync.rs",
    "src/app/workspace_ui.rs",
    "src/app/zoomed_split.rs",
    "src/bench_support.rs",
    "src/desktop.rs",
    "src/editor_group.rs",
    "src/keybindings.rs",
    "src/lib.rs",
    "src/macos_hotkeys.rs",
    "src/macos_key_repeat.rs",
    "src/macos_objc.rs",
    "src/main.rs",
    "src/os_cursor.rs",
    "src/pane_tree.rs",
    "src/renderer/",
    "src/renderer_choice.rs",
    "src/shortcuts.rs",
    "src/single_instance.rs",
    "src/x11_probe.rs",
];
