use std::collections::HashMap;

use crate::keybindings::KeybindingsConfig;

fn os_reserved_shortcuts() -> Vec<Shortcut> {
    // Which chords the system takes is this machine's own setting: a
    // scenario names them itself.
    #[cfg(feature = "testkit")]
    if crate::app::testkit::is_running() {
        return crate::app::testkit::system_chords();
    }
    #[cfg(target_os = "macos")]
    return crate::macos_hotkeys::reserved_shortcuts();
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

/// The numbered tab shortcuts (⌘1–9), in order: the one place their count
/// and each one's index come from.
pub const NUMBERED_TAB_ACTIONS: [AppAction; 9] = [
    AppAction::SwitchToTab1,
    AppAction::SwitchToTab2,
    AppAction::SwitchToTab3,
    AppAction::SwitchToTab4,
    AppAction::SwitchToTab5,
    AppAction::SwitchToTab6,
    AppAction::SwitchToTab7,
    AppAction::SwitchToTab8,
    AppAction::SwitchToTab9,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppAction {
    // Panel navigation
    ToggleLeftSidebar,
    ToggleRightSidebar,
    ToggleTabBar,
    FocusTerminal,

    // Tab management
    NewTerminalTab,
    NewFile,
    CloseCurrentPane,
    SwitchToTab1,
    SwitchToTab2,
    SwitchToTab3,
    SwitchToTab4,
    SwitchToTab5,
    SwitchToTab6,
    SwitchToTab7,
    SwitchToTab8,
    SwitchToTab9,
    PreviousTab,
    NextTab,
    SwitchToLastSession,
    /// Back to the tab focused before, in its split (each window's own history).
    GoBack,
    /// Forward again after Back.
    GoForward,

    // Pane splits
    SplitHorizontal,
    SplitVertical,
    /// Leave split mode for one split: its tabs join the split beside it.
    Unsplit,
    /// Leave split mode entirely: every tab in one split.
    UnsplitAll,

    // Workspace
    OpenSettings,
    NextWorkspace,
    PrevWorkspace,

    // Right panel tabs
    RightTabDirectory,
    RightTabGitDiff,
    ToggleNotes,
    /// The Markdown preview of the note or file in use (see
    /// `app/preview_shortcut.rs`).
    ToggleMarkdownPreview,

    // Session
    DuplicateSession,

    // Terminal
    CopySelection,

    // Search
    FocusSessionSearch,
    FocusFileSearch,

    // Help
    ToggleShortcutHelp,

    // Quick Switcher
    OpenQuickSwitcher,

    // Terminal search
    SearchTerminal,

    // Global search across all sessions
    SearchAllSessions,

    // Pane zoom
    ZoomPane,

    // Command palette
    CommandPalette,

    // File finder
    OpenFileFinder,

    // Session history
    ReopenClosedSession,

    // Editor group navigation
    FocusNextGroup,
    FocusPrevGroup,
    FocusGroupUp,
    FocusGroupDown,
    MoveTabToNextGroup,
    MoveTabToPrevGroup,
    MoveTabToUpGroup,
    MoveTabToDownGroup,

    // File explorer
    RevealInExplorer,

    // Window
    ToggleFullscreen,
    /// The whole window bigger, as a browser's Zoom In (`app/window_zoom.rs`).
    ZoomWindowIn,
    ZoomWindowOut,
    /// The whole window back to 100 %.
    ZoomWindowReset,
}

impl AppAction {
    pub fn name(self) -> &'static str {
        match self {
            Self::ToggleLeftSidebar => "toggle_left_sidebar",
            Self::ToggleRightSidebar => "toggle_right_sidebar",
            Self::ToggleTabBar => "toggle_tab_bar",
            Self::FocusTerminal => "focus_terminal",
            Self::NewTerminalTab => "new_terminal_tab",
            Self::NewFile => "new_file",
            Self::CloseCurrentPane => "close_current_pane",
            Self::SwitchToTab1 => "switch_to_tab_1",
            Self::SwitchToTab2 => "switch_to_tab_2",
            Self::SwitchToTab3 => "switch_to_tab_3",
            Self::SwitchToTab4 => "switch_to_tab_4",
            Self::SwitchToTab5 => "switch_to_tab_5",
            Self::SwitchToTab6 => "switch_to_tab_6",
            Self::SwitchToTab7 => "switch_to_tab_7",
            Self::SwitchToTab8 => "switch_to_tab_8",
            Self::SwitchToTab9 => "switch_to_tab_9",
            Self::PreviousTab => "previous_tab",
            Self::NextTab => "next_tab",
            Self::SwitchToLastSession => "switch_to_last_session",
            Self::GoBack => "go_back",
            Self::GoForward => "go_forward",
            Self::SplitHorizontal => "split_horizontal",
            Self::SplitVertical => "split_vertical",
            Self::Unsplit => "unsplit",
            Self::UnsplitAll => "unsplit_all",
            Self::OpenSettings => "open_settings",
            Self::NextWorkspace => "next_workspace",
            Self::PrevWorkspace => "prev_workspace",
            Self::RightTabDirectory => "right_tab_directory",
            Self::RightTabGitDiff => "right_tab_git_diff",
            Self::ToggleNotes => "toggle_notes",
            Self::ToggleMarkdownPreview => "toggle_markdown_preview",
            Self::DuplicateSession => "duplicate_session",
            Self::CopySelection => "copy_selection",
            Self::FocusSessionSearch => "focus_session_search",
            Self::FocusFileSearch => "focus_file_search",
            Self::ToggleShortcutHelp => "toggle_shortcut_help",
            Self::OpenQuickSwitcher => "open_quick_switcher",
            Self::SearchTerminal => "search_terminal",
            Self::SearchAllSessions => "search_all_sessions",
            Self::ZoomPane => "zoom_pane",
            Self::CommandPalette => "command_palette",
            Self::OpenFileFinder => "open_file_finder",
            Self::ReopenClosedSession => "reopen_closed_session",
            Self::FocusNextGroup => "focus_next_group",
            Self::FocusPrevGroup => "focus_prev_group",
            Self::FocusGroupUp => "focus_group_up",
            Self::FocusGroupDown => "focus_group_down",
            Self::MoveTabToNextGroup => "move_tab_to_next_group",
            Self::MoveTabToPrevGroup => "move_tab_to_prev_group",
            Self::MoveTabToUpGroup => "move_tab_to_up_group",
            Self::MoveTabToDownGroup => "move_tab_to_down_group",
            Self::RevealInExplorer => "reveal_in_explorer",
            Self::ToggleFullscreen => "toggle_fullscreen",
            Self::ZoomWindowIn => "zoom_window_in",
            Self::ZoomWindowOut => "zoom_window_out",
            Self::ZoomWindowReset => "zoom_window_reset",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "toggle_left_sidebar" => Some(Self::ToggleLeftSidebar),
            "toggle_right_sidebar" => Some(Self::ToggleRightSidebar),
            "toggle_tab_bar" => Some(Self::ToggleTabBar),
            "focus_terminal" => Some(Self::FocusTerminal),
            "new_terminal_tab" => Some(Self::NewTerminalTab),
            "new_file" => Some(Self::NewFile),
            "close_current_pane" => Some(Self::CloseCurrentPane),
            "switch_to_tab_1" => Some(Self::SwitchToTab1),
            "switch_to_tab_2" => Some(Self::SwitchToTab2),
            "switch_to_tab_3" => Some(Self::SwitchToTab3),
            "switch_to_tab_4" => Some(Self::SwitchToTab4),
            "switch_to_tab_5" => Some(Self::SwitchToTab5),
            "switch_to_tab_6" => Some(Self::SwitchToTab6),
            "switch_to_tab_7" => Some(Self::SwitchToTab7),
            "switch_to_tab_8" => Some(Self::SwitchToTab8),
            "switch_to_tab_9" => Some(Self::SwitchToTab9),
            "previous_tab" => Some(Self::PreviousTab),
            "next_tab" => Some(Self::NextTab),
            "switch_to_last_session" => Some(Self::SwitchToLastSession),
            "go_back" => Some(Self::GoBack),
            "go_forward" => Some(Self::GoForward),
            "split_horizontal" => Some(Self::SplitHorizontal),
            "split_vertical" => Some(Self::SplitVertical),
            "unsplit" => Some(Self::Unsplit),
            "unsplit_all" => Some(Self::UnsplitAll),
            "open_settings" => Some(Self::OpenSettings),
            "next_workspace" => Some(Self::NextWorkspace),
            "prev_workspace" => Some(Self::PrevWorkspace),
            "right_tab_directory" => Some(Self::RightTabDirectory),
            "right_tab_git_diff" => Some(Self::RightTabGitDiff),
            "toggle_notes" => Some(Self::ToggleNotes),
            "toggle_markdown_preview" => Some(Self::ToggleMarkdownPreview),
            "duplicate_session" => Some(Self::DuplicateSession),
            "copy_selection" => Some(Self::CopySelection),
            "focus_session_search" => Some(Self::FocusSessionSearch),
            "focus_file_search" => Some(Self::FocusFileSearch),
            "toggle_shortcut_help" => Some(Self::ToggleShortcutHelp),
            "open_quick_switcher" => Some(Self::OpenQuickSwitcher),
            "search_terminal" => Some(Self::SearchTerminal),
            "search_all_sessions" => Some(Self::SearchAllSessions),
            "zoom_pane" => Some(Self::ZoomPane),
            "command_palette" => Some(Self::CommandPalette),
            "open_file_finder" => Some(Self::OpenFileFinder),
            "reopen_closed_session" => Some(Self::ReopenClosedSession),
            "focus_next_group" => Some(Self::FocusNextGroup),
            "focus_prev_group" => Some(Self::FocusPrevGroup),
            "focus_group_up" => Some(Self::FocusGroupUp),
            "focus_group_down" => Some(Self::FocusGroupDown),
            "move_tab_to_next_group" => Some(Self::MoveTabToNextGroup),
            "move_tab_to_prev_group" => Some(Self::MoveTabToPrevGroup),
            "move_tab_to_up_group" => Some(Self::MoveTabToUpGroup),
            "move_tab_to_down_group" => Some(Self::MoveTabToDownGroup),
            "reveal_in_explorer" => Some(Self::RevealInExplorer),
            "toggle_fullscreen" => Some(Self::ToggleFullscreen),
            "zoom_window_in" => Some(Self::ZoomWindowIn),
            "zoom_window_out" => Some(Self::ZoomWindowOut),
            "zoom_window_reset" => Some(Self::ZoomWindowReset),
            _ => None,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::ToggleLeftSidebar => "Toggle left sidebar",
            Self::ToggleRightSidebar => "Toggle right sidebar",
            Self::ToggleTabBar => "Toggle tab bar",
            Self::FocusTerminal => "Focus terminal",
            Self::NewTerminalTab => "New terminal tab",
            Self::NewFile => "New file",
            Self::CloseCurrentPane => "Close current pane",
            Self::SwitchToTab1 => "Switch to tab 1",
            Self::SwitchToTab2 => "Switch to tab 2",
            Self::SwitchToTab3 => "Switch to tab 3",
            Self::SwitchToTab4 => "Switch to tab 4",
            Self::SwitchToTab5 => "Switch to tab 5",
            Self::SwitchToTab6 => "Switch to tab 6",
            Self::SwitchToTab7 => "Switch to tab 7",
            Self::SwitchToTab8 => "Switch to tab 8",
            Self::SwitchToTab9 => "Switch to tab 9",
            Self::PreviousTab => "Previous tab",
            Self::NextTab => "Next tab",
            Self::SwitchToLastSession => "Switch to last session",
            Self::GoBack => "Go back",
            Self::GoForward => "Go forward",
            Self::SplitHorizontal => "Split horizontal",
            Self::SplitVertical => "Split vertical",
            Self::Unsplit => "Unsplit (tabs join the split beside it)",
            Self::UnsplitAll => "Unsplit all (every tab in one split)",
            Self::OpenSettings => "Open settings",
            Self::NextWorkspace => "Next workspace",
            Self::PrevWorkspace => "Previous workspace",
            Self::RightTabDirectory => "Search in directory",
            Self::RightTabGitDiff => "Git diff panel",
            Self::ToggleNotes => "Toggle notes",
            Self::ToggleMarkdownPreview => "Toggle Markdown preview",
            Self::DuplicateSession => "Duplicate session",
            Self::CopySelection => "Copy selection",
            Self::FocusSessionSearch => "Search sessions",
            Self::FocusFileSearch => "Search files",
            Self::ToggleShortcutHelp => "Keyboard shortcuts",
            Self::OpenQuickSwitcher => "Quick switcher",
            Self::SearchTerminal => "Search terminal",
            Self::SearchAllSessions => "Search all sessions",
            Self::ZoomPane => "Zoom pane",
            Self::CommandPalette => "Command palette",
            Self::OpenFileFinder => "Open file finder",
            Self::ReopenClosedSession => "Reopen closed session",
            Self::FocusNextGroup => "Focus next group",
            Self::FocusPrevGroup => "Focus previous group",
            Self::FocusGroupUp => "Focus group above",
            Self::FocusGroupDown => "Focus group below",
            Self::MoveTabToNextGroup => "Move tab to next group",
            Self::MoveTabToPrevGroup => "Move tab to previous group",
            Self::MoveTabToUpGroup => "Move tab to group above",
            Self::MoveTabToDownGroup => "Move tab to group below",
            Self::RevealInExplorer => "Reveal file in explorer",
            Self::ToggleFullscreen => "Toggle full screen",
            Self::ZoomWindowIn => "Zoom in (whole window)",
            Self::ZoomWindowOut => "Zoom out (whole window)",
            Self::ZoomWindowReset => "Actual size (whole window)",
        }
    }

    pub fn tab_index(self) -> Option<usize> {
        NUMBERED_TAB_ACTIONS.iter().position(|&a| a == self)
    }

    /// Actions that only arrange tabs, splits and side panels. A text editor
    /// has no use for their chords, so they also work while one has the
    /// keyboard (see `app/layout_shortcuts.rs`).
    pub fn arranges_layout(self) -> bool {
        matches!(
            self,
            Self::SplitHorizontal
                | Self::SplitVertical
                | Self::Unsplit
                | Self::UnsplitAll
                | Self::CloseCurrentPane
                | Self::ToggleLeftSidebar
                | Self::ToggleRightSidebar
                | Self::ToggleTabBar
                | Self::PreviousTab
                | Self::NextTab
                | Self::SwitchToLastSession
                | Self::GoBack
                | Self::GoForward
        ) || self.tab_index().is_some()
    }

    /// Actions that also work while a file or note is being edited, besides
    /// those that arrange the layout and the global ones, which have their
    /// own rules. Copying is the text box's own.
    pub fn works_while_writing(self) -> bool {
        !self.arranges_layout() && !self.is_global() && self != Self::CopySelection
    }

    /// Actions that stay available while a modal or dialog is open, and
    /// regardless of which widget has keyboard focus.
    pub fn is_global(self) -> bool {
        matches!(
            self,
            Self::ToggleShortcutHelp
                | Self::OpenSettings
                | Self::FocusSessionSearch
                | Self::CommandPalette
                | Self::RightTabDirectory
                | Self::OpenQuickSwitcher
                | Self::NewTerminalTab
                | Self::NewFile
                | Self::ZoomPane
                | Self::SearchAllSessions
                | Self::ReopenClosedSession
                | Self::OpenFileFinder
                | Self::SearchTerminal
                | Self::ToggleFullscreen
                | Self::ZoomWindowIn
                | Self::ZoomWindowOut
                | Self::ZoomWindowReset
        )
    }
}

/// The keys a focused text box acts on with the primary modifier held
/// (select all, copy, paste, cut, undo, redo), whatever else is held: egui's
/// text box matches them ignoring Shift and Alt, so ⇧⌘Z is redo there.
pub const TEXT_EDITING_PRIMARY_KEYS: [egui::Key; 6] = [
    egui::Key::A,
    egui::Key::C,
    egui::Key::V,
    egui::Key::X,
    egui::Key::Y,
    egui::Key::Z,
];

/// The keys egui's text box deletes text on with Ctrl held, whatever else is.
const TEXT_DELETING_CTRL_KEYS: [egui::Key; 4] =
    [egui::Key::H, egui::Key::K, egui::Key::U, egui::Key::W];

/// The keys egui's text box deletes text on with any modifier.
const TEXT_DELETING_KEYS: [egui::Key; 2] = [egui::Key::Backspace, egui::Key::Delete];

const IS_MAC: bool = cfg!(target_os = "macos");

// macOS modifier glyphs, in Apple's display order (Control, Option, Shift, Command).
const MAC_CONTROL: &str = "\u{2303}";
const MAC_OPTION: &str = "\u{2325}";
const MAC_SHIFT: &str = "\u{21E7}";
const MAC_COMMAND: &str = "\u{2318}";

const PC_CTRL: &str = "Ctrl";
const PC_ALT: &str = "Alt";
const PC_SHIFT: &str = "Shift";
const PC_SEPARATOR: &str = "+";

/// Display name of the Alt/Option modifier, for hints written outside the registry.
pub fn alt_modifier_label() -> &'static str {
    if IS_MAC {
        MAC_OPTION
    } else {
        "Alt+"
    }
}

