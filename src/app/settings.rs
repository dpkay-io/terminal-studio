use serde::{Deserialize, Serialize};

use super::diff_parser::DiffViewMode;
use crate::app_files;
use crate::logging::LogLevel;
use crate::theme;
use crate::util::JsonFile;

const FILE: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorStyle {
    Block,
    Underline,
    Beam,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InfoBarPosition {
    Top,
    /// New splits put their info bar under the pane.
    #[default]
    Bottom,
    Hidden,
}

/// Left nav rows per section that never move on their own (0 = sort every
/// section by most recent).
pub(super) const NAV_STABLE_ROWS_DEFAULT: usize = 7;
/// Workspace list rows that never move on their own (0 = most recent first).
pub(super) const WORKSPACE_STABLE_ROWS_DEFAULT: usize = 5;
/// The fewest and the most closed terminals that can be kept.
pub(super) const CLOSED_SESSIONS_MIN: usize = 5;
pub(super) const CLOSED_SESSIONS_MAX: usize = 100;
/// The most rows either list may keep in place.
pub(super) const STABLE_ROWS_MAX: usize = 100;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub(super) struct AppSettings {
    pub(super) default_workspace_id: Option<u64>,
    pub(super) restore_last_session: bool,
    pub(super) theme_id: theme::ThemeId,
    pub(super) last_update_check: Option<u64>,
    pub(super) skip_version: Option<String>,
    pub(super) font_size: f32,
    pub(super) scrollback_lines: usize,
    pub(super) cursor_style: CursorStyle,
    pub(super) cursor_blink: bool,
    pub(super) scroll_on_output: bool,
    pub(super) scroll_lines: u32,
    pub(super) default_shell: Option<String>,
    pub(super) show_sys_monitor: bool,
    pub(super) diff_view_mode: DiffViewMode,
    pub(super) max_closed_sessions: usize,
    pub(super) save_scrollback_on_close: bool,
    pub(super) save_scrollback_on_exit: bool,
    pub(super) log_level: LogLevel,
    pub(super) info_bar_position: InfoBarPosition,
    /// A row of tabs above each split, one per tab it holds (off until
    /// turned on). The session list shows every tab either way.
    pub(super) show_tab_bar: bool,
    /// The title bar takes the active workspace's colour. The tab bar and
    /// the session list mark each tab's workspace colour either way, so this
    /// can be turned off when they are enough.
    pub(super) workspace_color_on_titlebar: bool,
    /// The top rows of each left nav section that stay in place; a session
    /// used from below them moves to the top (`NavOrder`).
    pub(super) nav_stable_rows: usize,
    /// The top rows of the workspace list that stay in place; a workspace
    /// switched to from below them moves to the top (`NavOrder`).
    pub(super) workspace_stable_rows: usize,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            default_workspace_id: None,
            restore_last_session: true,
            theme_id: theme::ThemeId::CatppuccinMocha,
            last_update_check: None,
            skip_version: None,
            font_size: 14.0,
            scrollback_lines: 100_000,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
            scroll_on_output: false,
            scroll_lines: 3,
            default_shell: None,
            show_sys_monitor: false,
            diff_view_mode: DiffViewMode::Inline,
            max_closed_sessions: 50,
            save_scrollback_on_close: true,
            save_scrollback_on_exit: true,
            log_level: LogLevel::default(),
            info_bar_position: InfoBarPosition::default(),
            show_tab_bar: false,
            workspace_color_on_titlebar: true,
            nav_stable_rows: NAV_STABLE_ROWS_DEFAULT,
            workspace_stable_rows: WORKSPACE_STABLE_ROWS_DEFAULT,
        }
    }
}

impl AppSettings {
    pub(super) fn load() -> Self {
        let file = app_files::load(FILE);
        let moved = matches!(file, JsonFile::Unreadable);
        let settings = Self::from_file(file);
        if moved {
            // Or the next start takes the usual defaults.
            settings.save();
        }
        theme::set_theme(settings.theme_id);
        settings
    }

