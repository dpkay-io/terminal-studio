//! Each window's own splits and the tabs in them.
//!
//! The list of tabs is the app's; which splits there are, and which tabs
//! each holds, is a window's own. A tab is in one window at a time.
//! [`PaneState`] holds the splits of the window being drawn; the others keep
//! theirs in their `WindowView` (`App::swap_view`).

use std::collections::{HashMap, HashSet};

use super::pane_state::PaneState;
use super::persistence::{RestoredPaneIds, SavedEditorGroup, SavedGroupLayout};
use crate::editor_group::{EditorGroup, GroupId, GroupNode};
use crate::workspace::WindowId;

/// The id a layout without any split names.
const NO_GROUP: GroupId = 0;

/// A window's splits while it is not the one being drawn.
pub(super) struct WindowSplits {
    pub(super) groups: HashMap<GroupId, EditorGroup>,
    pub(super) group_layout: GroupNode,
    pub(super) focused_group_id: GroupId,
    pub(super) zoomed_group_id: Option<GroupId>,
}

impl Default for WindowSplits {
    fn default() -> Self {
        Self {
            groups: HashMap::new(),
            group_layout: GroupNode::Leaf { group_id: NO_GROUP },
            focused_group_id: NO_GROUP,
            zoomed_group_id: None,
        }
    }
}

/// Where some tabs are, from the window being drawn.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum TabsAt<'a> {
    Here,
    /// `None` is the main window.
    Window(Option<&'a WindowId>),
}

impl WindowSplits {
    /// The splits of a saved layout, with the tabs that came back. A tab in
    /// `taken` is in a window already and left out; the others join it.
    pub(super) fn restored(
        saved: &SavedGroupLayout,
        pane_ids: &RestoredPaneIds,
        taken: &mut HashSet<u32>,
    ) -> Self {
        let mut groups = HashMap::new();
        for group in &saved.groups {
            let mut tabs = pane_ids.ids_at(&group.pane_indices);
            tabs.retain(|&pane_id| taken.insert(pane_id));
            let Some(&first) = tabs.first() else {
                continue;
            };
            let front = group
                .active_pane_index
                .and_then(|index| pane_ids.get(index))
                .filter(|front| tabs.contains(front))
                .unwrap_or(first);
            let restored = EditorGroup {
                id: group.id,
                pane_ids: tabs,
                active_pane_id: Some(front),
                info_bar: group.info_bar,
            };
            groups.insert(group.id, restored);
        }
        Self {
            groups,
            group_layout: saved.layout.clone(),
            focused_group_id: saved.focused_group_id,
            zoomed_group_id: None,
        }
    }

    fn holds(&self, pane_id: u32) -> bool {
        self.groups.values().any(|g| g.contains(pane_id))
    }

    fn tabs(&self) -> impl Iterator<Item = u32> + '_ {
        self.groups
            .values()
            .flat_map(|g| g.pane_ids.iter().copied())
    }
}

impl PaneState {
    pub(super) fn swap_splits(&mut self, other: &mut WindowSplits) {
        use std::mem::swap;
        swap(&mut self.groups, &mut other.groups);
        swap(&mut self.group_layout, &mut other.group_layout);
        swap(&mut self.focused_group_id, &mut other.focused_group_id);
        swap(&mut self.zoomed_group_id, &mut other.zoomed_group_id);
    }

    /// The splits of the window being drawn, or `other`'s when given, as
    /// saved.
    pub(super) fn saved_layout(
        &self,
        other: Option<&WindowSplits>,
        pane_id_to_index: &HashMap<u32, usize>,
    ) -> SavedGroupLayout {
        let (groups, layout, focused_group_id) = match other {
            Some(s) => (&s.groups, &s.group_layout, s.focused_group_id),
            None => (&self.groups, &self.group_layout, self.focused_group_id),
        };
        let index_of = |pane_id: &u32| pane_id_to_index.get(pane_id).copied();
        let mut groups: Vec<SavedEditorGroup> = groups
            .values()
            .map(|g| SavedEditorGroup {
                id: g.id,
                pane_indices: g.pane_ids.iter().filter_map(index_of).collect(),
                active_pane_index: g.active_pane_id.as_ref().and_then(index_of),
                info_bar: g.info_bar,
            })
            .collect();
        // The map has no order: the same splits are saved the same way.
        groups.sort_unstable_by_key(|g| g.id);
        SavedGroupLayout {
            groups,
            layout: layout.clone(),
            focused_group_id,
            next_group_id: self.next_group_id,
            next_split_id: self.next_split_id,
        }
    }