/// egui reports the shifted symbol for some keys; bindings store the base key.
/// `+` is Shift+= on most keyboards, so a dedicated `+` key (the keypad's,
/// or a layout's own) reads as `=` too.
fn unshifted_key(key: egui::Key) -> egui::Key {
    match key {
        egui::Key::Questionmark => egui::Key::Slash,
        egui::Key::Pipe => egui::Key::Backslash,
        egui::Key::Plus => egui::Key::Equals,
        other => other,
    }
}

/// A key chord.
///
/// `ctrl` is the platform's primary modifier: Command on macOS, Ctrl
/// elsewhere. `control` is the physical Control key, needed on macOS for the
/// few standard chords that combine it with Command (such as Control-Command-F
/// for full screen). Off macOS, both flags mean Ctrl.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
    pub key: egui::Key,
}

impl Shortcut {
    /// The bare key with no modifiers.
    pub const fn key(key: egui::Key) -> Self {
        Shortcut {
            ctrl: false,
            shift: false,
            alt: false,
            control: false,
            key,
        }
    }

    /// The platform's primary modifier plus `key`.
    pub const fn primary(key: egui::Key) -> Self {
        Self::key(key).with_primary()
    }

    pub const fn with_primary(mut self) -> Self {
        self.ctrl = true;
        self
    }