    fn from_file(file: JsonFile<Self>) -> Self {
        match file {
            JsonFile::Read(settings) => settings.sanitized(),
            JsonFile::Missing => Self::default(),
            // How many closed terminals were to be kept isn't known: closing
            // one deletes those beyond it.
            JsonFile::Damaged(_) | JsonFile::Unreadable => Self {
                max_closed_sessions: CLOSED_SESSIONS_MAX,
                ..Self::default()
            },
        }
    }

    /// Values a hand-edited file may hold out of range, brought back in.
    fn sanitized(mut self) -> Self {
        self.nav_stable_rows = self.nav_stable_rows.min(STABLE_ROWS_MAX);
        self.workspace_stable_rows = self.workspace_stable_rows.min(STABLE_ROWS_MAX);
        self
    }

    /// False when they could not be written (`app_files` says why).
    pub(super) fn save(&self) -> bool {
        app_files::save(FILE, self)
    }

    /// Whether the latest save failed.
    pub(super) fn are_unsaved() -> bool {
        app_files::is_unsaved(FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_are_lost_keep_every_closed_terminal() {
        let kept = |file| AppSettings::from_file(file).max_closed_sessions;
        let usual = AppSettings::default().max_closed_sessions;
        assert!(usual < CLOSED_SESSIONS_MAX);
        assert_eq!(kept(JsonFile::Missing), usual);
        assert_eq!(kept(JsonFile::Damaged(None)), CLOSED_SESSIONS_MAX);
        assert_eq!(kept(JsonFile::Unreadable), CLOSED_SESSIONS_MAX);
        let saved = AppSettings {
            max_closed_sessions: CLOSED_SESSIONS_MIN,
            ..Default::default()
        };
        assert_eq!(kept(JsonFile::Read(saved)), CLOSED_SESSIONS_MIN);
    }

    #[test]
    fn test_default_settings_values() {
        let s = AppSettings::default();
        assert_eq!(s.default_workspace_id, None);
        assert!(s.restore_last_session);
        assert_eq!(s.theme_id, theme::ThemeId::CatppuccinMocha);
        assert_eq!(s.last_update_check, None);
        assert_eq!(s.skip_version, None);
        assert!((s.font_size - 14.0).abs() < f32::EPSILON);
        assert_eq!(s.scrollback_lines, 100_000);
        assert_eq!(s.cursor_style, CursorStyle::Block);
        assert!(s.cursor_blink);
        assert!(!s.scroll_on_output);
        assert_eq!(s.default_shell, None);
        assert!(!s.show_sys_monitor);
        assert!(!s.show_tab_bar, "the tab bar is off until turned on");
        assert_eq!(s.info_bar_position, InfoBarPosition::Bottom);
    }

    #[test]
    fn saved_tab_bar_and_info_bar_choices_are_kept() {
        let s: AppSettings =
            serde_json::from_str(r#"{"show_tab_bar":true,"info_bar_position":"Top"}"#).unwrap();
        assert!(s.show_tab_bar);
        assert_eq!(s.info_bar_position, InfoBarPosition::Top);
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert!(
            !old.show_tab_bar,
            "a file without them gets the new defaults"
        );
        assert_eq!(old.info_bar_position, InfoBarPosition::Bottom);
    }

    #[test]
    fn nav_stable_rows_defaults_to_seven() {
        assert_eq!(AppSettings::default().nav_stable_rows, 7);
    }

    #[test]
    fn workspace_stable_rows_defaults_to_five() {
        assert_eq!(AppSettings::default().workspace_stable_rows, 5);
    }

    #[test]
    fn old_settings_file_gets_default_stable_rows() {
        let s: AppSettings = serde_json::from_str(r#"{"font_size":14.0}"#).unwrap();
        assert_eq!(s.nav_stable_rows, 7);
        assert_eq!(s.workspace_stable_rows, 5);
    }

    #[test]
    fn titlebar_shows_workspace_colour_by_default_and_in_old_files() {
        assert!(AppSettings::default().workspace_color_on_titlebar);
        let s: AppSettings = serde_json::from_str(r#"{"font_size":14.0}"#).unwrap();
        assert!(s.workspace_color_on_titlebar);
        let off: AppSettings =
            serde_json::from_str(r#"{"workspace_color_on_titlebar":false}"#).unwrap();
        assert!(!off.workspace_color_on_titlebar);
    }

    #[test]
    fn nav_stable_rows_clamped_on_load() {
        let s = AppSettings {
            nav_stable_rows: 5000,
            workspace_stable_rows: 5000,
            ..Default::default()
        };
        let s = s.sanitized();
        assert_eq!(s.nav_stable_rows, 100);
        assert_eq!(s.workspace_stable_rows, 100);
    }

    #[test]
    fn test_cursor_style_roundtrip() {
        for style in [
            CursorStyle::Block,
            CursorStyle::Underline,
            CursorStyle::Beam,
        ] {
            let json = serde_json::to_string(&style).unwrap();
            let restored: CursorStyle = serde_json::from_str(&json).unwrap();
            assert_eq!(restored, style);
        }
    }

    #[test]
    fn test_settings_roundtrip() {
        let original = AppSettings {
            font_size: 18.0,
            scrollback_lines: 5000,
            cursor_style: CursorStyle::Beam,
            cursor_blink: false,
            restore_last_session: false,
            default_workspace_id: Some(42),
            scroll_on_output: true,
            default_shell: Some("/bin/zsh".into()),
            show_sys_monitor: true,
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&original).unwrap();
        let restored: AppSettings = serde_json::from_str(&json).unwrap();
        assert!((restored.font_size - 18.0).abs() < f32::EPSILON);
        assert_eq!(restored.scrollback_lines, 5000);
        assert_eq!(restored.cursor_style, CursorStyle::Beam);
        assert!(!restored.cursor_blink);
        assert!(!restored.restore_last_session);
        assert_eq!(restored.default_workspace_id, Some(42));
        assert!(restored.scroll_on_output);
        assert_eq!(restored.default_shell, Some("/bin/zsh".into()));
        assert!(restored.show_sys_monitor);
    }

    #[test]
    fn test_settings_missing_fields_use_defaults() {
        let json = "{}";
        let s: AppSettings = serde_json::from_str(json).unwrap();
        let d = AppSettings::default();
        assert!((s.font_size - d.font_size).abs() < f32::EPSILON);
        assert_eq!(s.scrollback_lines, d.scrollback_lines);
        assert_eq!(s.cursor_style, d.cursor_style);
        assert_eq!(s.cursor_blink, d.cursor_blink);
        assert_eq!(s.restore_last_session, d.restore_last_session);
        assert_eq!(s.default_workspace_id, d.default_workspace_id);
        assert_eq!(s.theme_id, d.theme_id);
        assert_eq!(s.show_sys_monitor, d.show_sys_monitor);
    }

    #[test]
    fn test_saved_sys_monitor_choice_overrides_default() {
        // Users who saved the monitor as visible keep it visible.
        let s: AppSettings = serde_json::from_str(r#"{"show_sys_monitor": true}"#).unwrap();
        assert!(s.show_sys_monitor);
    }

    #[test]
    fn test_settings_partial_json() {
        let json = r#"{"font_size": 16.0, "cursor_blink": false}"#;
        let s: AppSettings = serde_json::from_str(json).unwrap();
        // Explicit values from JSON
        assert!((s.font_size - 16.0).abs() < f32::EPSILON);
        assert!(!s.cursor_blink);
        // Remaining fields fall back to defaults
        assert_eq!(s.scrollback_lines, 100_000);
        assert_eq!(s.cursor_style, CursorStyle::Block);
        assert!(s.restore_last_session);
        assert_eq!(s.theme_id, theme::ThemeId::CatppuccinMocha);
    }
}
