use std::collections::HashMap;

use crate::editor_group::{EditorGroup, GroupId, GroupNode, GroupRemoveResult};
use crate::pane_tree::{PaneNode, RemoveResult, SplitDir};

use super::pane::PaneEntry;
use super::settings::InfoBarPosition;

/// Returned by [`PaneState::close_leaf`] so the caller can perform session cleanup.
#[allow(dead_code)]
pub(super) struct CloseLeafInfo {
    pub removed_pane_ids: Vec<u32>,
    pub tree_removed: bool,
}

/// What makes a split the one a new tab opens in ([`PaneState::aim_new_tab_at`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NewTabAim {
    /// Activate the tab the split shows.
    ShowingTab(u32),
    /// Focus the split, which shows no tab.
    EmptySplit(GroupId),
}

/// Holds pane-related state extracted from `App`.
///
/// Contains the list of panes, the active pane ID, the next pane ID counter,
/// the pane split trees, and the next split ID counter.
pub(super) struct PaneState {
    pub(super) panes: Vec<PaneEntry>,
    pub(super) active_pane_id: Option<u32>,
    pub(super) next_pane_id: u32,
    /// Maps root_pane_id → layout tree for that tab.
    pub(super) pane_trees: HashMap<u32, PaneNode>,
    /// Monotonically-increasing counter for generating unique split node IDs.
    pub(super) next_split_id: u32,

    // ── Editor-group fields (new layout system) ─────────────────
    pub(super) groups: HashMap<GroupId, EditorGroup>,
    pub(super) group_layout: GroupNode,
    pub(super) focused_group_id: GroupId,
    pub(super) next_group_id: u32,
    /// Each document pane's zoom (⌘ / Ctrl + scroll over it).
    pub(super) zoom: super::content_zoom::PaneZoom,
    /// A split was made, or a tab joined one while there were splits, since
    /// the last `take_split_change` (the session list then shows Splits).
    pub(super) split_changed: bool,
}

impl PaneState {
    pub(super) fn new() -> Self {
        PaneState {
            panes: Vec::new(),
            active_pane_id: None,
            next_pane_id: 0,
            pane_trees: HashMap::new(),
            next_split_id: 1,
            groups: HashMap::new(),
            group_layout: GroupNode::Leaf { group_id: 0 },
            focused_group_id: 0,
            next_group_id: 1,
            zoom: super::content_zoom::PaneZoom::default(),
            split_changed: false,
        }
    }

    /// Whether a split was made or got a tab since the last call; clears it.
    /// Taken by the frame of the window that made the change.
    pub(super) fn take_split_change(&mut self) -> bool {
        std::mem::take(&mut self.split_changed)
    }

    pub(super) fn find(&self, id: u32) -> Option<&PaneEntry> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub(super) fn find_mut(&mut self, id: u32) -> Option<&mut PaneEntry> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    #[allow(dead_code)]
    pub(super) fn remove(&mut self, id: u32) -> Option<PaneEntry> {
        let pos = self.panes.iter().position(|p| p.id == id)?;
        Some(self.panes.remove(pos))
    }

    pub(super) fn root_of(&self, pane_id: u32) -> Option<u32> {
        if self.pane_trees.contains_key(&pane_id) {
            return Some(pane_id);
        }
        self.pane_trees
            .iter()
            .find(|(_, tree)| tree.leaf_ids().contains(&pane_id))
            .map(|(&rpid, _)| rpid)
    }

    #[allow(dead_code)]
    pub(super) fn active(&self) -> Option<&PaneEntry> {
        self.active_pane_id.and_then(|id| self.find(id))
    }

    #[allow(dead_code)]
    pub(super) fn active_mut(&mut self) -> Option<&mut PaneEntry> {
        let id = self.active_pane_id?;
        self.find_mut(id)
    }

    /// Remove a leaf pane from its tree, performing all necessary tree surgery.
    ///
    /// Returns `None` if the pane is not found. On success returns a
    /// [`CloseLeafInfo`] describing what was removed so the caller can clean up
    /// sessions and update focus.
    ///
    /// Tree re-keying: `pane_trees` is keyed by the root pane ID (which is also
    /// a leaf in the tree). When that root pane is removed from a multi-leaf
    /// tree, the tree must be re-keyed using `first_leaf_id()` of the surviving
    /// sibling subtree.
    pub(super) fn close_leaf(&mut self, pane_id: u32) -> Option<CloseLeafInfo> {
        let root_id = self.root_of(pane_id)?;
        let tree = self.pane_trees.get(&root_id)?;
        let leaf_ids = tree.leaf_ids();

        if leaf_ids.len() <= 1 {
            // Only leaf in the tree — remove the whole tree.
            self.pane_trees.remove(&root_id);
            self.panes.retain(|p| p.id != pane_id);
            return Some(CloseLeafInfo {
                removed_pane_ids: vec![pane_id],
                tree_removed: true,
            });
        }

        let tree = self.pane_trees.get_mut(&root_id).unwrap();
        let result = tree.remove_pane(pane_id);
        match result {
            RemoveResult::CollapseToSibling(replacement) => {
                if root_id == pane_id {
                    // The root pane itself was closed; re-key the tree.
                    let new_root_id = replacement.first_leaf_id();
                    self.pane_trees.remove(&root_id);
                    self.pane_trees.insert(new_root_id, replacement);
                } else {
                    self.pane_trees.insert(root_id, replacement);
                }
            }
            RemoveResult::Done => {}
            RemoveResult::IsTarget | RemoveResult::NotFound => {
                return None;
            }
        }

        self.panes.retain(|p| p.id != pane_id);
        Some(CloseLeafInfo {
            removed_pane_ids: vec![pane_id],
            tree_removed: false,
        })
    }

    /// Compute ordered indices into `self.panes` for all leaf panes visible
    /// in the tab bar.
    ///
    /// For each root pane (key in `pane_trees`), emit all leaf pane indices
    /// in tree-traversal order. Roots are visited in the order they appear
    /// in `self.panes`, so tab ordering is stable.
    pub(super) fn panes_referencing_session(&self, session_id: u32) -> usize {
        self.panes
            .iter()
            .filter(|p| matches!(p.content, super::pane::PaneContent::Terminal(sid) if sid == session_id))
            .count()
    }

    /// The pane showing terminal `session_id`: the focused pane when it
    /// does, else the first that does.
    pub(super) fn terminal_pane_of(&self, session_id: u32) -> Option<u32> {
        use super::pane::PaneContent;
        let shows = |p: &&super::pane::PaneEntry| matches!(p.content, PaneContent::Terminal(sid) if sid == session_id);
        let mut panes = self.panes.iter().filter(shows);
        let first = panes.next()?.id;
        let focused = self
            .active_pane_id
            .filter(|&active| active == first || panes.any(|p| p.id == active));
        Some(focused.unwrap_or(first))
    }

    pub(super) fn find_file_editor(
        &self,
        path: &std::path::Path,
        active_group: Option<u64>,
    ) -> Option<u32> {
        use super::pane::PaneContent;
        self.panes
            .iter()
            .find(|p| {
                matches!(&p.content, PaneContent::FileEditor(ed) if ed.path == path && ed.workspace_id == active_group)
            })
            .map(|p| p.id)
    }

    pub(super) fn visible_leaf_indices(&self) -> Vec<usize> {
        let mut indices = Vec::new();
        for pane in &self.panes {
            let root_id = pane.id;
            let Some(tree) = self.pane_trees.get(&root_id) else {
                continue;
            };
            for leaf_id in tree.leaf_ids() {
                if let Some(leaf_idx) = self.panes.iter().position(|p| p.id == leaf_id) {
                    indices.push(leaf_idx);
                }
            }
        }
        indices
    }

    // ── Editor-group methods ────────────────────────────────────

    /// The tab each split on screen shows, in layout order. A group that is
    /// in no split (left over while the layout catches up) shows nothing.
    /// Written into `out`, which is cleared first and reused (this runs
    /// every frame).
    pub(super) fn shown_pane_ids_into(&self, out: &mut Vec<u32>) {
        out.clear();
        self.group_layout.for_each_group_id(&mut |gid| {
            if let Some(pid) = self.groups.get(&gid).and_then(|g| g.active_pane_id) {
                out.push(pid);
            }
        });
    }