    pub const fn with_shift(mut self) -> Self {
        self.shift = true;
        self
    }

    pub const fn with_alt(mut self) -> Self {
        self.alt = true;
        self
    }

    pub const fn with_control(mut self) -> Self {
        self.control = true;
        self
    }

    pub fn matches(&self, key: &egui::Key, mods: &egui::Modifiers) -> bool {
        self.matches_on(key, mods, IS_MAC)
    }

    /// Exact match: the chord shown in the UI is the only one that fires, so
    /// the label can never disagree with what actually works.
    fn matches_on(&self, key: &egui::Key, mods: &egui::Modifiers, is_mac: bool) -> bool {
        if unshifted_key(*key) != self.key || mods.shift != self.shift || mods.alt != self.alt {
            return false;
        }
        if is_mac {
            mods.mac_cmd == self.ctrl && mods.ctrl == self.control
        } else {
            !mods.mac_cmd && mods.ctrl == (self.ctrl || self.control)
        }
    }

    pub fn label(&self) -> String {
        self.label_on(IS_MAC)
    }

    /// Whether a focused text box acts on this chord itself (undo, redo,
    /// copy…), so a shortcut on it would take that from the text box.
    pub fn is_text_editing(&self) -> bool {
        self.ctrl && TEXT_EDITING_PRIMARY_KEYS.contains(&self.key)
    }

    /// Whether the chord types a character too, on some systems: "R" for
    /// Alt+Shift+R on Linux, "®" for ⌥R on macOS.
    fn types_text(&self) -> bool {
        self.alt && !self.ctrl && !self.control
    }

    /// Whether a focused text box would delete text on this chord.
    fn deletes_text(&self) -> bool {
        let with_ctrl = self.ctrl || self.control;
        (with_ctrl && TEXT_DELETING_CTRL_KEYS.contains(&self.key))
            || ((with_ctrl || self.alt || self.shift) && TEXT_DELETING_KEYS.contains(&self.key))
    }

    fn label_on(&self, is_mac: bool) -> String {
        if is_mac {
            let mut label = String::new();
            for (held, glyph) in [
                (self.control, MAC_CONTROL),
                (self.alt, MAC_OPTION),
                (self.shift, MAC_SHIFT),
                (self.ctrl, MAC_COMMAND),
            ] {
                if held {
                    label.push_str(glyph);
                }
            }
            label.push_str(display_key_name(self.key, is_mac));
            label
        } else {
            let mut parts = Vec::new();
            if self.ctrl || self.control {
                parts.push(PC_CTRL);
            }
            if self.alt {
                parts.push(PC_ALT);
            }
            if self.shift {
                parts.push(PC_SHIFT);
            }
            parts.push(display_key_name(self.key, is_mac));
            parts.join(PC_SEPARATOR)
        }
    }
}

/// Key name for display. macOS uses its standard symbols for keys that have
/// them; the persisted name (`key_name`) never changes.
fn display_key_name(key: egui::Key, is_mac: bool) -> &'static str {
    if !is_mac {
        return key_name(key);
    }
    match key {
        egui::Key::Enter => "\u{23CE}",
        egui::Key::ArrowLeft => "\u{2190}",
        egui::Key::ArrowUp => "\u{2191}",
        egui::Key::ArrowRight => "\u{2192}",
        egui::Key::ArrowDown => "\u{2193}",
        other => key_name(other),
    }
}

// ── Default keymaps ─────────────────────────────────────────────────────────

/// The default bindings for this platform: the single source of truth.
pub fn default_bindings() -> Vec<(Shortcut, AppAction)> {
    if IS_MAC {
        mac_default_bindings()
    } else {
        standard_default_bindings()
    }
}

fn tab_bindings(chord: fn(egui::Key) -> Shortcut) -> Vec<(Shortcut, AppAction)> {
    use egui::Key::*;
    [
        (Num1, AppAction::SwitchToTab1),
        (Num2, AppAction::SwitchToTab2),
        (Num3, AppAction::SwitchToTab3),
        (Num4, AppAction::SwitchToTab4),
        (Num5, AppAction::SwitchToTab5),
        (Num6, AppAction::SwitchToTab6),
        (Num7, AppAction::SwitchToTab7),
        (Num8, AppAction::SwitchToTab8),
        (Num9, AppAction::SwitchToTab9),
    ]
    .into_iter()
    .map(|(key, action)| (chord(key), action))
    .collect()
}

/// Windows and Linux: Ctrl+Shift chords, leaving plain Ctrl to the shell.
fn standard_default_bindings() -> Vec<(Shortcut, AppAction)> {
    use egui::Key::*;
    let cs = |key| Shortcut::primary(key).with_shift();
    let cas = |key| Shortcut::primary(key).with_alt();
    let mut bindings = vec![
        (cs(B), AppAction::ToggleLeftSidebar),
        (cs(E), AppAction::ToggleRightSidebar),
        // T for tabs. Ctrl+Alt+T alone opens a terminal on Ubuntu.
        (cas(T).with_shift(), AppAction::ToggleTabBar),
        (cs(Backtick), AppAction::FocusTerminal),
        (cs(N), AppAction::NewTerminalTab),
        (cas(N), AppAction::NewFile),
        (cs(W), AppAction::CloseCurrentPane),
        (cs(OpenBracket), AppAction::PreviousTab),
        (cs(CloseBracket), AppAction::NextTab),
        // Ctrl+Tab on every platform (the physical Control key on a Mac,
        // where Command-Tab is the system's app switcher). A terminal can't
        // tell it from Tab, so no shell or TUI loses anything.
        (
            Shortcut::key(Tab).with_control(),
            AppAction::SwitchToLastSession,
        ),
        // A browser's Back / Forward. Ctrl+[ alone is Escape in a terminal.
        (cas(OpenBracket), AppAction::GoBack),
        (cas(CloseBracket), AppAction::GoForward),
        (cs(Backslash), AppAction::SplitHorizontal),
        (cs(Minus), AppAction::SplitVertical),
        // The split chord with Alt added: undo the split, keeping its tabs.
        (cas(Backslash).with_shift(), AppAction::Unsplit),
        (cs(Comma), AppAction::OpenSettings),
        (cs(PageDown), AppAction::NextWorkspace),
        (cs(PageUp), AppAction::PrevWorkspace),
        (cs(D), AppAction::RightTabDirectory),
        (cs(G), AppAction::RightTabGitDiff),
        (cs(J), AppAction::ToggleNotes),
        // M for Markdown. VS Code's Shift+V would take paste from Linux
        // terminals (Ctrl+Shift+V).
        (cs(M), AppAction::ToggleMarkdownPreview),
        (cs(K), AppAction::DuplicateSession),
        (cs(C), AppAction::CopySelection),
        (cs(F), AppAction::FocusSessionSearch),
        (cs(P), AppAction::CommandPalette),
        (Shortcut::primary(P), AppAction::OpenFileFinder),
        (cs(Slash), AppAction::ToggleShortcutHelp),
        (cs(Space), AppAction::OpenQuickSwitcher),
        (Shortcut::primary(F), AppAction::SearchTerminal),
        (cs(T), AppAction::SearchAllSessions),
        (cs(Z), AppAction::ZoomPane),
        (cs(R), AppAction::ReopenClosedSession),
        (cas(ArrowRight), AppAction::FocusNextGroup),
        (cas(ArrowLeft), AppAction::FocusPrevGroup),
        (cas(ArrowDown), AppAction::FocusGroupDown),
        (cas(ArrowUp), AppAction::FocusGroupUp),
        (cas(ArrowRight).with_shift(), AppAction::MoveTabToNextGroup),
        (cas(ArrowLeft).with_shift(), AppAction::MoveTabToPrevGroup),
        (cas(ArrowDown).with_shift(), AppAction::MoveTabToDownGroup),
        (cas(ArrowUp).with_shift(), AppAction::MoveTabToUpGroup),
        // VS Code's "Reveal in Explorer"; Ctrl+Shift+R already reopens sessions.
        (
            Shortcut::key(R).with_shift().with_alt(),
            AppAction::RevealInExplorer,
        ),
        (Shortcut::key(F11), AppAction::ToggleFullscreen),
        // The browser chords. Zoom In also answers Shift+=, which is `+` on
        // most keyboards (as egui's own zoom keys did).
        (Shortcut::primary(Equals), AppAction::ZoomWindowIn),
        (
            Shortcut::primary(Equals).with_shift(),
            AppAction::ZoomWindowIn,
        ),
        (Shortcut::primary(Minus), AppAction::ZoomWindowOut),
        (Shortcut::primary(Num0), AppAction::ZoomWindowReset),
    ];
    bindings.extend(tab_bindings(cs));
    bindings
}

