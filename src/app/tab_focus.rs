//! Which tab is shown once a tab leaves a split.
//!
//! One rule for every close (a split's ✖, ⇧⌘W, a tab bar, the session list,
//! close all, a shell that exits) and for a tab dragged out of its split:
//!
//! - A split that loses the tab it showed shows the tab used last among
//!   those it still holds.
//! - The focus moves only when the focused tab closed. It stays in that
//!   split when the split still holds tabs, and otherwise goes to the tab
//!   used last anywhere, whose split takes the focus.
//!
//! "Used last" is `PaneEntry::last_active_at`, the order "Switch to last
//! session" follows; on a tie a tab a split already shows wins (nothing
//! changes on screen), then the higher id (the newer tab). Tabs the
//! session list's filters show win over hidden ones, so focus never lands on
//! a tab the list hides while a shown one is left.

use std::collections::HashSet;

use super::pane::PaneContent;
use super::pane_state::PaneState;
use super::App;
use crate::editor_group::GroupId;

impl PaneState {
    /// The tab the focused split shows.
    pub(super) fn tab_in_front(&self) -> Option<u32> {
        self.groups
            .get(&self.focused_group_id)
            .and_then(|group| group.active_pane_id)
    }

    /// The tab of `candidates` used last, preferring those in `allowed`
    /// (an empty `allowed` prefers none); ties as the module docs say.
    pub(super) fn most_recent_of(&self, candidates: &[u32], allowed: &[u32]) -> Option<u32> {
        let stamp = |pid: u32| {
            self.panes
                .iter()
                .find(|p| p.id == pid)
                .map_or(0, |p| p.last_active_at)
        };
        let shown = |pid: u32| self.groups.values().any(|g| g.active_pane_id == Some(pid));
        candidates
            .iter()
            .copied()
            .max_by_key(|&pid| (allowed.contains(&pid), stamp(pid), shown(pid), pid))
    }

    /// Take `pane_id` out of `group_id`. When it was the tab the split
    /// showed, the split shows the tab used last among the rest. A split
    /// left empty is erased from the layout. Returns whether it was.
    pub(super) fn leave_group(&mut self, group_id: GroupId, pane_id: u32, allowed: &[u32]) -> bool {
        let Some(group) = self.groups.get_mut(&group_id) else {
            return false;
        };
        let was_front = group.active_pane_id == Some(pane_id);
        if group.remove_pane(pane_id) {
            self.erase_group(group_id);
            return true;
        }
        if was_front {
            let rest = group.pane_ids.clone();
            let front = self.most_recent_of(&rest, allowed);
            if let Some(group) = self.groups.get_mut(&group_id) {
                group.active_pane_id = front;
            }
        }
        false
    }

    /// Remove the `closing` tabs from the tab list and their splits (see the
    /// module docs for what is shown after). Returns the tab to focus when
    /// the focus has to move, `None` when it stays where it is.
    pub(super) fn remove_tabs(&mut self, closing: &[u32], allowed: &[u32]) -> Option<u32> {
        let closing: HashSet<u32> = closing.iter().copied().collect();
        let focused = self.active_pane_id;
        let focused_split = focused.and_then(|pid| self.group_of(pid));

        for &pane_id in &closing {
            if let Some(group_id) = self.group_of(pane_id) {
                self.leave_group(group_id, pane_id, allowed);
            }
        }
        self.panes.retain(|p| !closing.contains(&p.id));

        let focus_lost = match focused {
            Some(pid) => !self.panes.iter().any(|p| p.id == pid),
            None => self.panes.iter().any(|p| !self.is_elsewhere(p.id)),
        };
        if !focus_lost {
            return None;
        }
        let next = focused_split
            .and_then(|gid| self.groups.get(&gid))
            .and_then(|g| g.active_pane_id)
            .or_else(|| {
                let here = self.panes.iter().map(|p| p.id);
                let here: Vec<u32> = here.filter(|&pid| !self.is_elsewhere(pid)).collect();
                self.most_recent_of(&here, allowed)
            });
        self.active_pane_id = next;
        if let Some(gid) = next.and_then(|pid| self.group_of(pid)) {
            self.focused_group_id = gid;
            if let (Some(pid), Some(group)) = (next, self.groups.get_mut(&gid)) {
                group.activate(pid);
            }
        }
        next
    }
}