    /// Splits made from now on get ids `saved`, of any window, doesn't have:
    /// ids are never shared between windows.
    pub(super) fn keep_ids_new(&mut self, saved: &SavedGroupLayout) {
        let past_groups = saved.groups.iter().map(|g| g.id.saturating_add(1)).max();
        self.next_group_id = self
            .next_group_id
            .max(saved.next_group_id)
            .max(past_groups.unwrap_or(NO_GROUP));
        self.next_split_id = self.next_split_id.max(saved.next_split_id);
    }

    /// Learns which tabs the other windows hold: `None` is the main window.
    /// Asked every frame, so the map is reused.
    pub(super) fn learn_tabs_elsewhere<'a>(
        &mut self,
        others: impl Iterator<Item = (Option<&'a WindowId>, &'a WindowSplits)>,
    ) {
        self.elsewhere.clear();
        for (window, splits) in others {
            for pane_id in splits.tabs() {
                self.elsewhere.insert(pane_id, window.cloned());
            }
        }
    }

    /// Leaves the tabs that are in no window to the main one, from another:
    /// it opened none of them, a window that closed held them.
    pub(super) fn leave_rest_to_main(&mut self) {
        for at in 0..self.panes.len() {
            let pane_id = self.panes[at].id;
            if self.group_of(pane_id).is_none() {
                self.elsewhere.entry(pane_id).or_insert(None);
            }
        }
    }

    /// The other window `pane_id` is in: `Some(None)` is the main window,
    /// `None` when it is in this one (or in none yet).
    pub(super) fn other_window_of(&self, pane_id: u32) -> Option<Option<&WindowId>> {
        if self.group_of(pane_id).is_some() {
            return None;
        }
        self.elsewhere.get(&pane_id).map(Option::as_ref)
    }

    /// The window to go to for `tabs`: this one when it has any of them, else
    /// the main one, else any other. `None` when no window has one.
    pub(super) fn where_tabs_are(&self, tabs: impl Iterator<Item = u32>) -> Option<TabsAt<'_>> {
        let mut found = None;
        for pane_id in tabs {
            if self.group_of(pane_id).is_some() {
                return Some(TabsAt::Here);
            }
            let window = self.elsewhere.get(&pane_id).map(Option::as_ref);
            if window == Some(None) || found.is_none() {
                found = window.map(TabsAt::Window).or(found);
            }
        }
        found
    }

    pub(super) fn is_elsewhere(&self, pane_id: u32) -> bool {
        self.other_window_of(pane_id).is_some()
    }

    /// Puts the tabs that are in no window yet into the focused split, or
    /// into a first one: every way of opening a tab ends here, whether it
    /// chose a split or not.
    pub(super) fn adopt_new_tabs(&mut self) {
        for at in 0..self.panes.len() {
            let pane_id = self.panes[at].id;
            if self.group_of(pane_id).is_none() && !self.elsewhere.contains_key(&pane_id) {
                self.join_focused_split(pane_id);
            }
        }
    }

    pub(super) fn join_focused_split(&mut self, pane_id: u32) {
        if self.groups.is_empty() {
            let group_id = self.create_group(pane_id);
            self.group_layout = GroupNode::Leaf { group_id };
            self.focused_group_id = group_id;
        } else {
            self.add_pane_to_group(self.focused_group_id, pane_id, None);
        }
    }

    /// The tabs this window took from another one since
    /// [`Self::learn_tabs_elsewhere`].
    pub(super) fn tabs_taken(&self) -> Vec<u32> {
        if self.elsewhere.is_empty() {
            return Vec::new();
        }
        self.groups
            .values()
            .flat_map(|g| g.pane_ids.iter().copied())
            .filter(|pane_id| self.elsewhere.contains_key(pane_id))
            .collect()
    }

    /// Takes `gone` out of `splits`, another window's.
    pub(super) fn take_tabs_from(&mut self, splits: &mut WindowSplits, gone: &[u32]) {
        if !gone.iter().any(|&pane_id| splits.holds(pane_id)) {
            return;
        }
        self.swap_splits(splits);
        for &pane_id in gone {
            self.detach_pane_from_group(pane_id);
        }
        self.swap_splits(splits);
    }

    /// The tab to focus when the focused one is not in this window: closed,
    /// moved to another one, or none yet. `Ok` when the focus is fine.
    pub(super) fn focus_to_repair(&self) -> Result<(), Option<u32>> {
        let focused = self.active_pane_id;
        if focused.is_some_and(|pane_id| self.group_of(pane_id).is_some()) {
            return Ok(());
        }
        let front = self
            .groups
            .get(&self.focused_group_id)
            .and_then(|g| g.active_pane_id);
        let next = front.or_else(|| {
            let fronts: Vec<u32> = self
                .groups
                .values()
                .filter_map(|g| g.active_pane_id)
                .collect();
            self.most_recent_of(&fronts, &[])
        });
        match (focused, next) {
            (None, None) => Ok(()),
            _ => Err(next),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::{PaneContent, PaneEntry};
    use crate::pane_tree::SplitDir;

    const FIRST: WindowId = WindowId(1);
    const SECOND: WindowId = WindowId(2);

    fn pane(id: u32, last_active_at: u64) -> PaneEntry {
        PaneEntry {
            id,
            content: PaneContent::Terminal(id),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at,
            workspace_id: None,
        }
    }

    fn app_with_tabs(tabs: &[(u32, u64)]) -> PaneState {
        let mut state = PaneState::new();
        state.panes = tabs.iter().map(|&(id, t)| pane(id, t)).collect();
        state
    }

    /// A window with one split of `tabs`, the first in front, and its id.
    fn window(state: &mut PaneState, tabs: &[u32]) -> WindowSplits {
        let mut splits = WindowSplits::default();
        state.swap_splits(&mut splits);
        for &pane_id in tabs {
            state.join_focused_split(pane_id);
        }
        state.groups.values_mut().for_each(|g| g.activate(tabs[0]));
        state.swap_splits(&mut splits);
        splits
    }

    fn learn(state: &mut PaneState, others: &[(Option<&WindowId>, &WindowSplits)]) {
        state.learn_tabs_elsewhere(others.iter().copied());
    }

    fn sorted(mut tabs: Vec<u32>) -> Vec<u32> {
        tabs.sort_unstable();
        tabs
    }

    fn here(state: &PaneState) -> Vec<u32> {
        let tabs = state.groups.values().flat_map(|g| g.pane_ids.clone());
        sorted(tabs.collect())
    }

    #[test]
    fn a_new_tab_joins_this_window_and_never_one_of_another() {
        let mut state = app_with_tabs(&[(1, 0), (2, 0), (3, 0)]);
        let other = window(&mut state, &[2]);
        learn(&mut state, &[(Some(&FIRST), &other)]);
        state.adopt_new_tabs();
        assert_eq!(here(&state), [1, 3]);
        assert_eq!(state.groups.len(), 1, "both in one split");
        assert_eq!(state.other_window_of(2), Some(Some(&FIRST)));
        assert_eq!(state.other_window_of(1), None);
        assert!(state.is_elsewhere(2) && !state.is_elsewhere(3));
        state.adopt_new_tabs();
        assert_eq!(here(&state), [1, 3], "only once");
    }

    #[test]
    fn the_tabs_of_a_closed_window_come_to_this_one() {
        let mut state = app_with_tabs(&[(1, 0), (2, 0)]);
        let other = window(&mut state, &[2]);
        learn(&mut state, &[(Some(&FIRST), &other)]);
        state.adopt_new_tabs();
        learn(&mut state, &[]);
        state.adopt_new_tabs();
        assert_eq!(here(&state), [1, 2]);
    }

    #[test]
    fn a_further_window_leaves_them_to_the_main_one() {
        let mut state = app_with_tabs(&[(1, 0), (2, 0), (3, 0)]);
        let main = window(&mut state, &[1]);
        // 2 was in a window that closed.
        learn(&mut state, &[(None, &main)]);
        state.leave_rest_to_main();
        state.panes.push(pane(4, 0));
        state.adopt_new_tabs();
        assert_eq!(here(&state), [4], "only the one opened here");
        assert_eq!(state.other_window_of(2), Some(None));
        assert_eq!(state.other_window_of(1), Some(None));
    }

    #[test]
    fn a_tab_taken_leaves_the_window_it_was_in() {
        let mut state = app_with_tabs(&[(1, 0), (2, 10), (3, 20)]);
        let mut other = window(&mut state, &[2, 3]);
        learn(&mut state, &[(Some(&FIRST), &other)]);
        assert!(state.tabs_taken().is_empty());
        state.adopt_new_tabs();
        state.join_focused_split(2);
        let taken = state.tabs_taken();
        assert_eq!(taken, [2]);
        assert_eq!(state.other_window_of(2), None, "in this one from now on");

        state.take_tabs_from(&mut other, &taken);
        assert!(!other.holds(2) && other.holds(3));
        let left = other.groups.values().next().expect("its split");
        assert_eq!(left.active_pane_id, Some(3), "it shows what it has left");
        assert_eq!(here(&state), [1, 2], "this window's splits are in place");

        state.take_tabs_from(&mut other, &[3]);
        assert!(other.groups.is_empty(), "a split without tabs goes");
        state.take_tabs_from(&mut other, &[1]);
        assert_eq!(here(&state), [1, 2], "a tab it never had changes nothing");
    }

    #[test]
    fn a_window_to_go_to_for_some_tabs() {
        let mut state = app_with_tabs(&[(1, 0), (2, 0), (3, 0), (4, 0)]);
        let main = window(&mut state, &[1]);
        let second = window(&mut state, &[2, 3]);
        learn(&mut state, &[(None, &main), (Some(&SECOND), &second)]);
        state.adopt_new_tabs();
        let find = |tabs: &[u32]| state.where_tabs_are(tabs.iter().copied());
        assert_eq!(find(&[1, 2, 4]), Some(TabsAt::Here), "this one first");
        assert_eq!(find(&[2, 1]), Some(TabsAt::Window(None)), "then the main");
        assert_eq!(find(&[1, 2]), Some(TabsAt::Window(None)));
        assert_eq!(find(&[2, 3]), Some(TabsAt::Window(Some(&SECOND))));
        assert_eq!(find(&[9]), None);
        assert_eq!(find(&[]), None);
    }

    #[test]
    fn the_focus_goes_to_a_tab_of_this_window() {
        let mut state = app_with_tabs(&[(1, 5), (2, 10), (3, 20)]);
        assert_eq!(state.focus_to_repair(), Ok(()), "no tab, no focus");
        let other = window(&mut state, &[3]);
        learn(&mut state, &[(Some(&FIRST), &other)]);
        state.adopt_new_tabs();
        assert_eq!(state.focus_to_repair(), Err(Some(1)), "the tab in front");
        state.active_pane_id = Some(3);
        assert_eq!(state.focus_to_repair(), Err(Some(1)), "it is elsewhere");
        state.active_pane_id = Some(1);
        assert_eq!(state.focus_to_repair(), Ok(()));
        state.focused_group_id = 99;
        state.active_pane_id = None;
        assert_eq!(state.focus_to_repair(), Err(Some(1)), "a split's front tab");
        state.groups.clear();
        state.active_pane_id = Some(1);
        assert_eq!(state.focus_to_repair(), Err(None), "nothing left to focus");
    }

    #[test]
    fn splits_come_back_with_each_tab_in_one_window() {
        let mut state = app_with_tabs(&[(1, 0), (2, 0), (3, 0)]);
        state.join_focused_split(1);
        state.split_focused_group(2, SplitDir::Horizontal, false);
        state.join_focused_split(3);
        let index: HashMap<u32, usize> = [(1, 0), (2, 1), (3, 2)].into();
        let saved = state.saved_layout(None, &index);
        let ids: Vec<GroupId> = saved.groups.iter().map(|g| g.id).collect();
        assert_eq!(ids, [1, 2], "always in this order");

        // Tab 2 did not come back, and 1 is in a window already.
        let mut pane_ids = RestoredPaneIds::default();
        pane_ids.push(11);
        pane_ids.skip();
        pane_ids.push(13);
        let mut taken = HashSet::from([11]);
        let splits = WindowSplits::restored(&saved, &pane_ids, &mut taken);
        assert_eq!(splits.tabs().collect::<Vec<_>>(), [13]);
        assert_eq!(splits.groups[&2].active_pane_id, Some(13));
        assert!(taken.contains(&13), "in no other window either");
        let again = WindowSplits::restored(&saved, &pane_ids, &mut taken);
        assert!(again.groups.is_empty());
    }

    #[test]
    fn a_split_made_after_a_restart_never_takes_the_id_of_another_windows() {
        let mut before = app_with_tabs(&[(1, 0), (2, 0)]);
        before.join_focused_split(1);
        before.split_focused_group(2, SplitDir::Vertical, false);
        let index: HashMap<u32, usize> = [(1, 0), (2, 1)].into();
        let mut saved = before.saved_layout(None, &index);

        // The main window had no tab, so nothing was saved of it.
        let mut state = PaneState::new();
        state.keep_ids_new(&saved);
        assert_eq!(state.next_group_id, before.next_group_id);
        assert_eq!(state.next_split_id, before.next_split_id);

        saved.next_group_id = 0;
        let mut state = PaneState::new();
        state.keep_ids_new(&saved);
        assert!(state.next_group_id > 2, "a broken count is made good");
        state.next_group_id = 50;
        state.keep_ids_new(&saved);
        assert_eq!(state.next_group_id, 50, "never goes back");
    }
}