/// macOS: the same keys as every other platform, as in VS Code. The primary
/// modifier is Command instead of Ctrl (`Shortcut::ctrl` already means that),
/// and Shift and Option stay as they are. Command never reaches the shell, so
/// these never take keys from it.
///
/// The only departures are chords macOS itself owns; see
/// [`mac_system_override`].
fn mac_default_bindings() -> Vec<(Shortcut, AppAction)> {
    standard_default_bindings()
        .into_iter()
        .map(|(shortcut, action)| {
            let mac = mac_system_override(action, &shortcut).unwrap_or(shortcut);
            (mac, action)
        })
        .collect()
}

/// The Mac chord for actions whose standard chord macOS reserves. Every
/// override keeps the same key and changes only modifiers, except full
/// screen, which uses the Mac's own standard chord.
fn mac_system_override(action: AppAction, standard: &Shortcut) -> Option<Shortcut> {
    let without_shift = Shortcut {
        shift: false,
        ..standard.clone()
    };
    // The physical Control key in place of Command: the same chord as on
    // Windows and Linux.
    let with_control = Shortcut {
        ctrl: false,
        control: true,
        ..standard.clone()
    };
    match action {
        // Shift-Command-3/4/5/6 take screenshots; Command-1…9 is the Mac norm.
        _ if action.tab_index().is_some() => Some(without_shift),
        // Shift-Command-/ opens the Help menu search.
        AppAction::ToggleShortcutHelp => Some(without_shift),
        // Command-, opens Settings in every Mac app, and the app menu's
        // Settings… item shows it there.
        AppAction::OpenSettings => Some(without_shift),
        // Command-` (with or without Shift) cycles windows; VS Code uses Control-`.
        AppAction::FocusTerminal => Some(Shortcut {
            shift: false,
            ..with_control
        }),
        // Every Command-Space chord is taken (Spotlight, Finder search, input
        // sources, character viewer).
        AppAction::OpenQuickSwitcher => Some(with_control),
        // Option chords alone type characters on a Mac; VS Code adds Command.
        AppAction::RevealInExplorer => Some(Shortcut {
            ctrl: true,
            ..without_shift
        }),
        // Command-[ / Command-] are Back / Forward in every Mac browser and
        // in Finder.
        AppAction::GoBack | AppAction::GoForward => Some(Shortcut {
            alt: false,
            ..standard.clone()
        }),
        // F11 shows the desktop on a Mac; Control-Command-F is the Mac standard.
        AppAction::ToggleFullscreen => Some(Shortcut::primary(egui::Key::F).with_control()),
        _ => None,
    }
}

pub fn key_name(key: egui::Key) -> &'static str {
    match key {
        egui::Key::Backslash => "\\",
        egui::Key::Minus => "-",
        egui::Key::OpenBracket => "[",
        egui::Key::CloseBracket => "]",
        egui::Key::Backtick => "`",
        egui::Key::Slash => "/",
        egui::Key::Comma => ",",
        egui::Key::Period => ".",
        egui::Key::Semicolon => ";",
        egui::Key::Equals => "=",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Escape => "Esc",
        egui::Key::Tab => "Tab",
        egui::Key::Backspace => "Backspace",
        egui::Key::Enter => "Enter",
        egui::Key::Space => "Space",
        egui::Key::Insert => "Insert",
        egui::Key::Delete => "Delete",
        egui::Key::Home => "Home",
        egui::Key::End => "End",
        egui::Key::PageUp => "PgUp",
        egui::Key::PageDown => "PgDn",
        egui::Key::ArrowLeft => "Left",
        egui::Key::ArrowRight => "Right",
        egui::Key::ArrowUp => "Up",
        egui::Key::ArrowDown => "Down",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::F10 => "F10",
        egui::Key::F11 => "F11",
        egui::Key::F12 => "F12",
        _ => "?",
    }
}

/// Reverse lookup: parse a key name back to egui::Key. Returns None only for
/// the "?" fallback, so round-tripping through key_name/key_from_name is
/// lossless for all keys we can name.
pub fn key_from_name(name: &str) -> Option<egui::Key> {
    match name {
        "\\" => Some(egui::Key::Backslash),
        "-" => Some(egui::Key::Minus),
        "[" => Some(egui::Key::OpenBracket),
        "]" => Some(egui::Key::CloseBracket),
        "`" => Some(egui::Key::Backtick),
        "/" => Some(egui::Key::Slash),
        "," => Some(egui::Key::Comma),
        "." => Some(egui::Key::Period),
        ";" => Some(egui::Key::Semicolon),
        "=" => Some(egui::Key::Equals),
        "0" => Some(egui::Key::Num0),
        "1" => Some(egui::Key::Num1),
        "2" => Some(egui::Key::Num2),
        "3" => Some(egui::Key::Num3),
        "4" => Some(egui::Key::Num4),
        "5" => Some(egui::Key::Num5),
        "6" => Some(egui::Key::Num6),
        "7" => Some(egui::Key::Num7),
        "8" => Some(egui::Key::Num8),
        "9" => Some(egui::Key::Num9),
        "A" => Some(egui::Key::A),
        "B" => Some(egui::Key::B),
        "C" => Some(egui::Key::C),
        "D" => Some(egui::Key::D),
        "E" => Some(egui::Key::E),
        "F" => Some(egui::Key::F),
        "G" => Some(egui::Key::G),
        "H" => Some(egui::Key::H),
        "I" => Some(egui::Key::I),
        "J" => Some(egui::Key::J),
        "K" => Some(egui::Key::K),
        "L" => Some(egui::Key::L),
        "M" => Some(egui::Key::M),
        "N" => Some(egui::Key::N),
        "O" => Some(egui::Key::O),
        "P" => Some(egui::Key::P),
        "Q" => Some(egui::Key::Q),
        "R" => Some(egui::Key::R),
        "S" => Some(egui::Key::S),
        "T" => Some(egui::Key::T),
        "U" => Some(egui::Key::U),
        "V" => Some(egui::Key::V),
        "W" => Some(egui::Key::W),
        "X" => Some(egui::Key::X),
        "Y" => Some(egui::Key::Y),
        "Z" => Some(egui::Key::Z),
        "Esc" => Some(egui::Key::Escape),
        "Tab" => Some(egui::Key::Tab),
        "Backspace" => Some(egui::Key::Backspace),
        "Enter" => Some(egui::Key::Enter),
        "Space" => Some(egui::Key::Space),
        "Insert" => Some(egui::Key::Insert),
        "Delete" => Some(egui::Key::Delete),
        "Home" => Some(egui::Key::Home),
        "End" => Some(egui::Key::End),
        "PgUp" => Some(egui::Key::PageUp),
        "PgDn" => Some(egui::Key::PageDown),
        "Left" => Some(egui::Key::ArrowLeft),
        "Right" => Some(egui::Key::ArrowRight),
        "Up" => Some(egui::Key::ArrowUp),
        "Down" => Some(egui::Key::ArrowDown),
        "F1" => Some(egui::Key::F1),
        "F2" => Some(egui::Key::F2),
        "F3" => Some(egui::Key::F3),
        "F4" => Some(egui::Key::F4),
        "F5" => Some(egui::Key::F5),
        "F6" => Some(egui::Key::F6),
        "F7" => Some(egui::Key::F7),
        "F8" => Some(egui::Key::F8),
        "F9" => Some(egui::Key::F9),
        "F10" => Some(egui::Key::F10),
        "F11" => Some(egui::Key::F11),
        "F12" => Some(egui::Key::F12),
        _ => None,
    }
}

/// A keybindings file's chords plus the default chords of every action it
/// binds to nothing (one added since the file was written: the window zoom
/// keys, for instance), unless the file uses that chord for something else.
fn with_missing_defaults(
    mut bindings: Vec<(Shortcut, AppAction)>,
    defaults: Vec<(Shortcut, AppAction)>,
) -> Vec<(Shortcut, AppAction)> {
    let missing: Vec<_> = defaults
        .into_iter()
        .filter(|(chord, action)| {
            !bindings
                .iter()
                .any(|(bound, bound_action)| bound_action == action || bound == chord)
        })
        .collect();
    bindings.extend(missing);
    bindings
}

pub struct ShortcutGroup {
    pub name: &'static str,
    pub entries: Vec<(AppAction, Shortcut)>,
}

pub struct ShortcutRegistry {
    bindings: Vec<(Shortcut, AppAction)>,
    labels: HashMap<AppAction, String>,
    /// Chords the operating system takes before the app sees them.
    os_reserved: Vec<Shortcut>,
}

impl ShortcutRegistry {
    pub fn new() -> Self {
        let config = KeybindingsConfig::load();
        // With no valid bindings loaded, every default is missing.
        let bindings = with_missing_defaults(config.to_shortcut_pairs(), default_bindings());
        let registry = Self::with_bindings(bindings, os_reserved_shortcuts());
        registry.log_os_conflicts();
        registry
    }

    fn log_os_conflicts(&self) {
        log::info!(
            "{} system keyboard shortcuts are reserved by the OS",
            self.os_reserved.len()
        );
        for (shortcut, action) in &self.bindings {
            if self.os_reserved.contains(shortcut) {
                log::warn!(
                    "shortcut {} for {} is taken by the OS",
                    shortcut.label(),
                    action.name()
                );
            }
        }
    }