impl App {
    /// Remove the `closing` tabs from the panes and splits by the rule
    /// above. Returns the tab to focus once their sessions are cleaned up
    /// (pass it to [`App::focus_after_tabs_closed`]).
    pub(super) fn remove_closing_tabs(&mut self, closing: &[u32]) -> Option<u32> {
        let allowed = self.tab_cycle_candidates();
        self.pane_state.remove_tabs(closing, &allowed)
    }

    /// The end of every close, after the closed sessions are gone: focus
    /// `next` when the focus had to move, and keep the active session one
    /// that still runs (the terminal used last, else the first session).
    pub(super) fn focus_after_tabs_closed(&mut self, next: Option<u32>) {
        if let Some(pane_id) = next {
            self.activate_pane(pane_id);
            self.sync_active_group_from_pane(pane_id);
        }
        let active_runs = self
            .session_state
            .active_id
            .is_some_and(|sid| self.session_state.find(sid).is_some());
        if !active_runs {
            self.session_state.active_id = self
                .last_used_terminal_session()
                .or_else(|| self.first_session_without_window());
            self.update_is_active_flags();
        }
    }

    /// The first session, unless its tab is in another window.
    fn first_session_without_window(&self) -> Option<u32> {
        let first = self.session_state.sessions.first()?.id;
        let tab = self.pane_state.terminal_pane_of(first);
        (!tab.is_some_and(|pane_id| self.pane_state.is_elsewhere(pane_id))).then_some(first)
    }