    /// Find which group contains a pane.
    /// Focus the split a click landed in; whether it took the focus. A split
    /// the click itself closed (✖ on its only tab) is gone by the time the
    /// click is seen, and takes none.
    pub(super) fn focus_clicked_split(&mut self, group_id: GroupId) -> bool {
        let alive = self.groups.contains_key(&group_id);
        if alive {
            self.focused_group_id = group_id;
        }
        alive
    }

    /// How to make `group_id` the split a new tab opens in (a split
    /// header's +): activate the tab it shows, so the new one starts in
    /// that tab's folder and at its size, or focus it when it shows none.
    /// None when the split is gone (closed while its menu was open).
    pub(super) fn aim_new_tab_at(&self, group_id: GroupId) -> Option<NewTabAim> {
        let group = self.groups.get(&group_id)?;
        Some(match group.active_pane_id {
            Some(pane_id) if group.contains(pane_id) => NewTabAim::ShowingTab(pane_id),
            _ => NewTabAim::EmptySplit(group_id),
        })
    }

    pub(super) fn group_of(&self, pane_id: u32) -> Option<GroupId> {
        self.groups
            .values()
            .find(|g| g.contains(pane_id))
            .map(|g| g.id)
    }

    /// Each pane's left nav section, into `out` (cleared first): the split
    /// holding it, when that split is on screen. A pane in no on-screen split
    /// is left out (the list draws it under "Other"). With one split the
    /// whole list is one section, so every pane is in it. One pass over the
    /// groups, so it is cheap enough for every frame.
    pub(super) fn pane_sections_into(&self, out: &mut HashMap<u32, GroupId>) {
        out.clear();
        let on_screen = self.group_layout.group_ids();
        for gid in &on_screen {
            if let Some(group) = self.groups.get(gid) {
                out.extend(group.pane_ids.iter().map(|&pid| (pid, *gid)));
            }
        }
        if let [only] = on_screen[..] {
            for pane in &self.panes {
                out.entry(pane.id).or_insert(only);
            }
        }
    }

    /// Get the focused group.
    #[allow(dead_code)]
    pub(super) fn focused_group(&self) -> Option<&EditorGroup> {
        self.groups.get(&self.focused_group_id)
    }

    /// Get the focused group mutably.
    #[allow(dead_code)]
    pub(super) fn focused_group_mut(&mut self) -> Option<&mut EditorGroup> {
        self.groups.get_mut(&self.focused_group_id)
    }

    /// Where a split's info bar sits: the split's own choice, else `default`.
    pub(super) fn info_bar_position(
        &self,
        group_id: GroupId,
        default: InfoBarPosition,
    ) -> InfoBarPosition {
        self.groups
            .get(&group_id)
            .and_then(|group| group.info_bar)
            .unwrap_or(default)
    }

    /// Moves or hides one split's info bar, leaving every other split's as it
    /// is. Returns false when the split no longer exists.
    pub(super) fn set_info_bar_position(
        &mut self,
        group_id: GroupId,
        position: InfoBarPosition,
    ) -> bool {
        let Some(group) = self.groups.get_mut(&group_id) else {
            return false;
        };
        group.info_bar = Some(position);
        true
    }

    /// The user moved or hid one split's info bar. Moving it (top or bottom)
    /// also makes that the place new splits open with; hiding stays with that
    /// split. Splits still following the old `default` keep where they are.
    /// Returns the new default when it changes.
    pub(super) fn choose_info_bar_position(
        &mut self,
        group_id: GroupId,
        position: InfoBarPosition,
        default: InfoBarPosition,
    ) -> Option<InfoBarPosition> {
        if !self.set_info_bar_position(group_id, position)
            || position == InfoBarPosition::Hidden
            || position == default
        {
            return None;
        }
        for group in self.groups.values_mut() {
            group.info_bar.get_or_insert(default);
        }
        Some(position)
    }

    /// Create a new group with an initial pane and register it. Returns the new
    /// group ID. Does NOT modify `group_layout` — caller must do that.
    pub(super) fn create_group(&mut self, initial_pane_id: u32) -> GroupId {
        let id = self.next_group_id;
        self.next_group_id += 1;
        self.groups
            .insert(id, EditorGroup::new(id, initial_pane_id));
        id
    }

    /// Add a pane to an existing group at a specific position.
    pub(super) fn add_pane_to_group(&mut self, group_id: GroupId, pane_id: u32, at: Option<usize>) {
        let joins_a_split = self.has_splits();
        if let Some(group) = self.groups.get_mut(&group_id) {
            group.insert_pane(pane_id, at);
            self.split_changed |= joins_a_split;
        }
    }

    /// Split the focused group: create a new group with `new_pane_id`, add it
    /// to the layout tree adjacent to `focused_group_id` in direction `dir`.
    /// When `before` is true the new group is placed before (left/top of) the
    /// focused group in the layout; otherwise it is placed after (right/bottom).
    /// Returns the new group's ID.
    pub(super) fn split_focused_group(
        &mut self,
        new_pane_id: u32,
        dir: SplitDir,
        before: bool,
    ) -> GroupId {
        let new_group_id = self.create_group(new_pane_id);
        let split_id = self.next_split_id;
        self.next_split_id += 1;
        let placed = self.group_layout.split_group(
            self.focused_group_id,
            new_group_id,
            split_id,
            dir,
            before,
        );
        self.split_changed |= placed;
        if !placed {
            log::warn!(
                "split_focused_group: focused group {} is absent from the layout tree; \
                 new group {} (pane {}) is not reachable in the layout",
                self.focused_group_id,
                new_group_id,
                new_pane_id
            );
        }
        self.focused_group_id = new_group_id;
        self.active_pane_id = Some(new_pane_id);
        new_group_id
    }

    /// Delete `group_id` from the map and collapse it out of the layout tree.
    ///
    /// When the group was the entire layout there is no sibling to collapse
    /// into, so the tree resets to the same empty sentinel `PaneState::new`
    /// starts from. Leaving it naming an erased group is what strands the next
    /// pane: `add_pane_to_group` silently no-ops on a group id that is not in
    /// the map, so the pane ends up in `panes` but in no group at all.
    pub(super) fn erase_group(&mut self, group_id: GroupId) {
        self.groups.remove(&group_id);
        match self.group_layout.remove_group(group_id) {
            GroupRemoveResult::CollapseToSibling(replacement) => {
                self.group_layout = replacement;
            }
            GroupRemoveResult::IsTarget => {
                self.group_layout = GroupNode::Leaf { group_id: 0 };
                self.focused_group_id = 0;
            }
            _ => {}
        }
    }

    /// Reassign duplicate split_ids in the layout tree so every Split node
    /// has a unique ID, then update `next_split_id` to be above the max.
    pub(super) fn dedup_split_ids(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.group_layout
            .dedup_split_ids_inner(&mut seen, &mut self.next_split_id);
    }