    /// A registry of `bindings` with nothing reserved by the OS.
    #[cfg(test)]
    pub(crate) fn for_tests(bindings: Vec<(Shortcut, AppAction)>) -> Self {
        Self::with_bindings(bindings, Vec::new())
    }

    fn with_bindings(bindings: Vec<(Shortcut, AppAction)>, os_reserved: Vec<Shortcut>) -> Self {
        // An action's first chord is the one shown (Zoom In: ⌘=, not ⇧⌘=),
        // as `find_shortcut` gives it.
        let mut labels = HashMap::new();
        for (shortcut, action) in &bindings {
            labels.entry(*action).or_insert_with(|| shortcut.label());
        }
        ShortcutRegistry {
            bindings,
            labels,
            os_reserved,
        }
    }

    /// True when the OS takes this action's chord, so pressing it never
    /// reaches the app. The UI flags these instead of advertising them.
    pub fn is_os_reserved(&self, action: AppAction) -> bool {
        self.find_shortcut(action)
            .is_some_and(|shortcut| self.os_reserved.contains(shortcut))
    }

    pub fn find_shortcut(&self, action: AppAction) -> Option<&Shortcut> {
        self.bindings
            .iter()
            .find(|(_, a)| *a == action)
            .map(|(s, _)| s)
    }

    pub fn match_event(&self, key: &egui::Key, mods: &egui::Modifiers) -> Option<AppAction> {
        self.binding_for(key, mods).map(|(_, action)| action)
    }

    /// The binding `key` with `mods` matches.
    fn binding_for(
        &self,
        key: &egui::Key,
        mods: &egui::Modifiers,
    ) -> Option<(&Shortcut, AppAction)> {
        self.bindings
            .iter()
            .find(|(s, _)| s.matches(key, mods))
            .map(|(s, a)| (s, *a))
    }

    /// Removes the first pressed key whose binding satisfies `wanted`.
    pub fn consume_where(
        &self,
        input: &mut egui::InputState,
        wanted: impl Fn(AppAction) -> bool,
    ) -> Option<AppAction> {
        self.consume_binding(input, |_, action| wanted(action))
    }

    /// Removes the first pressed key of a global action (`is_global`). While
    /// a text box has the keyboard, a chord it acts on itself stays its own:
    /// ⇧⌘Z is redo there, not Zoom pane.
    pub fn consume_global(
        &self,
        input: &mut egui::InputState,
        text_box_has_keyboard: bool,
    ) -> Option<AppAction> {
        self.consume_binding(input, |shortcut, action| {
            action.is_global() && !(text_box_has_keyboard && shortcut.is_text_editing())
        })
    }

    /// Removes the first pressed key whose action satisfies `wanted`, leaving
    /// the chords a text box edits with to the one being typed in.
    pub fn consume_beside_typing(
        &self,
        input: &mut egui::InputState,
        wanted: impl Fn(AppAction) -> bool,
    ) -> Option<AppAction> {
        self.consume_binding(input, |shortcut, action| {
            wanted(action) && !shortcut.is_text_editing()
        })
    }

