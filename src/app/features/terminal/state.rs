//! What the terminals keep. Each window has a `TerminalWindow` of its own,
//! swapped with it; the rest is shared by all of them.

use std::collections::HashMap;

use super::input::ime::TerminalIme;
use super::input::mouse_reports::MouseReports;
use super::input::selection::{Clicks, SelectionState};
use super::links::TerminalLinks;
use crate::app::held_keys::HeldKeys;
use crate::app::App;
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::search::SearchState;

/// What a window's terminals keep to themselves.
pub(in crate::app) struct TerminalWindow {
    /// The terminal last told that it has the keyboard (`?1004h`).
    pub last_focused_sid: Option<u32>,
    /// Where this frame drew the terminal under the pointer, else the focused
    /// one.
    pub geo: Option<TerminalGeometry>,
    /// As the window's own pointer holds the buttons.
    pub mouse_reports: MouseReports,
    /// As the window's own terminal has the keyboard.
    pub ime: TerminalIme,
    /// The find bar over a terminal.
    pub search: SearchState,
}

impl TerminalWindow {
    pub(in crate::app) fn new() -> Self {
        Self {
            last_focused_sid: None,
            geo: None,
            mouse_reports: MouseReports::default(),
            ime: TerminalIme::default(),
            search: SearchState::new(),
        }
    }
}

pub(in crate::app) struct TerminalState {
    pub window: TerminalWindow,
    pub selection: SelectionState,
    /// Presses on one cell in a row: a word, then a line.
    pub clicks: Clicks,
    /// The part of a line each terminal was scrolled that is still to come.
    pub wheel_left_over: HashMap<u32, f32>,
    /// Where this frame drew each terminal of this window (`drawn_terminal`).
    pub drawn: Vec<TerminalGeometry>,
    pub links: TerminalLinks,
    /// Where the right-click menu was opened.
    pub menu_pos: Option<egui::Pos2>,
    /// Keys `raw_input_hook` kept from egui: the navigation keys, which the
    /// terminal still gets, or Ctrl+Tab held back from a text box.
    pub held_keys: HeldKeys,
}

impl TerminalState {
    pub(in crate::app) fn new() -> Self {
        Self {
            window: TerminalWindow::new(),
            selection: SelectionState::default(),
            clicks: Clicks::new(crate::clock::now()),
            wheel_left_over: HashMap::new(),
            drawn: Vec::new(),
            links: TerminalLinks::default(),
            menu_pos: None,
            held_keys: HeldKeys::default(),
        }
    }
}

impl TerminalState {
    /// The terminal the pointer's events are for: the one under it, else the
    /// focused one.
    pub(in crate::app) fn pointed_at(&self, focused: Option<u32>) -> Option<u32> {
        self.window
            .geo
            .as_ref()
            .and_then(|geo| geo.session_id)
            .or(focused)
    }

    /// Whether the pointer is at or dragging that terminal's scrollbar.
    pub(in crate::app) fn scrollbar_in_use(&self) -> bool {
        self.window
            .geo
            .as_ref()
            .is_some_and(|geo| geo.scrollbar_hovered || geo.scrollbar_drag_offset.is_some())
    }
}

impl App {
    /// Where this window drew terminal `sid` this frame.
    pub(in crate::app) fn drawn_terminal(&self, sid: u32) -> Option<&TerminalGeometry> {
        self.terminal
            .drawn
            .iter()
            .find(|geo| geo.session_id == Some(sid))
    }
}
