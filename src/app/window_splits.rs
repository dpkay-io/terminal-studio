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
}

impl Default for WindowSplits {
    fn default() -> Self {
        Self {
            groups: HashMap::new(),
            group_layout: GroupNode::Leaf { group_id: NO_GROUP },
            focused_group_id: NO_GROUP,
        }
    }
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

    /// The other window `pane_id` is in: `Some(None)` is the main window,
    /// `None` when it is in this one (or in none yet).
    pub(super) fn other_window_of(&self, pane_id: u32) -> Option<Option<&WindowId>> {
        if self.group_of(pane_id).is_some() {
            return None;
        }
        self.elsewhere.get(&pane_id).map(Option::as_ref)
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