    /// Synchronise editor groups with the actual panes list.
    ///
    /// Removes stale pane IDs (ones no longer in `self.panes`) from every group,
    /// collapses empty groups from the layout tree, and fixes `focused_group_id`.
    /// A safety net run every frame and after a restore; closes go through
    /// `remove_tabs` (`tab_focus.rs`), which picks the same tabs.
    pub(super) fn sync_groups_with_panes(&mut self) {
        let live_ids: std::collections::HashSet<u32> = self.panes.iter().map(|p| p.id).collect();

        let mut empty_group_ids: Vec<GroupId> = Vec::new();
        let mut lost_front: Vec<GroupId> = Vec::new();
        for group in self.groups.values_mut() {
            let before = group.pane_ids.len();
            group.pane_ids.retain(|pid| live_ids.contains(pid));
            if group.pane_ids.is_empty() {
                empty_group_ids.push(group.id);
            } else if before != group.pane_ids.len()
                && group
                    .active_pane_id
                    .is_some_and(|apid| !group.pane_ids.contains(&apid))
            {
                lost_front.push(group.id);
            }
        }
        for gid in lost_front {
            let rest = self.groups[&gid].pane_ids.clone();
            let front = self.most_recent_of(&rest, &[]);
            if let Some(group) = self.groups.get_mut(&gid) {
                group.active_pane_id = front;
            }
        }

        for gid in &empty_group_ids {
            self.erase_group(*gid);
        }

        // Drop layout leaves naming a group that is not in the map at all.
        // The loop above only sees groups that exist, so it cannot catch these:
        // session restore skips any saved group whose panes all failed to
        // restore, yet still installs the saved layout that names it. Left in
        // place, such a leaf renders a split with nothing in it and silently
        // swallows panes, because `add_pane_to_group` no-ops on an unknown id.
        let orphan_ids: Vec<GroupId> = self
            .group_layout
            .group_ids()
            .into_iter()
            .filter(|gid| !self.groups.contains_key(gid))
            .collect();
        for gid in orphan_ids {
            self.erase_group(gid);
        }

        if !self.groups.contains_key(&self.focused_group_id) {
            self.focused_group_id = self.groups.keys().next().copied().unwrap_or(0);
        }

        if let Some(apid) = self.active_pane_id {
            if !live_ids.contains(&apid) {
                let all: Vec<u32> = self.panes.iter().map(|p| p.id).collect();
                let focused = self.groups.get(&self.focused_group_id);
                self.active_pane_id = focused
                    .and_then(|g| g.active_pane_id)
                    .or_else(|| self.most_recent_of(&all, &[]));
            }
        }
    }

    /// Move a pane from its current group to a target group.
    pub(super) fn move_pane_to_group(
        &mut self,
        pane_id: u32,
        target_group_id: GroupId,
        at: Option<usize>,
    ) {
        let source_group_id = match self.group_of(pane_id) {
            Some(gid) => gid,
            None => return,
        };
        if source_group_id == target_group_id {
            if let Some(group) = self.groups.get_mut(&target_group_id) {
                if let Some(idx) = at {
                    group.reorder(pane_id, idx);
                }
            }
            return;
        }
        self.split_changed |= self.has_splits() && self.groups.contains_key(&target_group_id);
        // Remove from source
        self.detach_pane_from_group(pane_id);
        // Insert into target
        if let Some(target) = self.groups.get_mut(&target_group_id) {
            target.insert_pane(pane_id, at);
            target.activate(pane_id);
        }
    }

    /// Step through the focused group's own pane order, wrapping at the ends.
    ///
    /// `allowed` is the set of pane ids that pass the active tab filter; panes
    /// outside it are skipped so cycling never lands on a hidden pane that
    /// would render as the "filtered out" empty state. Returns `None` when
    /// there is nothing else in this group to cycle to.
    fn step_pane_in_focused_group(
        &self,
        current: u32,
        allowed: &[u32],
        forward: bool,
    ) -> Option<u32> {
        let group = self.groups.get(&self.focused_group_id)?;
        let cycle: Vec<u32> = group
            .pane_ids
            .iter()
            .copied()
            .filter(|pid| allowed.contains(pid))
            .collect();
        if cycle.len() < 2 {
            return None;
        }
        // From a pane outside this split, start at its first pane going
        // forward and its last going back, so the key never skips one.
        let Some(pos) = cycle.iter().position(|&p| p == current) else {
            return if forward { cycle.first() } else { cycle.last() }.copied();
        };
        let next = if forward {
            (pos + 1) % cycle.len()
        } else {
            (pos + cycle.len() - 1) % cycle.len()
        };
        Some(cycle[next])
    }

    /// The pane used most recently before `current`, among `allowed`, in
    /// any split; ties go to the higher id. Drives "Switch to last session".
    pub(super) fn previous_active_pane(
        &self,
        current: Option<u32>,
        allowed: &[u32],
    ) -> Option<u32> {
        self.panes
            .iter()
            .filter(|p| Some(p.id) != current && allowed.contains(&p.id))
            .max_by_key(|p| (p.last_active_at, p.id))
            .map(|p| p.id)
    }

    /// The pane after `current` in the focused group's own order, wrapping.
    pub(super) fn next_pane_in_focused_group(&self, current: u32, allowed: &[u32]) -> Option<u32> {
        self.step_pane_in_focused_group(current, allowed, true)
    }

    /// The pane before `current` in the focused group's own order, wrapping.
    pub(super) fn prev_pane_in_focused_group(&self, current: u32, allowed: &[u32]) -> Option<u32> {
        self.step_pane_in_focused_group(current, allowed, false)
    }

    /// Remove `pane_id` from whichever group holds it, deleting that group and
    /// collapsing the layout if it became empty. Returns true if a pane was
    /// actually detached.
    pub(super) fn detach_pane_from_group(&mut self, pane_id: u32) -> bool {
        let Some(source_group_id) = self.group_of(pane_id) else {
            return false;
        };
        self.leave_group(source_group_id, pane_id, &[]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::PaneContent;
    use crate::pane_tree::{PaneNode, SplitDir};

    fn make_pane(id: u32) -> PaneEntry {
        PaneEntry {
            id,
            content: PaneContent::Terminal(id),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        }
    }

    fn state_with_stamps(stamps: &[(u32, u64)]) -> PaneState {
        let mut state = PaneState::new();
        for &(id, t) in stamps {
            let mut pane = make_pane(id);
            pane.last_active_at = t;
            state.panes.push(pane);
        }
        state
    }

    #[test]
    fn previous_active_pane_picks_most_recent_other() {
        let state = state_with_stamps(&[(1, 100), (2, 300), (3, 200)]);
        assert_eq!(state.previous_active_pane(Some(2), &[1, 2, 3]), Some(3));
    }

    #[test]
    fn previous_active_pane_none_when_alone() {
        let state = state_with_stamps(&[(1, 100)]);
        assert_eq!(state.previous_active_pane(Some(1), &[1]), None);
    }

    #[test]
    fn previous_active_pane_skips_disallowed() {
        let state = state_with_stamps(&[(1, 100), (2, 300), (3, 900)]);
        assert_eq!(state.previous_active_pane(Some(2), &[1, 2]), Some(1));
    }

    #[test]
    fn previous_active_pane_after_previous_closed() {
        let mut state = state_with_stamps(&[(1, 100), (2, 300), (3, 200)]);
        state.panes.retain(|p| p.id != 3);
        assert_eq!(state.previous_active_pane(Some(2), &[1, 2, 3]), Some(1));
    }

    #[test]
    fn previous_active_pane_ties_pick_the_higher_id() {
        let state = state_with_stamps(&[(1, 100), (2, 100), (3, 300)]);
        assert_eq!(state.previous_active_pane(Some(3), &[1, 2, 3]), Some(2));
    }

    #[test]
    fn test_new_state_is_empty() {
        let state = PaneState::new();
        assert!(state.panes.is_empty());
        assert_eq!(state.active_pane_id, None);
        assert_eq!(state.next_pane_id, 0);
        assert!(state.pane_trees.is_empty());
        assert_eq!(state.next_split_id, 1);
    }

    #[test]
    fn test_find_existing() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(5));
        let found = state.find(5);
        assert!(found.is_some());
        assert_eq!(found.unwrap().id, 5);
    }

    #[test]
    fn test_find_nonexistent() {
        let state = PaneState::new();
        assert!(state.find(42).is_none());
    }

    #[test]
    fn test_find_mut_modifies() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        assert_eq!(state.find(1).unwrap().manual_width, None);