    /// The session of this window's terminal tab used last.
    fn last_used_terminal_session(&self) -> Option<u32> {
        self.pane_state
            .panes
            .iter()
            .filter_map(|p| match p.content {
                PaneContent::Terminal(sid)
                    if self.session_state.find(sid).is_some()
                        && !self.pane_state.is_elsewhere(p.id) =>
                {
                    Some((p.last_active_at, p.id, sid))
                }
                _ => None,
            })
            .max()
            .map(|(_, _, sid)| sid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::{PaneContent, PaneEntry};
    use crate::editor_group::{EditorGroup, GroupNode};
    use crate::pane_tree::SplitDir;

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

    /// Split 1 shows tabs 1, 2, 3 (3 in front, focused); split 2 shows 4, 5
    /// (5 in front). Used last, newest first: 3, 5, 1, 4, 2.
    fn two_splits() -> PaneState {
        let mut ps = PaneState::new();
        ps.panes = [(1, 30), (2, 10), (3, 50), (4, 20), (5, 40)]
            .into_iter()
            .map(|(id, t)| pane(id, t))
            .collect();
        for (gid, tabs, front) in [(1, vec![1, 2, 3], 3), (2, vec![4, 5], 5)] {
            ps.groups.insert(
                gid,
                EditorGroup {
                    id: gid,
                    pane_ids: tabs,
                    active_pane_id: Some(front),
                    info_bar: None,
                },
            );
        }
        ps.group_layout = GroupNode::Split {
            split_id: 1,
            dir: SplitDir::Horizontal,
            ratio: 0.5,
            a: Box::new(GroupNode::Leaf { group_id: 1 }),
            b: Box::new(GroupNode::Leaf { group_id: 2 }),
        };
        ps.focused_group_id = 1;
        ps.active_pane_id = Some(3);
        ps.next_group_id = 3;
        ps.next_split_id = 2;
        ps
    }

    fn front(ps: &PaneState, gid: GroupId) -> Option<u32> {
        ps.groups[&gid].active_pane_id
    }

    #[test]
    fn closing_the_focused_tab_shows_the_split_tab_used_last_not_its_neighbour() {
        let mut ps = two_splits();
        // Tab 3's neighbour by position is 2; 1 was used more recently.
        assert_eq!(ps.remove_tabs(&[3], &[]), Some(1));
        assert_eq!(front(&ps, 1), Some(1));
        assert_eq!(ps.active_pane_id, Some(1));
        assert_eq!(ps.focused_group_id, 1);
        // The other split is untouched.
        assert_eq!(front(&ps, 2), Some(5));
    }

    #[test]
    fn closing_the_last_tab_of_the_focused_split_goes_to_the_tab_used_last() {
        let mut ps = two_splits();
        ps.focused_group_id = 2;
        ps.active_pane_id = Some(5);
        ps.panes
            .iter_mut()
            .find(|p| p.id == 5)
            .unwrap()
            .last_active_at = 60;
        ps.remove_tabs(&[4], &[]);
        // Split 2 now holds only 5; closing it collapses the split.
        assert_eq!(ps.remove_tabs(&[5], &[]), Some(3));
        assert!(!ps.groups.contains_key(&2));
        assert_eq!(ps.group_layout.group_ids(), vec![1]);
        assert_eq!(ps.focused_group_id, 1);
        assert_eq!(ps.active_pane_id, Some(3));
    }

    #[test]
    fn the_tab_used_last_comes_to_the_front_of_its_split() {
        let mut ps = two_splits();
        // Three splits: tab 1 alone in split 3, focused. Tab 4, hidden
        // behind 5 in split 2, was used just before it.
        ps.leave_group(1, 1, &[]);
        let g3 = ps.split_off_for_test(1);
        ps.focused_group_id = g3;
        ps.active_pane_id = Some(1);
        ps.panes
            .iter_mut()
            .find(|p| p.id == 1)
            .unwrap()
            .last_active_at = 90;
        ps.panes
            .iter_mut()
            .find(|p| p.id == 4)
            .unwrap()
            .last_active_at = 80;
        assert_eq!(ps.remove_tabs(&[1], &[]), Some(4));
        assert_eq!(ps.focused_group_id, 2);
        assert_eq!(front(&ps, 2), Some(4));
    }

    #[test]
    fn closing_an_unfocused_tab_leaves_the_focus_alone() {
        let mut ps = two_splits();
        // The front tab of the other split (e.g. its ✖, or its shell exited).
        assert_eq!(ps.remove_tabs(&[5], &[]), None);
        assert_eq!(ps.active_pane_id, Some(3));
        assert_eq!(ps.focused_group_id, 1);
        assert_eq!(front(&ps, 2), Some(4));
        // A tab hidden in the focused split.
        assert_eq!(ps.remove_tabs(&[2], &[]), None);
        assert_eq!(ps.active_pane_id, Some(3));
        assert_eq!(front(&ps, 1), Some(3));
    }

    #[test]
    fn closing_an_unfocused_split_last_tab_leaves_the_focus_alone() {
        let mut ps = two_splits();
        ps.remove_tabs(&[4], &[]);
        assert_eq!(ps.remove_tabs(&[5], &[]), None);
        assert_eq!(ps.group_layout.group_ids(), vec![1]);
        assert_eq!(ps.active_pane_id, Some(3));
        assert_eq!(ps.focused_group_id, 1);
    }

    #[test]
    fn closing_several_tabs_skips_every_closing_one() {
        let mut ps = two_splits();
        // 3 and 1 close together: 2 is all split 1 has left.
        assert_eq!(ps.remove_tabs(&[3, 1], &[]), Some(2));
        assert_eq!(front(&ps, 1), Some(2));
        // The whole focused split closes: the tab used last elsewhere.
        assert_eq!(ps.remove_tabs(&[2], &[]), Some(5));
        assert_eq!(ps.focused_group_id, 2);
    }

    #[test]
    fn tabs_the_list_shows_win_over_hidden_ones() {
        let mut ps = two_splits();
        // Only 2 and 4 pass the session list's filters.
        assert_eq!(ps.remove_tabs(&[3], &[2, 4]), Some(2));
        ps.remove_tabs(&[1], &[2, 4]);
        // Split 1 is down to 2; closing it goes to 4, not the newer 5.
        assert_eq!(ps.remove_tabs(&[2], &[2, 4]), Some(4));
        assert_eq!(front(&ps, 2), Some(4));
    }

    #[test]
    fn hidden_tabs_are_still_chosen_when_nothing_shown_is_left() {
        let mut ps = two_splits();
        assert_eq!(ps.remove_tabs(&[3], &[99]), Some(1));
    }

    #[test]
    fn ties_go_to_a_shown_tab_then_the_newer_one() {
        let mut ps = two_splits();
        for p in &mut ps.panes {
            p.last_active_at = 0;
        }
        // Neither 1 nor 2 is shown: the newer one.
        assert_eq!(ps.remove_tabs(&[3], &[]), Some(2));
        // Split 1 gone: 4, which split 2 shows, over the newer 5.
        ps.groups.get_mut(&2).unwrap().active_pane_id = Some(4);
        ps.remove_tabs(&[1, 2], &[]);
        assert_eq!(ps.active_pane_id, Some(4));
        assert_eq!(front(&ps, 2), Some(4));
    }

    #[test]
    fn closing_everything_leaves_no_focus() {
        let mut ps = two_splits();
        assert_eq!(ps.remove_tabs(&[1, 2, 3, 4, 5], &[]), None);
        assert!(ps.panes.is_empty());
        assert_eq!(ps.active_pane_id, None);
    }

    #[test]
    fn a_stale_focus_is_replaced() {
        let mut ps = two_splits();
        ps.active_pane_id = Some(99);
        assert_eq!(ps.remove_tabs(&[2], &[]), Some(3));
        ps.active_pane_id = None;
        assert_eq!(ps.remove_tabs(&[4], &[]), Some(3));
    }

    #[test]
    fn unknown_tabs_change_nothing() {
        let mut ps = two_splits();
        assert_eq!(ps.remove_tabs(&[42], &[]), None);
        assert_eq!(ps.panes.len(), 5);
        assert_eq!(front(&ps, 1), Some(3));
        assert_eq!(front(&ps, 2), Some(5));
    }

    #[test]
    fn a_tab_in_no_split_still_closes() {
        let mut ps = two_splits();
        ps.panes.push(pane(6, 99));
        ps.active_pane_id = Some(6);
        assert_eq!(ps.remove_tabs(&[6], &[]), Some(3));
        assert_eq!(ps.panes.len(), 5);
    }

    #[test]
    fn leaving_a_split_shows_its_tab_used_last() {
        let mut ps = two_splits();
        assert!(!ps.leave_group(1, 3, &[]));
        assert_eq!(front(&ps, 1), Some(1));
        // A hidden tab leaving keeps the front as it is.
        assert!(!ps.leave_group(1, 2, &[]));
        assert_eq!(front(&ps, 1), Some(1));
        assert!(ps.leave_group(1, 1, &[]));
        assert!(!ps.groups.contains_key(&1));
        assert!(!ps.leave_group(7, 1, &[]));
    }

    impl PaneState {
        /// Put `pane_id`, in no split, into a new split beside split 2.
        fn split_off_for_test(&mut self, pane_id: u32) -> GroupId {
            let gid = self.create_group(pane_id);
            let split_id = self.next_split_id;
            self.next_split_id += 1;
            self.group_layout
                .split_group(2, gid, split_id, SplitDir::Vertical, false);
            gid
        }
    }
}