    /// The shortcut `event` belongs to: the press of its chord, or the
    /// character some chords type too, right behind it. `typing` carries that
    /// from one event to the next; it starts as `None`.
    pub fn chord_of<'a>(
        &'a self,
        event: &egui::Event,
        typing: &mut Option<&'a Shortcut>,
    ) -> Option<&'a Shortcut> {
        let typed_by = typing
            .take()
            .filter(|_| matches!(event, egui::Event::Text(_)));
        let pressed = self.pressed_binding(event).map(|(shortcut, _)| shortcut);
        *typing = pressed.filter(|shortcut| shortcut.types_text());
        typed_by.or(pressed)
    }

    /// Moves every pressed shortcut that would change a text box (delete text,
    /// or type its character) out of `events`, in order, with the text typed
    /// by it.
    pub fn take_text_changing(&self, events: &mut Vec<egui::Event>) -> Vec<egui::Event> {
        let mut typing = None;
        let changes = |event: &mut egui::Event| {
            self.chord_of(event, &mut typing)
                .is_some_and(|shortcut| shortcut.types_text() || shortcut.deletes_text())
        };
        events.extract_if(.., changes).collect()
    }

    /// Removes the first pressed key whose chord and action satisfy `wanted`.
    fn consume_binding(
        &self,
        input: &mut egui::InputState,
        wanted: impl Fn(&Shortcut, AppAction) -> bool,
    ) -> Option<AppAction> {
        let index = input.events.iter().position(|event| {
            self.pressed_binding(event)
                .is_some_and(|(shortcut, action)| wanted(shortcut, action))
        })?;
        let event = input.events.remove(index);
        let (shortcut, action) = self.pressed_binding(&event)?;
        // The character the chord types comes right after it.
        if shortcut.types_text() && matches!(input.events.get(index), Some(egui::Event::Text(_))) {
            input.events.remove(index);
        }
        Some(action)
    }

    /// The binding a key press matches.
    fn pressed_binding(&self, event: &egui::Event) -> Option<(&Shortcut, AppAction)> {
        match event {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => self.binding_for(key, modifiers),
            _ => None,
        }
    }

    pub fn label_for(&self, action: AppAction) -> Option<&str> {
        self.labels.get(&action).map(|s| s.as_str())
    }

    #[expect(clippy::too_many_lines, reason = "restructure: Task 27")]
    pub fn groups(&self) -> Vec<ShortcutGroup> {
        let lookup = |action: AppAction| -> Option<Shortcut> {
            self.bindings
                .iter()
                .find(|(_, a)| *a == action)
                .map(|(s, _)| s.clone())
        };

        let group_defs: &[(&str, &[AppAction])] = &[
            (
                "Panel Navigation",
                &[
                    AppAction::ToggleLeftSidebar,
                    AppAction::ToggleRightSidebar,
                    AppAction::ToggleTabBar,
                    AppAction::FocusTerminal,
                    AppAction::ToggleFullscreen,
                ],
            ),
            (
                "Tab Management",
                &[
                    AppAction::NewTerminalTab,
                    AppAction::NewFile,
                    AppAction::CloseCurrentPane,
                    AppAction::PreviousTab,
                    AppAction::NextTab,
                    AppAction::SwitchToLastSession,
                    AppAction::GoBack,
                    AppAction::GoForward,
                    AppAction::SwitchToTab1,
                    AppAction::SwitchToTab9,
                ],
            ),
            (
                "Pane Splits",
                &[
                    AppAction::SplitHorizontal,
                    AppAction::SplitVertical,
                    AppAction::Unsplit,
                    AppAction::UnsplitAll,
                    AppAction::ZoomPane,
                    AppAction::FocusNextGroup,
                    AppAction::FocusPrevGroup,
                    AppAction::FocusGroupUp,
                    AppAction::FocusGroupDown,
                    AppAction::MoveTabToNextGroup,
                    AppAction::MoveTabToPrevGroup,
                    AppAction::MoveTabToUpGroup,
                    AppAction::MoveTabToDownGroup,
                ],
            ),
            (
                "Workspace",
                &[
                    AppAction::OpenQuickSwitcher,
                    AppAction::OpenSettings,
                    AppAction::NextWorkspace,
                    AppAction::PrevWorkspace,
                ],
            ),
            (
                "Right Panel",
                &[
                    AppAction::RightTabGitDiff,
                    AppAction::ToggleNotes,
                    AppAction::ToggleMarkdownPreview,
                    AppAction::RevealInExplorer,
                ],
            ),
            (
                "Session",
                &[
                    AppAction::DuplicateSession,
                    AppAction::CopySelection,
                    AppAction::ReopenClosedSession,
                ],
            ),
            (
                "Search",
                &[
                    AppAction::FocusSessionSearch,
                    AppAction::RightTabDirectory,
                    AppAction::SearchTerminal,
                    AppAction::SearchAllSessions,
                    AppAction::OpenFileFinder,
                ],
            ),
            (
                "Zoom",
                &[
                    AppAction::ZoomWindowIn,
                    AppAction::ZoomWindowOut,
                    AppAction::ZoomWindowReset,
                ],
            ),
            (
                "Help",
                &[AppAction::ToggleShortcutHelp, AppAction::CommandPalette],
            ),
        ];

        group_defs
            .iter()
            .map(|(name, actions)| ShortcutGroup {
                name,
                entries: actions
                    .iter()
                    .filter_map(|&action| lookup(action).map(|s| (action, s)))
                    .collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: bool = true;
    const OTHER: bool = false;

    /// Every action, so tables can be checked for completeness.
    const ALL_ACTIONS: &[AppAction] = &[
        AppAction::ToggleLeftSidebar,
        AppAction::ToggleRightSidebar,
        AppAction::ToggleTabBar,
        AppAction::FocusTerminal,
        AppAction::NewTerminalTab,
        AppAction::NewFile,
        AppAction::CloseCurrentPane,
        AppAction::SwitchToTab1,
        AppAction::SwitchToTab2,
        AppAction::SwitchToTab3,
        AppAction::SwitchToTab4,
        AppAction::SwitchToTab5,
        AppAction::SwitchToTab6,
        AppAction::SwitchToTab7,
        AppAction::SwitchToTab8,
        AppAction::SwitchToTab9,
        AppAction::PreviousTab,
        AppAction::NextTab,
        AppAction::SwitchToLastSession,
        AppAction::GoBack,
        AppAction::GoForward,
        AppAction::SplitHorizontal,
        AppAction::SplitVertical,
        AppAction::Unsplit,
        AppAction::UnsplitAll,
        AppAction::OpenSettings,
        AppAction::NextWorkspace,
        AppAction::PrevWorkspace,
        AppAction::RightTabDirectory,
        AppAction::RightTabGitDiff,
        AppAction::ToggleNotes,
        AppAction::ToggleMarkdownPreview,
        AppAction::DuplicateSession,
        AppAction::CopySelection,
        AppAction::FocusSessionSearch,
        AppAction::FocusFileSearch,
        AppAction::ToggleShortcutHelp,
        AppAction::OpenQuickSwitcher,
        AppAction::SearchTerminal,
        AppAction::SearchAllSessions,
        AppAction::ZoomPane,
        AppAction::CommandPalette,
        AppAction::OpenFileFinder,
        AppAction::ReopenClosedSession,
        AppAction::FocusNextGroup,
        AppAction::FocusPrevGroup,
        AppAction::FocusGroupUp,
        AppAction::FocusGroupDown,
        AppAction::MoveTabToNextGroup,
        AppAction::MoveTabToPrevGroup,
        AppAction::MoveTabToUpGroup,
        AppAction::MoveTabToDownGroup,
        AppAction::RevealInExplorer,
        AppAction::ToggleFullscreen,
        AppAction::ZoomWindowIn,
        AppAction::ZoomWindowOut,
        AppAction::ZoomWindowReset,
    ];

    /// Actions with a second default chord.
    const BOUND_TWICE_BY_DEFAULT: &[AppAction] = &[AppAction::ZoomWindowIn];

    /// Actions deliberately shipped without a default chord.
    const UNBOUND_BY_DEFAULT: &[AppAction] = &[AppAction::FocusFileSearch, AppAction::UnsplitAll];

    /// Shortcuts macOS reserves by default (Spotlight, app and window
    /// switching, hide, minimize, quit, screenshots, Dock, character viewer,
    /// dictionary lookup and the Help menu search).
    fn macos_system_chords() -> Vec<Shortcut> {
        use egui::Key::*;
        let cmd = Shortcut::primary;
        let shift_cmd = |k| cmd(k).with_shift();
        let opt_cmd = |k| cmd(k).with_alt();
        let ctrl_cmd = |k| cmd(k).with_control();
        vec![
            cmd(Space),
            cmd(Tab),
            cmd(Backtick),
            cmd(H),
            cmd(M),
            cmd(Q),
            opt_cmd(H),
            opt_cmd(D),
            opt_cmd(Escape),
            opt_cmd(Space),
            ctrl_cmd(Space),
            ctrl_cmd(D),
            ctrl_cmd(Q),
            shift_cmd(Num3),
            shift_cmd(Num4),
            shift_cmd(Num5),
            shift_cmd(Num6),
            shift_cmd(Slash),
            shift_cmd(Space),
            shift_cmd(Tab),
            shift_cmd(Q),
        ]
    }

    fn mods_for(shortcut: &Shortcut, is_mac: bool) -> egui::Modifiers {
        let mut mods = egui::Modifiers {
            shift: shortcut.shift,
            alt: shortcut.alt,
            ..Default::default()
        };
        if is_mac {
            mods.mac_cmd = shortcut.ctrl;
            mods.command = shortcut.ctrl;
            mods.ctrl = shortcut.control;
        } else {
            mods.ctrl = shortcut.ctrl || shortcut.control;
            mods.command = mods.ctrl;
        }
        mods
    }

    fn table(is_mac: bool) -> Vec<(Shortcut, AppAction)> {
        if is_mac {
            mac_default_bindings()
        } else {
            standard_default_bindings()
        }
    }

    // ── Default tables ─────────────────────────────────────────────────────

    #[test]
    fn every_action_has_a_default_on_both_platforms() {
        for is_mac in [MAC, OTHER] {
            let bound: Vec<AppAction> = table(is_mac).into_iter().map(|(_, a)| a).collect();
            for action in ALL_ACTIONS {
                if UNBOUND_BY_DEFAULT.contains(action) {
                    continue;
                }
                assert!(bound.contains(action), "{action:?} unbound (mac={is_mac})");
            }
        }
    }

    #[test]
    fn no_two_actions_share_a_chord() {
        for is_mac in [MAC, OTHER] {
            let bindings = table(is_mac);
            for (i, (shortcut, action)) in bindings.iter().enumerate() {
                for (other, other_action) in &bindings[i + 1..] {
                    assert_ne!(
                        shortcut, other,
                        "{action:?} and {other_action:?} share a chord (mac={is_mac})"
                    );
                }
            }
        }
    }

    #[test]
    fn no_action_is_bound_twice() {
        for is_mac in [MAC, OTHER] {
            let bindings = table(is_mac);
            for (i, (_, action)) in bindings.iter().enumerate() {
                if BOUND_TWICE_BY_DEFAULT.contains(action) {
                    continue;
                }
                assert!(
                    !bindings[i + 1..].iter().any(|(_, a)| a == action),
                    "{action:?} bound twice (mac={is_mac})"
                );
            }
        }
    }

    #[test]
    fn mac_defaults_avoid_macos_system_shortcuts() {
        let reserved = macos_system_chords();
        for (shortcut, action) in mac_default_bindings() {
            assert!(
                !reserved.contains(&shortcut),
                "{action:?} uses a macOS system chord {}",
                shortcut.label_on(MAC)
            );
        }
    }

    #[test]
    fn mac_defaults_never_use_plain_control_letters() {
        // Plain Control chords belong to the shell (readline, job control).
        for (shortcut, action) in mac_default_bindings() {
            let control_only = shortcut.control && !shortcut.ctrl;
            let is_letter = key_name(shortcut.key).len() == 1
                && key_name(shortcut.key)
                    .chars()
                    .all(|c| c.is_ascii_alphabetic());
            assert!(!(control_only && is_letter), "{action:?} takes a shell key");
        }
    }

    /// Actions whose Mac key differs from every other platform's, because
    /// macOS owns the standard key (F11 shows the desktop).
    const MAC_DIFFERENT_KEY: &[AppAction] = &[AppAction::ToggleFullscreen];

    #[test]
    fn mac_uses_the_same_key_as_other_platforms() {
        let standard = standard_default_bindings();
        for (mac, action) in mac_default_bindings() {
            if MAC_DIFFERENT_KEY.contains(&action) {
                continue;
            }
            let (other, _) = standard
                .iter()
                .find(|(_, a)| *a == action)
                .expect("same actions on every platform");
            assert_eq!(mac.key, other.key, "{action:?} uses a different key on Mac");
        }
    }

    #[test]
    fn mac_only_swaps_ctrl_for_command_unless_macos_owns_the_chord() {
        let standard = standard_default_bindings();
        let mac = mac_default_bindings();
        assert_eq!(mac.len(), standard.len());
        for ((mac_chord, action), (other, _)) in mac.iter().zip(&standard) {
            if mac_system_override(*action, other).is_none() {
                // `ctrl` is the primary modifier, so equal chords mean
                // Command on the Mac where it is Ctrl elsewhere.
                assert_eq!(mac_chord, other, "{action:?} changed on Mac");
            }
        }
    }

    #[test]
    fn mac_chords_follow_the_shared_keymap() {
        let find = |action| {
            mac_default_bindings()
                .into_iter()
                .find(|(_, a)| *a == action)
                .map(|(s, _)| s.label_on(MAC))
        };
        let cases = [
            (AppAction::NewTerminalTab, "\u{21E7}\u{2318}N"),
            (AppAction::CloseCurrentPane, "\u{21E7}\u{2318}W"),
            (AppAction::SplitHorizontal, "\u{21E7}\u{2318}\\"),
            (AppAction::Unsplit, "\u{2325}\u{21E7}\u{2318}\\"),
            (AppAction::CommandPalette, "\u{21E7}\u{2318}P"),
            (AppAction::OpenFileFinder, "\u{2318}P"),
            (AppAction::SwitchToTab1, "\u{2318}1"),
            (AppAction::ToggleShortcutHelp, "\u{2318}/"),
            (AppAction::OpenSettings, "\u{2318},"),
            (AppAction::ToggleTabBar, "\u{2325}\u{21E7}\u{2318}T"),
            (AppAction::FocusTerminal, "\u{2303}`"),
            (AppAction::OpenQuickSwitcher, "\u{2303}\u{21E7}Space"),
            (AppAction::RevealInExplorer, "\u{2325}\u{2318}R"),
            (AppAction::ToggleFullscreen, "\u{2303}\u{2318}F"),
            (AppAction::ZoomWindowIn, "\u{2318}="),
            (AppAction::ZoomWindowOut, "\u{2318}-"),
            (AppAction::ZoomWindowReset, "\u{2318}0"),
        ];
        for (action, label) in cases {
            assert_eq!(find(action).as_deref(), Some(label), "{action:?}");
        }
    }

    // ── Matching ───────────────────────────────────────────────────────────

    #[test]
    fn every_default_matches_its_own_chord() {
        for is_mac in [MAC, OTHER] {
            for (shortcut, action) in table(is_mac) {
                let mods = mods_for(&shortcut, is_mac);
                assert!(
                    shortcut.matches_on(&shortcut.key, &mods, is_mac),
                    "{action:?} does not match its own chord (mac={is_mac})"
                );
            }
        }
    }

    #[test]
    fn mac_matching_is_exact() {
        let new_tab = Shortcut::primary(egui::Key::T);
        let cmd = mods_for(&new_tab, MAC);
        let ctrl = egui::Modifiers::CTRL;
        let cmd_ctrl = egui::Modifiers { ctrl: true, ..cmd };
        assert!(new_tab.matches_on(&egui::Key::T, &cmd, MAC));
        assert!(!new_tab.matches_on(&egui::Key::T, &ctrl, MAC));
        assert!(!new_tab.matches_on(&egui::Key::T, &cmd_ctrl, MAC));
    }

    #[test]
    fn mac_control_command_needs_both() {
        let full = Shortcut::primary(egui::Key::F).with_control();
        let both = mods_for(&full, MAC);
        let cmd_only = mods_for(&Shortcut::primary(egui::Key::F), MAC);
        assert!(full.matches_on(&egui::Key::F, &both, MAC));
        assert!(!full.matches_on(&egui::Key::F, &cmd_only, MAC));
    }

    #[test]
    fn other_platforms_match_ctrl_and_ignore_super() {
        let finder = Shortcut::primary(egui::Key::P);
        let ctrl = mods_for(&finder, OTHER);
        let with_super = egui::Modifiers {
            mac_cmd: true,
            ..ctrl
        };
        assert!(finder.matches_on(&egui::Key::P, &ctrl, OTHER));
        assert!(!finder.matches_on(&egui::Key::P, &with_super, OTHER));
    }

    #[test]
    fn shifted_symbols_match_their_base_key() {
        let help = Shortcut::primary(egui::Key::Slash).with_shift();
        let split = Shortcut::primary(egui::Key::Backslash).with_shift();
        for is_mac in [MAC, OTHER] {
            let mods = mods_for(&help, is_mac);
            assert!(help.matches_on(&egui::Key::Questionmark, &mods, is_mac));
            assert!(split.matches_on(&egui::Key::Pipe, &mods, is_mac));
        }
    }

    // ── Labels ─────────────────────────────────────────────────────────────

    #[test]
    fn mac_labels_use_apple_order_and_symbols() {
        let all = Shortcut::primary(egui::Key::ArrowLeft)
            .with_shift()
            .with_alt()
            .with_control();
        assert_eq!(
            all.label_on(MAC),
            "\u{2303}\u{2325}\u{21E7}\u{2318}\u{2190}"
        );
        assert_eq!(
            Shortcut::primary(egui::Key::Enter)
                .with_shift()
                .label_on(MAC),
            "\u{21E7}\u{2318}\u{23CE}"
        );
    }

    #[test]
    fn standard_labels_spell_out_modifiers() {
        let split = Shortcut::primary(egui::Key::Backslash).with_shift();
        assert_eq!(split.label_on(OTHER), "Ctrl+Shift+\\");
        let reveal = Shortcut::key(egui::Key::R).with_shift().with_alt();
        assert_eq!(reveal.label_on(OTHER), "Alt+Shift+R");
        assert_eq!(Shortcut::key(egui::Key::F11).label_on(OTHER), "F11");
    }

    // ── Registry ───────────────────────────────────────────────────────────

    fn registry() -> ShortcutRegistry {
        ShortcutRegistry::with_bindings(default_bindings(), Vec::new())
    }

    fn key_event(shortcut: &Shortcut, pressed: bool) -> egui::Event {
        egui::Event::Key {
            key: shortcut.key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: mods_for(shortcut, IS_MAC),
        }
    }

    fn chord_of(action: AppAction) -> Shortcut {
        registry().find_shortcut(action).cloned().expect("bound")
    }

    #[test]
    fn consume_removes_only_the_matching_event() {
        let quick = chord_of(AppAction::OpenQuickSwitcher);
        let mut input = egui::InputState::default();
        input.events.push(egui::Event::Text("x".into()));
        input.events.push(key_event(&quick, true));
        let action = registry().consume_where(&mut input, AppAction::is_global);
        assert_eq!(action, Some(AppAction::OpenQuickSwitcher));
        assert_eq!(input.events, vec![egui::Event::Text("x".into())]);
    }

    #[test]
    fn consume_ignores_key_release() {
        let quick = chord_of(AppAction::OpenQuickSwitcher);
        let mut input = egui::InputState::default();
        input.events.push(key_event(&quick, false));
        assert_eq!(
            registry().consume_where(&mut input, AppAction::is_global),
            None
        );
        assert_eq!(input.events.len(), 1);
    }

    #[test]
    fn consume_skips_actions_the_caller_does_not_want() {
        let sidebar = chord_of(AppAction::ToggleLeftSidebar);
        let mut input = egui::InputState::default();
        input.events.push(key_event(&sidebar, true));
        assert_eq!(
            registry().consume_where(&mut input, AppAction::is_global),
            None
        );
        assert_eq!(input.events.len(), 1);
    }

    #[test]
    fn a_text_box_keeps_the_chords_it_edits_with() {
        // ⇧⌘Z / Ctrl+Shift+Z: Zoom pane, but redo in a text box.
        let zoom_pane = chord_of(AppAction::ZoomPane);
        assert!(zoom_pane.is_text_editing());
        for (text_box, want) in [(false, Some(AppAction::ZoomPane)), (true, None)] {
            let mut input = egui::InputState::default();
            input.events.push(key_event(&zoom_pane, true));
            assert_eq!(registry().consume_global(&mut input, text_box), want);
            assert_eq!(input.events.is_empty(), want.is_some(), "left for the box");
        }
    }

    #[test]
    fn every_global_chord_works_in_a_text_box_unless_the_box_edits_with_it() {
        for (shortcut, action) in default_bindings() {
            if !action.is_global() {
                continue;
            }
            let mut input = egui::InputState::default();
            input.events.push(key_event(&shortcut, true));
            let taken = registry().consume_global(&mut input, true);
            if shortcut.is_text_editing() {
                assert_eq!(taken, None, "{action:?} takes a text box's key");
            } else {
                assert_eq!(taken, Some(action), "{action:?} from a text box");
            }
        }
    }

    #[test]
    fn a_shown_chord_is_an_actions_first() {
        let reg = registry();
        assert_eq!(
            reg.label_for(AppAction::ZoomWindowIn),
            Some(Shortcut::primary(egui::Key::Equals).label().as_str())
        );
        assert_eq!(
            reg.find_shortcut(AppAction::ZoomWindowIn),
            Some(&Shortcut::primary(egui::Key::Equals))
        );
    }

    #[test]
    fn a_keybindings_file_gets_the_defaults_it_does_not_bind() {
        use egui::Key::*;
        let defaults = vec![
            (Shortcut::primary(N), AppAction::NewTerminalTab),
            (Shortcut::primary(Equals), AppAction::ZoomWindowIn),
            (
                Shortcut::primary(Equals).with_shift(),
                AppAction::ZoomWindowIn,
            ),
            (Shortcut::primary(Minus), AppAction::ZoomWindowOut),
            (Shortcut::primary(Num0), AppAction::ZoomWindowReset),
        ];
        let file = vec![
            // Rebound: its default is not added back.
            (Shortcut::primary(T), AppAction::NewTerminalTab),
            // Uses Zoom out's default chord for something else.
            (Shortcut::primary(Minus), AppAction::SplitVertical),
        ];
        let merged = with_missing_defaults(file.clone(), defaults.clone());
        let mut want = file;
        want.extend([
            defaults[1].clone(),
            defaults[2].clone(),
            defaults[4].clone(),
        ]);
        assert_eq!(merged, want);
        assert_eq!(
            with_missing_defaults(Vec::new(), defaults.clone()),
            defaults
        );
    }

    #[test]
    fn os_reserved_actions_are_reported() {
        let quick = chord_of(AppAction::OpenQuickSwitcher);
        let reg = ShortcutRegistry::with_bindings(default_bindings(), vec![quick]);
        assert!(reg.is_os_reserved(AppAction::OpenQuickSwitcher));
        assert!(!reg.is_os_reserved(AppAction::NewTerminalTab));
        assert!(!registry().is_os_reserved(AppAction::OpenQuickSwitcher));
    }

    #[test]
    fn labels_cover_every_bound_action() {
        let reg = registry();
        for (_, action) in default_bindings() {
            assert!(
                reg.label_for(action).is_some(),
                "missing label for {action:?}"
            );
        }
    }

    #[test]
    fn help_groups_show_bound_actions() {
        let total: usize = registry().groups().iter().map(|g| g.entries.len()).sum();
        assert!(total >= 15, "expected at least 15 entries in help groups");
    }

    #[test]
    fn action_names_round_trip() {
        for action in ALL_ACTIONS {
            assert_eq!(AppAction::from_name(action.name()), Some(*action));
        }
    }

    #[test]
    fn only_shortcuts_a_text_box_deletes_on_are_taken() {
        let registry = ShortcutRegistry::for_tests(standard_default_bindings());
        // The modifier `Shortcut::primary` stands for on this system.
        let primary = egui::Modifiers {
            ctrl: !IS_MAC,
            mac_cmd: IS_MAC,
            command: true,
            ..Default::default()
        };
        let press = |key, modifiers, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        let with_shift = primary | egui::Modifiers::SHIFT;
        let close = press(egui::Key::W, with_shift, true);
        let duplicate = press(egui::Key::K, with_shift, true);
        let kept = vec![
            press(egui::Key::W, with_shift, false),
            press(egui::Key::W, primary, true),
            press(egui::Key::Backslash, with_shift, true),
            egui::Event::Text("w".into()),
        ];
        let mut events = kept.clone();
        events.insert(1, close.clone());
        events.push(duplicate.clone());
        assert_eq!(
            registry.take_text_changing(&mut events),
            vec![close, duplicate]
        );
        assert_eq!(events, kept);
    }

    #[test]
    fn a_chord_that_types_its_letter_takes_the_letter_with_it() {
        let registry = ShortcutRegistry::for_tests(standard_default_bindings());
        let chord = egui::Event::Key {
            key: egui::Key::R,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::ALT | egui::Modifiers::SHIFT,
        };
        let text = |typed: &str| egui::Event::Text(typed.to_owned());
        let mut events = vec![text("a"), chord.clone(), text("R"), text("b")];
        let held = registry.take_text_changing(&mut events);
        assert_eq!(held, vec![chord, text("R")]);
        assert_eq!(events, vec![text("a"), text("b")]);

        // Given back, the shortcut runs and its letter goes nowhere.
        events.extend(held);
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        crate::egui_test_frames::run_pass(&ctx, input, |ctx| {
            ctx.input_mut(|i| {
                let action = registry.consume_beside_typing(i, |_| true);
                assert_eq!(action, Some(AppAction::RevealInExplorer));
                assert_eq!(i.events, vec![text("a"), text("b")]);
            });
        });
    }

    #[test]
    fn shortcuts_that_delete_text() {
        use egui::Key::*;
        for shortcut in [
            Shortcut::primary(U),
            Shortcut::key(H).with_control(),
            Shortcut::key(Backspace).with_alt(),
            Shortcut::primary(Delete),
        ] {
            assert!(shortcut.deletes_text(), "{}", shortcut.label());
        }
        for shortcut in [
            Shortcut::key(Backspace),
            Shortcut::key(W).with_alt(),
            Shortcut::primary(D).with_shift(),
        ] {
            assert!(!shortcut.deletes_text(), "{}", shortcut.label());
        }
    }

    #[test]
    fn layout_chords_never_take_a_text_editing_key() {
        // Editors keep these for typing; a layout shortcut on one of them
        // would break copy, paste, undo or cursor movement in a file.
        use egui::Key::*;
        let mut editing = TEXT_EDITING_PRIMARY_KEYS.to_vec();
        editing.extend([ArrowLeft, ArrowRight, ArrowUp, ArrowDown]);
        for bindings in [standard_default_bindings(), mac_default_bindings()] {
            for (shortcut, action) in bindings {
                if action.arranges_layout() {
                    assert!(
                        !editing.contains(&shortcut.key),
                        "{action:?} uses a text editing key"
                    );
                    assert!(
                        shortcut.ctrl || shortcut.control,
                        "{action:?} has no Command/Ctrl/Control"
                    );
                }
            }
        }
    }

    #[test]
    fn last_session_defaults_to_control_tab_everywhere() {
        let chord = Shortcut::key(egui::Key::Tab).with_control();
        for bindings in [standard_default_bindings(), mac_default_bindings()] {
            assert!(bindings.contains(&(chord.clone(), AppAction::SwitchToLastSession)));
        }
    }

    #[test]
    fn last_session_id_roundtrips() {
        let action = AppAction::SwitchToLastSession;
        assert_eq!(action.name(), "switch_to_last_session");
        assert_eq!(AppAction::from_name("switch_to_last_session"), Some(action));
        assert_eq!(action.description(), "Switch to last session");
    }

    #[test]
    fn go_back_and_forward_chords() {
        use egui::Key::{CloseBracket, OpenBracket};
        let standard = standard_default_bindings();
        assert!(standard.contains(&(Shortcut::primary(OpenBracket).with_alt(), AppAction::GoBack)));
        assert!(standard.contains(&(
            Shortcut::primary(CloseBracket).with_alt(),
            AppAction::GoForward
        )));
        let mac = mac_default_bindings();
        assert!(mac.contains(&(Shortcut::primary(OpenBracket), AppAction::GoBack)));
        assert!(mac.contains(&(Shortcut::primary(CloseBracket), AppAction::GoForward)));
        for bindings in [&standard, &mac] {
            assert!(bindings.contains(&(
                Shortcut::primary(OpenBracket).with_shift(),
                AppAction::PreviousTab
            )));
        }
    }

    /// Ctrl+[ is Escape in a terminal (vi, readline): never a shortcut.
    #[test]
    fn control_bracket_stays_the_terminals() {
        let control_bracket = Shortcut::key(egui::Key::OpenBracket).with_control();
        let standard_ctrl = Shortcut::primary(egui::Key::OpenBracket);
        assert!(!standard_default_bindings()
            .iter()
            .any(|(s, _)| *s == standard_ctrl));
        assert!(!mac_default_bindings()
            .iter()
            .any(|(s, _)| *s == control_bracket));
    }

    #[test]
    fn go_back_ids_roundtrip() {
        for (action, name, description) in [
            (AppAction::GoBack, "go_back", "Go back"),
            (AppAction::GoForward, "go_forward", "Go forward"),
        ] {
            assert_eq!(action.name(), name);
            assert_eq!(AppAction::from_name(name), Some(action));
            assert_eq!(action.description(), description);
            assert!(action.arranges_layout(), "works from a file editor too");
        }
    }

    #[test]
    fn command_bracket_is_not_os_reserved_on_mac() {
        for key in [egui::Key::OpenBracket, egui::Key::CloseBracket] {
            assert!(!macos_system_chords().contains(&Shortcut::primary(key)));
        }
    }

    #[test]
    fn control_tab_is_not_os_reserved_on_mac() {
        let chord = Shortcut::key(egui::Key::Tab).with_control();
        assert!(!macos_system_chords().contains(&chord));
    }

    #[test]
    fn tab_index() {
        assert_eq!(AppAction::SwitchToTab1.tab_index(), Some(0));
        assert_eq!(AppAction::SwitchToTab9.tab_index(), Some(8));
        assert_eq!(AppAction::NewTerminalTab.tab_index(), None);
    }

    #[test]
    fn each_numbered_tab_action_has_its_own_index() {
        for (i, action) in NUMBERED_TAB_ACTIONS.iter().enumerate() {
            assert_eq!(action.tab_index(), Some(i));
        }
    }

    #[test]
    fn every_action_is_described_in_its_own_words() {
        let mut seen = std::collections::HashSet::new();
        for action in ALL_ACTIONS {
            let words = action.description();
            assert!(!words.is_empty(), "{action:?}");
            assert!(seen.insert(words), "{action:?} repeats \"{words}\"");
        }
    }

    /// The keys a binding can't name.
    const UNNAMED: &str = "\
        Copy Cut Paste Colon Plus OpenCurlyBracket CloseCurlyBracket Pipe  \
        Questionmark Exclamationmark Quote F13 F14 F15 F16 F17 F18 F19 F20 F21 F22  \
        F23 F24 F25 F26 F27 F28 F29 F30 F31 F32 F33 F34 F35 BrowserBack  \
        BrowserForward BrowserRefresh BrowserSearch BrowserHome BrowserFavorites  \
        BrowserStop MediaPlayPause MediaTrackNext MediaTrackPrevious MediaStop  \
        AudioVolumeMute AudioVolumeDown AudioVolumeUp LaunchMail LaunchApp1  \
        LaunchApp2 ShiftLeft ShiftRight ControlLeft ControlRight AltLeft AltRight  \
        SuperLeft SuperRight IntlBackslash CapsLock NumLock ScrollLock PrintScreen  \
        Pause Menu Fn Eject Help Power Sleep Clear";

    #[test]
    fn every_key_name_reads_back_as_its_key() {
        let mut unnamed = Vec::new();
        for &key in egui::Key::ALL {
            let name = key_name(key);
            if name != "?" {
                assert_eq!(key_from_name(name), Some(key), "{name}");
            } else {
                unnamed.push(format!("{key:?}"));
            }
        }
        let expected: Vec<&str> = UNNAMED.split_whitespace().collect();
        assert_eq!(unnamed, expected, "keys that can't be bound");
    }

    #[test]
    fn an_action_works_while_writing_under_one_rule_only() {
        for action in ALL_ACTIONS {
            let rules = [
                action.arranges_layout(),
                action.is_global(),
                action.works_while_writing(),
            ];
            let held = rules.iter().filter(|rule| **rule).count();
            let copies = *action == AppAction::CopySelection;
            assert_eq!(held, usize::from(!copies), "{action:?}: {rules:?}");
        }
    }
}