        state.find_mut(1).unwrap().manual_width = Some(200.0);
        assert_eq!(state.find(1).unwrap().manual_width, Some(200.0));
    }

    #[test]
    fn test_remove_existing() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.remove(1);
        assert!(state.find(1).is_none());
        assert!(state.find(2).is_some());
    }

    #[test]
    fn test_remove_nonexistent() {
        let mut state = PaneState::new();
        assert!(state.remove(99).is_none());
    }

    #[test]
    fn test_remove_returns_entry() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(7));
        let removed = state.remove(7);
        assert!(removed.is_some());
        assert_eq!(removed.unwrap().id, 7);
    }

    #[test]
    fn test_active_when_none() {
        let state = PaneState::new();
        assert!(state.active().is_none());
    }

    #[test]
    fn test_active_when_set() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(3));
        state.panes.push(make_pane(4));
        state.active_pane_id = Some(4);
        let active = state.active().unwrap();
        assert_eq!(active.id, 4);
    }

    #[test]
    fn test_active_mut() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(10));
        state.active_pane_id = Some(10);
        state.active_mut().unwrap().last_size = (120, 40);
        assert_eq!(state.find(10).unwrap().last_size, (120, 40));
    }

    #[test]
    fn test_root_of_direct() {
        let mut state = PaneState::new();
        state.pane_trees.insert(
            1,
            PaneNode::Leaf {
                pane_id: 1,
                last_size: (0, 0),
            },
        );
        assert_eq!(state.root_of(1), Some(1));
    }

    #[test]
    fn test_root_of_child() {
        let mut state = PaneState::new();
        let tree = PaneNode::Split {
            split_id: 1,
            dir: SplitDir::Horizontal,
            ratio: 0.5,
            a: Box::new(PaneNode::Leaf {
                pane_id: 2,
                last_size: (0, 0),
            }),
            b: Box::new(PaneNode::Leaf {
                pane_id: 3,
                last_size: (0, 0),
            }),
        };
        state.pane_trees.insert(1, tree);
        assert_eq!(state.root_of(2), Some(1));
        assert_eq!(state.root_of(3), Some(1));
    }

    #[test]
    fn visible_leaf_indices_no_splits() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.pane_trees.insert(
            1,
            PaneNode::Leaf {
                pane_id: 1,
                last_size: (0, 0),
            },
        );
        state.pane_trees.insert(
            2,
            PaneNode::Leaf {
                pane_id: 2,
                last_size: (0, 0),
            },
        );
        let result = state.visible_leaf_indices();
        assert_eq!(result, vec![0, 1]);
    }

    #[test]
    fn visible_leaf_indices_with_split() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.panes.push(make_pane(3));
        let mut tree1 = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree1.split_pane(1, 3, 10, SplitDir::Horizontal);
        state.pane_trees.insert(1, tree1);
        state.pane_trees.insert(
            2,
            PaneNode::Leaf {
                pane_id: 2,
                last_size: (0, 0),
            },
        );
        let result = state.visible_leaf_indices();
        assert_eq!(result, vec![0, 2, 1]);
    }

    #[test]
    fn visible_leaf_indices_shows_all_regardless_of_workspace() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.pane_trees.insert(
            1,
            PaneNode::Leaf {
                pane_id: 1,
                last_size: (0, 0),
            },
        );
        state.pane_trees.insert(
            2,
            PaneNode::Leaf {
                pane_id: 2,
                last_size: (0, 0),
            },
        );
        let result = state.visible_leaf_indices();
        assert_eq!(result, vec![0, 1]);
    }

    #[test]
    fn visible_leaf_indices_split_shows_all_leaves() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.panes.push(make_pane(3));
        let mut tree1 = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree1.split_pane(1, 3, 10, SplitDir::Horizontal);
        state.pane_trees.insert(1, tree1);
        state.pane_trees.insert(
            2,
            PaneNode::Leaf {
                pane_id: 2,
                last_size: (0, 0),
            },
        );
        let result = state.visible_leaf_indices();
        assert_eq!(result, vec![0, 2, 1]);
    }

    #[test]
    fn close_leaf_only_pane_in_tree() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.pane_trees.insert(
            1,
            PaneNode::Leaf {
                pane_id: 1,
                last_size: (0, 0),
            },
        );
        let result = state.close_leaf(1);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.removed_pane_ids, vec![1]);
        assert!(info.tree_removed);
        assert!(state.panes.is_empty());
        assert!(state.pane_trees.is_empty());
    }

    #[test]
    fn close_leaf_sibling_survives() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        let mut tree = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree.split_pane(1, 2, 10, SplitDir::Horizontal);
        state.pane_trees.insert(1, tree);
        let result = state.close_leaf(2);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.removed_pane_ids, vec![2]);
        assert!(!info.tree_removed);
        assert!(state.find(2).is_none());
        assert!(state.find(1).is_some());
        assert_eq!(state.pane_trees[&1].leaf_ids(), vec![1]);
    }

    #[test]
    fn close_leaf_root_pane_rekeys_tree() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        let mut tree = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree.split_pane(1, 2, 10, SplitDir::Horizontal);
        state.pane_trees.insert(1, tree);
        let result = state.close_leaf(1);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.removed_pane_ids, vec![1]);
        assert!(!info.tree_removed);
        assert!(state.find(1).is_none());
        assert!(state.find(2).is_some());
        assert!(!state.pane_trees.contains_key(&1));
        assert!(state.pane_trees.contains_key(&2));
        assert_eq!(state.pane_trees[&2].leaf_ids(), vec![2]);
    }

    #[test]
    fn close_leaf_deeper_in_a_tree_keeps_the_rest() {
        let mut state = PaneState::new();
        for id in 1..=3 {
            state.panes.push(make_pane(id));
        }
        let mut tree = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree.split_pane(1, 2, 10, SplitDir::Horizontal);
        tree.split_pane(2, 3, 11, SplitDir::Vertical);
        state.pane_trees.insert(1, tree);
        assert!(state.close_leaf(3).is_some());
        assert_eq!(state.pane_trees[&1].leaf_ids(), vec![1, 2]);
        assert!(state.close_leaf(2).is_some());
        assert_eq!(state.pane_trees[&1].leaf_ids(), vec![1]);
    }

    #[test]
    fn moving_a_pane_no_split_holds_or_within_its_split_to_no_place_changes_nothing() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        let group = state.create_group(1);
        state.add_pane_to_group(group, 2, None);
        state.move_pane_to_group(9, group, Some(0));
        state.move_pane_to_group(2, group, None);
        assert_eq!(state.groups[&group].pane_ids, vec![1, 2]);
    }

    #[test]
    fn close_leaf_root_pane_complex_tree_rekeys() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.panes.push(make_pane(3));
        let mut tree = PaneNode::Leaf {
            pane_id: 1,
            last_size: (0, 0),
        };
        tree.split_pane(1, 2, 10, SplitDir::Horizontal);
        tree.split_pane(2, 3, 11, SplitDir::Vertical);
        state.pane_trees.insert(1, tree);
        let result = state.close_leaf(1);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.removed_pane_ids, vec![1]);
        assert!(!info.tree_removed);
        assert!(!state.pane_trees.contains_key(&1));
        assert!(state.pane_trees.contains_key(&2));
        let remaining_leaves = state.pane_trees[&2].leaf_ids();
        assert_eq!(remaining_leaves, vec![2, 3]);
    }

    /// The Copy flash marks the pane copied from: the focused one when it
    /// shows that terminal, else the first that does.
    #[test]
    fn a_terminals_pane_prefers_the_focused_one() {
        let mut state = PaneState::new();
        for (id, sid) in [(1, 5), (2, 7), (3, 5)] {
            let mut pane = make_pane(id);
            pane.content = PaneContent::Terminal(sid);
            state.panes.push(pane);
        }
        state.active_pane_id = Some(2);
        assert_eq!(state.terminal_pane_of(7), Some(2));
        assert_eq!(state.terminal_pane_of(5), Some(1));
        state.active_pane_id = Some(3);
        assert_eq!(state.terminal_pane_of(5), Some(3));
        assert_eq!(state.terminal_pane_of(99), None);
    }

    #[test]
    fn panes_referencing_session_none() {
        let state = PaneState::new();
        assert_eq!(state.panes_referencing_session(42), 0);
    }

    #[test]
    fn panes_referencing_session_single() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1)); // PaneContent::Terminal(1)
        assert_eq!(state.panes_referencing_session(1), 1);
        assert_eq!(state.panes_referencing_session(99), 0);
    }

    #[test]
    fn panes_referencing_session_multiple() {
        let mut state = PaneState::new();
        state.panes.push(PaneEntry {
            id: 1,
            content: PaneContent::Terminal(5),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
        state.panes.push(PaneEntry {
            id: 2,
            content: PaneContent::Terminal(5),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
        state.panes.push(PaneEntry {
            id: 3,
            content: PaneContent::Terminal(7),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
        assert_eq!(state.panes_referencing_session(5), 2);
        assert_eq!(state.panes_referencing_session(7), 1);
    }

    #[test]
    fn panes_referencing_session_after_removal() {
        let mut state = PaneState::new();
        state.panes.push(PaneEntry {
            id: 1,
            content: PaneContent::Terminal(5),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
        state.panes.push(PaneEntry {
            id: 2,
            content: PaneContent::Terminal(5),
            manual_width: None,
            last_size: (80, 24),
            labels: vec![],
            last_active_at: 0,
            workspace_id: None,
        });
        assert_eq!(state.panes_referencing_session(5), 2);
        state.panes.retain(|p| p.id != 1);
        assert_eq!(state.panes_referencing_session(5), 1);
        state.panes.retain(|p| p.id != 2);
        assert_eq!(state.panes_referencing_session(5), 0);
    }

    fn make_file_editor_pane(id: u32, path: &str, workspace_id: Option<u64>) -> PaneEntry {
        PaneEntry {
            id,
            content: PaneContent::FileEditor(super::super::pane::FileEditorState {
                path: std::path::PathBuf::from(path),
                content: String::new(),
                dirty: false,
                save_error: false,
                workspace_id,
                show_preview: false,
                stale: false,
                loading: false,
                untitled: false,
                saved_text_hash: None,
            }),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: 0,
            workspace_id,
        }
    }

    #[test]
    fn find_file_editor_same_workspace_matches() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", Some(42)));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(42));
        assert_eq!(found, Some(1));
    }

    #[test]
    fn find_file_editor_different_workspace_no_match() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", Some(42)));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(99));
        assert_eq!(found, None);
    }

    #[test]
    fn find_file_editor_none_workspace_no_match_when_active_is_some() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", None));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(42));
        assert_eq!(found, None);
    }

    #[test]
    fn find_file_editor_some_workspace_no_match_when_active_is_none() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", Some(42)));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), None);
        assert_eq!(found, None);
    }

    #[test]
    fn find_file_editor_both_none_matches() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", None));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), None);
        assert_eq!(found, Some(1));
    }

    #[test]
    fn find_file_editor_different_path_no_match() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", Some(42)));
        let found = state.find_file_editor(std::path::Path::new("/project/bar.rs"), Some(42));
        assert_eq!(found, None);
    }

    #[test]
    fn find_file_editor_picks_correct_among_multiple() {
        let mut state = PaneState::new();
        state
            .panes
            .push(make_file_editor_pane(1, "/project/foo.rs", Some(10)));
        state
            .panes
            .push(make_file_editor_pane(2, "/project/foo.rs", Some(20)));
        state
            .panes
            .push(make_file_editor_pane(3, "/project/bar.rs", Some(20)));

        assert_eq!(
            state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(10)),
            Some(1)
        );
        assert_eq!(
            state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(20)),
            Some(2)
        );
        assert_eq!(
            state.find_file_editor(std::path::Path::new("/project/bar.rs"), Some(20)),
            Some(3)
        );
        assert_eq!(
            state.find_file_editor(std::path::Path::new("/project/bar.rs"), Some(10)),
            None
        );
    }

    #[test]
    fn find_file_editor_ignores_terminal_panes() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state
            .panes
            .push(make_file_editor_pane(2, "/project/foo.rs", Some(42)));
        let found = state.find_file_editor(std::path::Path::new("/project/foo.rs"), Some(42));
        assert_eq!(found, Some(2));
    }

    #[test]
    fn find_file_editor_empty_panes_returns_none() {
        let state = PaneState::new();
        let found = state.find_file_editor(std::path::Path::new("/any/path.rs"), Some(1));
        assert_eq!(found, None);
    }

    // ── Editor-group tests ──────────────────────────────────────

    use crate::editor_group::GroupNode;

    #[test]
    fn info_bar_position_is_per_split() {
        let mut state = make_grouped_state();
        let (g1, g2) = (1, 2);
        assert!(state.groups.contains_key(&g1) && state.groups.contains_key(&g2));
        let default = InfoBarPosition::Top;
        assert_eq!(state.info_bar_position(g1, default), default);

        assert!(state.set_info_bar_position(g1, InfoBarPosition::Hidden));
        assert_eq!(
            state.info_bar_position(g1, default),
            InfoBarPosition::Hidden
        );
        assert_eq!(
            state.info_bar_position(g2, default),
            default,
            "other split unchanged"
        );

        assert!(state.set_info_bar_position(g2, InfoBarPosition::Bottom));
        assert_eq!(
            state.info_bar_position(g1, default),
            InfoBarPosition::Hidden
        );
        assert_eq!(
            state.info_bar_position(g2, default),
            InfoBarPosition::Bottom
        );
    }

    #[test]
    fn info_bar_position_falls_back_to_the_default() {
        let mut state = make_grouped_state();
        // A split that never chose follows whatever the default is.
        assert_eq!(
            state.info_bar_position(1, InfoBarPosition::Bottom),
            InfoBarPosition::Bottom
        );
        // A split that is gone can't be set, and reads as the default.
        assert!(!state.set_info_bar_position(99, InfoBarPosition::Hidden));
        assert_eq!(
            state.info_bar_position(99, InfoBarPosition::Top),
            InfoBarPosition::Top
        );
    }

    #[test]
    fn a_new_split_starts_with_the_default_info_bar() {
        let mut state = make_grouped_state();
        state.set_info_bar_position(1, InfoBarPosition::Hidden);
        state.panes.push(make_pane(4));
        let g3 = state.create_group(4);
        assert_eq!(
            state.info_bar_position(g3, InfoBarPosition::Top),
            InfoBarPosition::Top
        );
    }

    #[test]
    fn moving_an_info_bar_makes_it_the_default_for_new_splits() {
        let mut state = make_grouped_state();
        let old = InfoBarPosition::Bottom;
        assert_eq!(
            state.choose_info_bar_position(1, InfoBarPosition::Top, old),
            Some(InfoBarPosition::Top)
        );
        let new = InfoBarPosition::Top;
        assert_eq!(state.info_bar_position(1, new), InfoBarPosition::Top);
        // The split that was following the old default stays where it was.
        assert_eq!(state.info_bar_position(2, new), old);
        // A split made afterwards opens with the new default.
        state.panes.push(make_pane(4));
        let g3 = state.create_group(4);
        assert_eq!(state.info_bar_position(g3, new), new);
    }

    #[test]
    fn hiding_or_keeping_an_info_bar_leaves_the_default() {
        let mut state = make_grouped_state();
        let default = InfoBarPosition::Top;
        assert_eq!(
            state.choose_info_bar_position(1, InfoBarPosition::Hidden, default),
            None
        );
        assert_eq!(state.info_bar_position(1, default), InfoBarPosition::Hidden);
        assert_eq!(state.choose_info_bar_position(2, default, default), None);
        // A split that is gone changes nothing.
        assert_eq!(
            state.choose_info_bar_position(99, InfoBarPosition::Bottom, default),
            None
        );
        assert_eq!(state.groups[&2].info_bar, Some(default));
    }

    fn make_grouped_state() -> PaneState {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        state.panes.push(make_pane(3));
        state.next_pane_id = 4;
        // Create two groups: g1 has panes [1,2], g2 has pane [3]
        let g1 = state.create_group(1);
        state.groups.get_mut(&g1).unwrap().insert_pane(2, None);
        let g2 = state.create_group(3);
        // Set up layout: Split(g1, g2)
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        let split_id = state.next_split_id;
        state.next_split_id += 1;
        state
            .group_layout
            .split_group(g1, g2, split_id, SplitDir::Horizontal, false);
        state.focused_group_id = g1;
        state.active_pane_id = Some(1);
        state
    }

    #[test]
    fn a_click_focuses_its_split() {
        let mut state = make_grouped_state();
        let g2 = state.group_of(3).unwrap();
        assert!(state.focus_clicked_split(g2));
        assert_eq!(state.focused_group_id, g2);
    }

    /// ✖ on a split's only tab removes the split before the release of
    /// that click is seen; the click must not focus a split that is gone.
    #[test]
    fn a_click_on_a_split_closed_by_it_moves_no_focus() {
        let mut state = make_grouped_state();
        let g1 = state.focused_group_id;
        let g2 = state.group_of(3).unwrap();
        state.detach_pane_from_group(3);
        assert!(!state.groups.contains_key(&g2));
        assert!(!state.focus_clicked_split(g2));
        assert_eq!(state.focused_group_id, g1);
    }

    /// One split (group 1) holding panes 1 and 2.
    fn one_split_state() -> PaneState {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        let g1 = state.create_group(1);
        state.groups.get_mut(&g1).unwrap().insert_pane(2, None);
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        state.focused_group_id = g1;
        state
    }

    #[test]
    fn splitting_marks_a_split_change() {
        let mut state = one_split_state();
        state.panes.push(make_pane(3));
        state.split_focused_group(3, SplitDir::Horizontal, false);
        assert!(state.take_split_change());
    }

    #[test]
    fn a_new_tab_in_a_split_marks_a_split_change() {
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.add_pane_to_group(2, 4, None);
        assert!(state.take_split_change());
    }

    #[test]
    fn a_new_tab_with_no_splits_marks_nothing() {
        let mut state = one_split_state();
        state.panes.push(make_pane(3));
        state.add_pane_to_group(1, 3, None);
        assert!(!state.take_split_change());
    }

    #[test]
    fn a_tab_moved_to_another_split_marks_a_split_change() {
        let mut state = make_grouped_state();
        state.move_pane_to_group(2, 2, Some(0));
        assert!(state.take_split_change());
    }

    #[test]
    fn a_tab_reordered_in_its_split_marks_nothing() {
        let mut state = make_grouped_state();
        state.move_pane_to_group(2, 1, Some(0));
        assert!(!state.take_split_change());
    }

    #[test]
    fn a_split_change_is_taken_once() {
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.add_pane_to_group(2, 4, None);
        assert!(state.take_split_change());
        assert!(!state.take_split_change(), "until the next change");
    }

    fn pane_sections(state: &PaneState) -> Vec<(u32, GroupId)> {
        let mut out = HashMap::new();
        state.pane_sections_into(&mut out);
        let mut v: Vec<(u32, GroupId)> = out.into_iter().collect();
        v.sort();
        v
    }

    #[test]
    fn pane_sections_name_each_panes_split() {
        let state = make_grouped_state();
        assert_eq!(pane_sections(&state), [(1, 1), (2, 1), (3, 2)]);
    }

    #[test]
    fn pane_sections_leave_out_a_split_missing_from_the_layout() {
        // The list draws such a pane under "Other"; the order must agree.
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.create_group(4);
        assert_eq!(pane_sections(&state), [(1, 1), (2, 1), (3, 2)]);
    }

    #[test]
    fn pane_sections_with_one_split_put_every_pane_in_it() {
        // No splits: the whole list is one section.
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        state.panes.push(make_pane(2));
        let g = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: g };
        assert_eq!(pane_sections(&state), [(1, g), (2, g)]);
    }

    #[test]
    fn group_of_finds_correct_group() {
        let state = make_grouped_state();
        // Pane 1 and 2 are in group 1, pane 3 is in group 2
        assert_eq!(state.group_of(1), Some(1));
        assert_eq!(state.group_of(2), Some(1));
        assert_eq!(state.group_of(3), Some(2));
    }

    #[test]
    fn each_split_shows_its_active_tab() {
        let mut state = make_grouped_state();
        let mut shown = vec![9, 9, 9];
        state.shown_pane_ids_into(&mut shown);
        assert_eq!(shown, vec![1, 3], "the buffer is cleared first");
        // A group outside the layout is not on screen.
        state.panes.push(make_pane(4));
        state.create_group(4);
        state.shown_pane_ids_into(&mut shown);
        assert_eq!(shown, vec![1, 3]);
    }

    #[test]
    fn group_of_returns_none_for_unknown() {
        let state = make_grouped_state();
        assert_eq!(state.group_of(99), None);
    }

    #[test]
    fn focused_group_returns_group() {
        let state = make_grouped_state();
        let fg = state.focused_group().unwrap();
        assert_eq!(fg.id, 1);
        assert!(fg.contains(1));
        assert!(fg.contains(2));
    }

    /// A split header's + aims the new tab at that split: through the tab
    /// it shows (its folder and size), or the split itself when it shows
    /// none; a split that is gone aims nowhere.
    #[test]
    fn a_new_tab_is_aimed_at_the_split_asked_for() {
        let mut state = PaneState::new();
        for id in [10, 20] {
            state.panes.push(make_pane(id));
        }
        let g1 = state.create_group(10);
        let g2 = state.create_group(20);
        state.focused_group_id = g1;
        assert_eq!(state.aim_new_tab_at(g2), Some(NewTabAim::ShowingTab(20)));
        assert_eq!(state.aim_new_tab_at(g1), Some(NewTabAim::ShowingTab(10)));
        state.groups.get_mut(&g2).unwrap().active_pane_id = None;
        assert_eq!(state.aim_new_tab_at(g2), Some(NewTabAim::EmptySplit(g2)));
        // A stale front tab (no longer in the split) is never activated.
        state.groups.get_mut(&g2).unwrap().active_pane_id = Some(10);
        assert_eq!(state.aim_new_tab_at(g2), Some(NewTabAim::EmptySplit(g2)));
        assert_eq!(state.aim_new_tab_at(999), None);
        // Asking changes nothing by itself.
        assert_eq!(state.focused_group_id, g1);
    }

    #[test]
    fn create_group_increments_id() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(10));
        state.panes.push(make_pane(20));
        let g1 = state.create_group(10);
        let g2 = state.create_group(20);
        assert_eq!(g1, 1);
        assert_eq!(g2, 2);
        assert_eq!(state.next_group_id, 3);
        assert!(state.groups.contains_key(&g1));
        assert!(state.groups.contains_key(&g2));
    }

    #[test]
    fn add_pane_to_group_works() {
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.add_pane_to_group(1, 4, Some(1));
        let g = state.groups.get(&1).unwrap();
        assert_eq!(g.pane_ids, vec![1, 4, 2]);
    }

    /// Group 1 holds [1, 2, 3] and is focused; group 2 holds [8, 9].
    fn make_cycle_state() -> PaneState {
        let mut state = PaneState::new();
        for id in [1, 2, 3, 8, 9] {
            state.panes.push(make_pane(id));
        }
        state.next_pane_id = 10;
        let g1 = state.create_group(1);
        state.groups.get_mut(&g1).unwrap().insert_pane(2, None);
        state.groups.get_mut(&g1).unwrap().insert_pane(3, None);
        let g2 = state.create_group(8);
        state.groups.get_mut(&g2).unwrap().insert_pane(9, None);
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        let split_id = state.next_split_id;
        state.next_split_id += 1;
        state
            .group_layout
            .split_group(g1, g2, split_id, SplitDir::Horizontal, false);
        state.focused_group_id = g1;
        state.active_pane_id = Some(1);
        state
    }

    #[test]
    fn next_pane_in_group_wraps_within_group() {
        let ps = make_cycle_state();
        assert_eq!(ps.next_pane_in_focused_group(1, &[1, 2, 3]), Some(2));
        assert_eq!(ps.next_pane_in_focused_group(3, &[1, 2, 3]), Some(1));
    }

    #[test]
    fn prev_pane_in_group_wraps_within_group() {
        let ps = make_cycle_state();
        assert_eq!(ps.prev_pane_in_focused_group(2, &[1, 2, 3]), Some(1));
        assert_eq!(ps.prev_pane_in_focused_group(1, &[1, 2, 3]), Some(3));
    }

    #[test]
    fn next_pane_in_group_ignores_other_groups() {
        let ps = make_cycle_state();
        // 8 and 9 live in the unfocused group; cycling must never reach them
        // even though they pass the filter.
        assert_eq!(ps.next_pane_in_focused_group(3, &[1, 2, 3, 8, 9]), Some(1));
        assert_eq!(ps.prev_pane_in_focused_group(1, &[1, 2, 3, 8, 9]), Some(3));
    }

    #[test]
    fn next_pane_in_group_single_pane_is_none() {
        let mut ps = make_cycle_state();
        ps.focused_group_id = 2; // group 2 filtered down to one pane
        assert_eq!(ps.next_pane_in_focused_group(8, &[8]), None);
        assert_eq!(ps.prev_pane_in_focused_group(8, &[8]), None);
    }

    #[test]
    fn next_pane_in_group_respects_filter() {
        let ps = make_cycle_state();
        // Pane 2 is hidden by the tab filter, so cycling skips over it.
        assert_eq!(ps.next_pane_in_focused_group(1, &[1, 3]), Some(3));
        assert_eq!(ps.next_pane_in_focused_group(3, &[1, 3]), Some(1));
        assert_eq!(ps.prev_pane_in_focused_group(1, &[1, 3]), Some(3));
    }

    #[test]
    fn cycle_from_pane_outside_the_group_starts_at_the_first() {
        let ps = make_cycle_state();
        // `current` belongs to the other group — start at the head of the
        // cycle (the tail going back) rather than returning None, so the key
        // never feels dead and never skips the first pane.
        assert_eq!(ps.next_pane_in_focused_group(9, &[1, 2, 3]), Some(1));
        assert_eq!(ps.prev_pane_in_focused_group(9, &[1, 2, 3]), Some(3));
    }

    #[test]
    fn cycle_in_unknown_focused_group_is_none() {
        let mut ps = make_cycle_state();
        ps.focused_group_id = 999;
        assert_eq!(ps.next_pane_in_focused_group(1, &[1, 2, 3]), None);
    }

    #[test]
    fn detach_pane_keeps_group_with_remaining_panes() {
        let mut state = make_grouped_state();
        let layout_before = state.group_layout.group_ids();
        // Group 1 holds panes [1, 2] — detaching 2 must not remove the group.
        assert!(state.detach_pane_from_group(2));
        assert!(state.groups.contains_key(&1));
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![1]);
        assert_eq!(state.group_layout.group_ids(), layout_before);
    }

    #[test]
    fn detach_sole_pane_removes_group_and_collapses_layout() {
        let mut state = make_grouped_state();
        // Group 2 holds only pane 3 — detaching it empties and collapses group 2.
        assert_eq!(state.group_layout.group_ids(), vec![1, 2]);
        assert!(state.detach_pane_from_group(3));
        assert!(!state.groups.contains_key(&2));
        assert!(state.groups.contains_key(&1));
        assert_eq!(state.group_layout.group_ids(), vec![1]);
    }

    #[test]
    fn detach_unknown_pane_is_noop() {
        let mut state = make_grouped_state();
        let layout_before = state.group_layout.group_ids();
        assert!(!state.detach_pane_from_group(99));
        assert_eq!(state.groups.len(), 2);
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![1, 2]);
        assert_eq!(state.groups.get(&2).unwrap().pane_ids, vec![3]);
        assert_eq!(state.group_layout.group_ids(), layout_before);
    }

    #[test]
    fn detach_sole_pane_of_only_group_resets_layout_to_sentinel() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        let g1 = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        state.focused_group_id = g1;
        state.active_pane_id = Some(1);

        assert!(state.detach_pane_from_group(1));
        // groups and group_layout must agree: no group survives, and the
        // layout no longer names the erased group.
        assert!(state.groups.is_empty());
        assert!(!state.group_layout.group_ids().contains(&g1));
        assert_eq!(state.group_layout.group_ids(), vec![0]);
        assert_eq!(state.focused_group_id, 0);
    }

    #[test]
    fn move_pane_to_same_group_with_index_keeps_group() {
        let mut state = make_grouped_state();
        // Group 2 holds only pane 3; "moving" it into its own group must hit
        // the early return and leave the group intact.
        state.move_pane_to_group(3, 2, Some(0));
        assert!(
            state.groups.contains_key(&2),
            "group 2 must survive a same-group move of its sole pane"
        );
        assert_eq!(state.groups.get(&2).unwrap().pane_ids, vec![3]);
        assert_eq!(state.group_layout.group_ids(), vec![1, 2]);
    }

    #[test]
    fn move_pane_to_same_group_without_index_keeps_group() {
        let mut state = make_grouped_state();
        state.move_pane_to_group(3, 2, None);
        assert!(state.groups.contains_key(&2));
        assert_eq!(state.groups.get(&2).unwrap().pane_ids, vec![3]);
        assert_eq!(state.group_layout.group_ids(), vec![1, 2]);
    }

    #[test]
    fn detach_then_split_within_multi_pane_group() {
        let mut state = make_grouped_state();
        // Tab payload: pane 2 dragged onto its own group's edge (group 1 has [1, 2]).
        state.focused_group_id = 1;
        assert!(state.detach_pane_from_group(2));
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![1]);
        let new_gid = state.split_focused_group(2, SplitDir::Vertical, false);
        assert_eq!(state.group_layout.group_ids(), vec![1, new_gid, 2]);
        assert!(state.groups.get(&new_gid).unwrap().contains(2));
    }

    #[test]
    fn detach_return_value_tracks_whether_pane_was_found() {
        let mut state = make_grouped_state();
        assert!(state.detach_pane_from_group(2)); // group survives
        assert!(state.detach_pane_from_group(1)); // group dies
        assert!(!state.detach_pane_from_group(1)); // already gone
    }

    /// The `SplitWithPayload` handler focuses the target group, then detaches
    /// the dragged pane, then splits. Detaching may collapse the *source*
    /// group out of the layout — the target group must survive that.
    #[test]
    fn detach_then_split_keeps_target_group_in_layout() {
        let mut state = make_grouped_state();
        // Drag pane 3 (sole occupant of group 2) onto group 1's edge.
        state.focused_group_id = 1;
        assert!(state.detach_pane_from_group(3));
        assert_eq!(state.group_layout.group_ids(), vec![1]);
        let new_gid = state.split_focused_group(3, SplitDir::Vertical, true);
        assert_eq!(state.group_layout.group_ids(), vec![new_gid, 1]);
        assert!(state.groups.get(&new_gid).unwrap().contains(3));
    }

    #[test]
    fn split_focused_group_creates_new_group_and_updates_layout() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        let g1 = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        state.focused_group_id = g1;
        state.active_pane_id = Some(1);

        state.panes.push(make_pane(2));
        let g2 = state.split_focused_group(2, SplitDir::Horizontal, false);

        // New group created
        assert!(state.groups.contains_key(&g2));
        assert!(state.groups.get(&g2).unwrap().contains(2));
        // Focus moved to new group
        assert_eq!(state.focused_group_id, g2);
        assert_eq!(state.active_pane_id, Some(2));
        // Layout is now a split
        assert_eq!(state.group_layout.group_ids(), vec![g1, g2]);
    }

    #[test]
    fn split_focused_group_before_places_new_group_first() {
        let mut state = PaneState::new();
        state.panes.push(make_pane(1));
        let g1 = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: g1 };
        state.focused_group_id = g1;
        state.active_pane_id = Some(1);

        state.panes.push(make_pane(2));
        let g2 = state.split_focused_group(2, SplitDir::Horizontal, true);

        // New group created
        assert!(state.groups.contains_key(&g2));
        assert!(state.groups.get(&g2).unwrap().contains(2));
        // Focus moved to new group
        assert_eq!(state.focused_group_id, g2);
        assert_eq!(state.active_pane_id, Some(2));
        // Layout is now a split with the new group first
        assert_eq!(state.group_layout.group_ids(), vec![g2, g1]);
    }

    #[test]
    fn remove_tabs_keeps_a_split_that_still_has_tabs() {
        let mut state = make_grouped_state();
        // Group 1 has panes [1, 2]. Close pane 2 — group should survive.
        assert_eq!(state.remove_tabs(&[2], &[]), None);
        assert!(state.find(2).is_none());
        assert!(state.groups.get(&1).unwrap().contains(1));
        assert!(!state.groups.get(&1).unwrap().contains(2));
    }

    #[test]
    fn remove_tabs_collapses_an_empty_split() {
        let mut state = make_grouped_state();
        // Group 2 has only pane 3. Closing it should collapse the group.
        state.remove_tabs(&[3], &[]);
        assert!(!state.groups.contains_key(&2));
        assert_eq!(state.group_layout.group_ids(), vec![1]);
    }

    #[test]
    fn remove_tabs_moves_focus_out_of_a_collapsed_split() {
        let mut state = make_grouped_state();
        state.focused_group_id = 2;
        state.active_pane_id = Some(3);
        // No tab was used yet: the one split 1 shows, so nothing changes there.
        assert_eq!(state.remove_tabs(&[3], &[]), Some(1));
        assert_eq!(state.focused_group_id, 1);
        assert_eq!(state.groups[&1].active_pane_id, Some(1));
    }

    #[test]
    fn close_last_pane_in_last_group_resets_state() {
        let mut state = PaneState::new();
        state.next_pane_id = 2;
        state.panes.push(make_pane(1));
        let gid = state.create_group(1);
        state.group_layout = GroupNode::Leaf { group_id: gid };
        state.focused_group_id = gid;
        state.active_pane_id = Some(1);

        assert_eq!(state.remove_tabs(&[1], &[]), None);
        assert!(state.groups.is_empty());
        assert_eq!(state.focused_group_id, 0);
        assert_eq!(state.active_pane_id, None);
        // The layout must not keep naming the group that was just erased —
        // the next add_pane_to_group would no-op against it and strand the
        // pane outside every group.
        assert!(!state.group_layout.group_ids().contains(&gid));
        assert_eq!(state.group_layout.group_ids(), vec![0]);
    }

    #[test]
    fn moving_the_front_tab_away_shows_the_split_tab_used_last() {
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.groups.get_mut(&1).unwrap().insert_pane(4, None);
        // Group 1: [1, 2, 4], 1 in front; 4 was used before 1, 2 long ago.
        for (id, t) in [(1, 30), (2, 10), (4, 20)] {
            state
                .panes
                .iter_mut()
                .find(|p| p.id == id)
                .unwrap()
                .last_active_at = t;
        }
        state.move_pane_to_group(1, 2, None);
        assert_eq!(state.groups[&1].active_pane_id, Some(4));
    }

    #[test]
    fn sync_shows_the_split_tab_used_last_when_its_front_is_gone() {
        let mut state = make_grouped_state();
        state.panes.push(make_pane(4));
        state.groups.get_mut(&1).unwrap().insert_pane(4, None);
        state
            .panes
            .iter_mut()
            .find(|p| p.id == 2)
            .unwrap()
            .last_active_at = 9;
        state.panes.retain(|p| p.id != 1);
        state.sync_groups_with_panes();
        assert_eq!(state.groups[&1].active_pane_id, Some(2));
    }

    #[test]
    fn move_pane_to_group_moves_between_groups() {
        let mut state = make_grouped_state();
        // Move pane 2 from group 1 to group 2
        state.move_pane_to_group(2, 2, None);
        assert!(!state.groups.get(&1).unwrap().contains(2));
        assert!(state.groups.get(&2).unwrap().contains(2));
        assert_eq!(state.groups.get(&2).unwrap().pane_ids, vec![3, 2]);
    }

    #[test]
    fn move_pane_to_group_same_group_reorders() {
        let mut state = make_grouped_state();
        // Reorder pane 1 to index 1 within group 1
        state.move_pane_to_group(1, 1, Some(1));
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![2, 1]);
    }

    #[test]
    fn move_pane_to_group_collapses_empty_source() {
        let mut state = make_grouped_state();
        // Move pane 3 (sole occupant of group 2) to group 1
        state.move_pane_to_group(3, 1, None);
        // Group 2 should be removed
        assert!(!state.groups.contains_key(&2));
        // Group 1 should have all three panes
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![1, 2, 3]);
        // Layout should collapse to just group 1
        assert_eq!(state.group_layout.group_ids(), vec![1]);
    }

    // ── sync_groups_with_panes tests ───────────────────────

    #[test]
    fn sync_removes_stale_pane_ids() {
        let mut state = make_grouped_state();
        // Directly remove pane 2 from panes (simulating close-all bypass)
        state.panes.retain(|p| p.id != 2);
        state.sync_groups_with_panes();
        // Group 1 should only have pane 1 now
        assert_eq!(state.groups.get(&1).unwrap().pane_ids, vec![1]);
        // Group 2 still has pane 3
        assert_eq!(state.groups.get(&2).unwrap().pane_ids, vec![3]);
    }

    #[test]
    fn sync_prunes_layout_groups_absent_from_the_map() {
        let mut state = make_grouped_state();
        // Session restore skips a saved group whose panes all failed to
        // restore, but still installs the layout naming it. The group is not
        // in `groups` at all, so the empty-group sweep cannot see it.
        state.groups.remove(&2);
        state.panes.retain(|p| p.id != 3);
        state.sync_groups_with_panes();
        assert_eq!(state.group_layout.group_ids(), vec![1]);
        assert_eq!(state.focused_group_id, 1);
    }

    #[test]
    fn sync_resets_layout_when_every_group_is_absent() {
        let mut state = make_grouped_state();
        state.groups.clear();
        state.panes.clear();
        state.sync_groups_with_panes();
        // No group survives, so the layout must fall back to the same empty
        // sentinel `PaneState::new` starts from rather than keep naming one.
        assert_eq!(state.group_layout.group_ids(), vec![0]);
        assert_eq!(state.focused_group_id, 0);
    }

    #[test]
    fn sync_collapses_empty_groups() {
        let mut state = make_grouped_state();
        // Remove pane 3 (only pane in group 2)
        state.panes.retain(|p| p.id != 3);
        state.sync_groups_with_panes();
        assert!(!state.groups.contains_key(&2));
        assert_eq!(state.group_layout.group_ids(), vec![1]);
    }

    #[test]
    fn sync_fixes_focused_group_id() {
        let mut state = make_grouped_state();
        state.focused_group_id = 2;
        state.active_pane_id = Some(3);
        state.panes.retain(|p| p.id != 3);
        state.sync_groups_with_panes();
        // Focus should move to a surviving group
        assert!(state.groups.contains_key(&state.focused_group_id));
    }

    #[test]
    fn sync_fixes_active_pane_id() {
        let mut state = make_grouped_state();
        state.active_pane_id = Some(3);
        state.panes.retain(|p| p.id != 3);
        state.sync_groups_with_panes();
        assert_ne!(state.active_pane_id, Some(3));
        assert!(state.active_pane_id.is_some());
    }

    #[test]
    fn sync_updates_active_pane_in_group() {
        let mut state = make_grouped_state();
        // Group 1 has panes [1, 2], active is 1
        state.groups.get_mut(&1).unwrap().activate(2);
        // Remove pane 2
        state.panes.retain(|p| p.id != 2);
        state.sync_groups_with_panes();
        // Group 1's active should be pane 1
        assert_eq!(state.groups.get(&1).unwrap().active_pane_id, Some(1));
    }

    #[test]
    fn sync_noop_when_consistent() {
        let state_before = make_grouped_state();
        let mut state = make_grouped_state();
        state.sync_groups_with_panes();
        assert_eq!(state.groups.len(), state_before.groups.len());
        assert_eq!(
            state.group_layout.group_ids(),
            state_before.group_layout.group_ids()
        );
    }

    #[test]
    fn sync_handles_all_panes_removed() {
        let mut state = make_grouped_state();
        state.panes.clear();
        state.sync_groups_with_panes();
        assert!(state.groups.is_empty());
    }
}
