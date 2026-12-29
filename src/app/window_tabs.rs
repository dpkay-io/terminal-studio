//! Tabs and the windows they are in: which window shows a tab, bringing that
//! one forward, and moving tabs when a window opens, closes or takes one
//! dropped on it. The splits themselves: `window_splits.rs`.

use super::multi_window::{PendingWindowFocus, WindowView};
use super::pane::PaneContent;
use super::window_splits::TabsAt;
use super::App;
use crate::workspace::WindowId;

impl App {
    /// Learns which tabs the other windows hold, with the main window's
    /// splits in place.
    pub(super) fn learn_tabs_elsewhere(&mut self) {
        let others = self
            .extra_windows
            .iter()
            .map(|w| (Some(&w.id), &w.view.splits));
        self.pane_state.learn_tabs_elsewhere(others);
    }

    /// The same from extra window `idx`, whose splits are in place while
    /// `main` holds the main window's.
    pub(super) fn learn_tabs_elsewhere_from(&mut self, idx: usize, main: &WindowView) {
        let others = self
            .extra_windows
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != idx)
            .map(|(_, w)| (Some(&w.id), &w.view.splits));
        let others = std::iter::once((None, &main.splits)).chain(others);
        self.pane_state.learn_tabs_elsewhere(others);
        self.pane_state.leave_rest_to_main();
    }

    /// Whether `pane` is in this window and shown by its list's filters.
    pub(super) fn tab_shown_here(&self, pane: &super::pane::PaneEntry) -> bool {
        !self.pane_state.is_elsewhere(pane.id) && self.pane_passes_tab_filter(pane)
    }

    /// Between two windows' frames, with the main window's view in place: a
    /// tab is in the window that took it last and in no other, a window just
    /// opened gets the tabs of its workspace, and new tabs are in a split.
    pub(super) fn settle_windows(&mut self) {
        self.pane_state.adopt_new_tabs();
        // The main window's, before another one's view is in place.
        self.note_split_change();
        let taken = self.pane_state.tabs_taken();
        self.take_tabs_from_windows(&taken, None);
        for idx in 0..self.extra_windows.len() {
            if std::mem::take(&mut self.extra_windows[idx].wants_tabs) {
                self.move_workspace_tabs_to(idx);
            }
        }
        self.learn_tabs_elsewhere();
        self.forget_deleted_workspaces();
        self.repair_focus();
    }

    /// No window stays on a workspace that was deleted, from whichever window
    /// that was: a workspace made later may get its id.
    fn forget_deleted_workspaces(&mut self) {
        let store = &self.workspace_store;
        let forget = |active: &mut Option<u64>, filter: &mut Option<Option<u64>>| {
            let gone = |id: u64| store.find(id).is_none();
            if active.is_some_and(gone) {
                *active = None;
            }
            if filter.flatten().is_some_and(gone) {
                *filter = None;
            }
        };
        forget(&mut self.active_group, &mut self.session_workspace_filter);
        for window in &mut self.extra_windows {
            let view = &mut window.view;
            forget(&mut view.active_group, &mut view.session_workspace_filter);
        }
    }

    /// Lets the session list's filters show `pane_id`, a tab just asked for:
    /// a filter that hides it would put another tab back in front. Beside
    /// other splits all workspaces are shown, or those would go blank. A tab
    /// of another window is not for this one's list.
    pub(super) fn let_filters_show(&mut self, pane_id: u32) {
        if self.pane_state.is_elsewhere(pane_id) {
            return;
        }
        let Some(pane) = self.pane_state.find(pane_id) else {
            return;
        };
        let group = Self::pane_group(&self.session_state.sessions, &self.workspace_store, pane);
        let labelled = |label| pane.labels.contains(&label);
        let label_hides = self.session_label_filter.is_some_and(|l| !labelled(l));
        if self.session_workspace_filter.is_some_and(|f| f != group) {
            let alone = self.pane_state.groups.len() <= 1;
            self.session_workspace_filter = alone.then_some(group);
        }
        if label_hides {
            self.session_label_filter = None;
        }
    }

    /// The window that shows workspace `group`: of those with a tab of it,
    /// its own, else this one, the main one or any; without a tab its own,
    /// else the main one.
    pub(super) fn window_of_workspace(&self, group: Option<u64>) -> Option<WindowId> {
        let own = self
            .extra_windows
            .iter()
            .find(|w| Some(w.workspace_id) == group)
            .map(|w| &w.id);
        if own.is_some() && self.tab_in_window(own, group).is_some() {
            return own.cloned();
        }
        let (sessions, store) = (&self.session_state.sessions, &self.workspace_store);
        let panes = self.pane_state.panes.iter();
        let tabs = panes
            .filter(|p| Self::pane_group(sessions, store, p) == group)
            .map(|p| p.id);
        match self.pane_state.where_tabs_are(tabs) {
            Some(TabsAt::Here) => self.current_window_id.clone(),
            Some(TabsAt::Window(window)) => window.cloned(),
            None => own.cloned(),
        }
    }

    /// Takes `gone` out of every extra window but `keep`.
    pub(super) fn take_tabs_from_windows(&mut self, gone: &[u32], keep: Option<usize>) {
        if gone.is_empty() {
            return;
        }
        for (idx, window) in self.extra_windows.iter_mut().enumerate() {
            if Some(idx) != keep {
                self.pane_state
                    .take_tabs_from(&mut window.view.splits, gone);
            }
        }
    }

    /// Moves the tabs of window `idx`'s workspace into it, the one used last
    /// in front.
    fn move_workspace_tabs_to(&mut self, idx: usize) {
        let workspace = Some(self.extra_windows[idx].workspace_id);
        let (sessions, store) = (&self.session_state.sessions, &self.workspace_store);
        let panes = self.pane_state.panes.iter();
        let tabs: Vec<u32> = panes
            .filter(|p| Self::pane_group(sessions, store, p) == workspace)
            .map(|p| p.id)
            .collect();
        for &pane_id in &tabs {
            self.pane_state.detach_pane_from_group(pane_id);
        }
        self.take_tabs_from_windows(&tabs, None);
        let front = self.pane_state.most_recent_of(&tabs, &[]);
        self.with_window_view(idx, |app| {
            for &pane_id in &tabs {
                app.pane_state.join_focused_split(pane_id);
            }
            if let Some(pane_id) = front {
                app.focus_tab(pane_id);
            }
        });
    }

    /// Takes every tab of the window of workspace `ws_id`, if it has one,
    /// into this window.
    fn take_tabs_of_window(&mut self, ws_id: u64) {
        let mut windows = self.extra_windows.iter_mut();
        let Some(window) = windows.find(|w| w.workspace_id == ws_id) else {
            return;
        };
        let id = Some(window.id.clone());
        window.view.splits = Default::default();
        self.pane_state.elsewhere.retain(|_, window| *window != id);
        self.pane_state.adopt_new_tabs();
    }

    /// Shows workspace `ws_id` in this window, with every tab it has and
    /// those of its own window, which closes.
    pub(super) fn open_workspace_here(&mut self, ws_id: u64) {
        self.take_tabs_of_window(ws_id);
        self.close_extra_window_for_workspace(ws_id);
        let group = Some(ws_id);
        let (sessions, store) = (&self.session_state.sessions, &self.workspace_store);
        let tabs: Vec<u32> = self
            .pane_state
            .panes
            .iter()
            .filter(|p| self.pane_state.is_elsewhere(p.id))
            .filter(|p| Self::pane_group(sessions, store, p) == group)
            .map(|p| p.id)
            .collect();
        for pane_id in tabs {
            // The window it was in lets go of it once this frame is over.
            self.pane_state.join_focused_split(pane_id);
        }
        let (cols, rows) = self.new_tab_size();
        self.switch_group(group, cols, rows);
    }

    /// Focuses a tab of this window when the focused one is no longer in it.
    pub(super) fn repair_focus(&mut self) {
        match self.pane_state.focus_to_repair() {
            Ok(()) => {}
            Err(Some(pane_id)) => {
                self.focus_tab(pane_id);
                self.sync_active_group_from_pane(pane_id);
            }
            Err(None) => {
                self.pane_state.active_pane_id = None;
                self.session_state.active_id = None;
                // There is nothing left to find in.
                self.close_find();
                if self.workspace_has_other_window(self.active_group) {
                    self.active_group = None;
                }
            }
        }
    }

    fn workspace_has_other_window(&self, group: Option<u64>) -> bool {
        self.extra_windows.iter().any(|w| {
            Some(w.workspace_id) == group && self.current_window_id.as_ref() != Some(&w.id)
        })
    }

    /// Whether `pane_id` is in another window; that one then comes forward
    /// with the tab focused, once this frame is over.
    pub(super) fn focus_in_its_window(&mut self, pane_id: u32) -> bool {
        let Some(window) = self.pane_state.other_window_of(pane_id) else {
            return false;
        };
        let window = window.cloned();
        let group = self
            .pane_state
            .find(pane_id)
            .and_then(|p| Self::pane_group(&self.session_state.sessions, &self.workspace_store, p));
        self.pending_window_focus = Some(PendingWindowFocus {
            window,
            pane_id: Some(pane_id),
            group,
        });
        true
    }

    /// Brings the window a click or a shortcut asked for forward
    /// (`pending_window_focus`), with the main window's view in place.
    pub(super) fn focus_asked_window(&mut self, ctx: &egui::Context) {
        let Some(mut request) = self.pending_window_focus.take() else {
            return;
        };
        // It is closing: its tabs will be in the main window from the next
        // frame on.
        let is_closing =
            |w: &super::ExtraWindow| w.close_requested && Some(&w.id) == request.window.as_ref();
        if self.extra_windows.iter().any(is_closing) {
            self.pending_window_focus = Some(request);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            return;
        }
        let is_open = |id: &WindowId| self.extra_windows.iter().any(|w| w.id == *id);
        request.window = request.window.filter(is_open);
        let Some(window) = &request.window else {
            self.show_in_window(&request);
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
            return;
        };
        let Some(idx) = self.extra_windows.iter().position(|w| w.id == *window) else {
            return;
        };
        self.with_window_view(idx, |app| app.show_in_window(&request));
        let viewport = self.extra_windows[idx].viewport_id;
        ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
    }

    /// Focuses what `request` asks for, in the window it names.
    fn show_in_window(&mut self, request: &PendingWindowFocus) {
        let tab = request.pane_id.filter(|&pane_id| {
            self.pane_state.find(pane_id).is_some() && !self.pane_state.is_elsewhere(pane_id)
        });
        match tab {
            Some(pane_id) => {
                self.active_group = request.group;
                self.let_filters_show(pane_id);
                self.activate_pane(pane_id);
                self.last_pane_per_group.insert(request.group, pane_id);
            }
            // The workspace has no tab there yet: it gets one, in the main
            // window. A window of its own opens empty and stays so.
            None if request.window.is_none() && request.pane_id.is_none() => {
                let (cols, rows) = self.new_tab_size();
                self.switch_group(request.group, cols, rows);
            }
            None => {}
        }
    }

    /// A tab of workspace `group` in `window`: the one focused there, else
    /// the one used last.
    pub(super) fn tab_in_window(
        &self,
        window: Option<&WindowId>,
        group: Option<u64>,
    ) -> Option<u32> {
        let (sessions, store) = (&self.session_state.sessions, &self.workspace_store);
        let panes = self.pane_state.panes.iter();
        let tabs: Vec<u32> = panes
            .filter(|p| self.pane_state.other_window_of(p.id) == Some(window))
            .filter(|p| Self::pane_group(sessions, store, p) == group)
            .map(|p| p.id)
            .collect();
        window
            .and_then(|id| self.extra_windows.iter().find(|w| w.id == *id))
            .and_then(|w| w.view.active_pane_id)
            .filter(|focused| tabs.contains(focused))
            .or_else(|| self.pane_state.most_recent_of(&tabs, &[]))
    }

    /// The size a new terminal starts at, before it is first drawn.
    pub(super) fn new_tab_size(&self) -> (u16, u16) {
        const BEFORE_ANY_TAB: (u16, u16) = (80, 24);
        self.pane_state
            .panes
            .first()
            .map_or(BEFORE_ANY_TAB, |p| p.last_size)
    }

    /// Focuses `pane_id`, a tab of this window, without counting it as used.
    pub(super) fn focus_tab(&mut self, pane_id: u32) {
        self.times_tab_asked_for += 1;
        self.pane_state.active_pane_id = Some(pane_id);
        if let Some(group_id) = self.pane_state.group_of(pane_id) {
            self.pane_state.focused_group_id = group_id;
            if let Some(group) = self.pane_state.groups.get_mut(&group_id) {
                group.activate(pane_id);
            }
        }
        let reveal = match self.pane_state.find(pane_id).map(|p| &p.content) {
            Some(PaneContent::Terminal(session_id)) => {
                self.session_state.active_id = Some(*session_id);
                self.update_is_active_flags();
                None
            }
            // Nothing to reveal for an untitled buffer: it has no file yet.
            Some(PaneContent::FileEditor(editor)) if editor.untitled => None,
            Some(PaneContent::FileEditor(editor)) => Some(editor.path.clone()),
            Some(PaneContent::FileDiff(diff)) => Some(diff.path.clone()),
            Some(PaneContent::ConflictResolver(resolver)) => Some(resolver.path.clone()),
            _ => None,
        };
        if reveal.is_some() {
            self.next_frame.reveal_file = reveal;
        }
    }
}
