//! Each window's history of focused tabs, walked by Back and Forward like a
//! browser's (pure).

/// The most tabs a window's history holds; the oldest go first.
pub(super) const MAX_ENTRIES: usize = 200;

/// The tabs a window focused, oldest first, and where Back / Forward have
/// walked to. Fed once per window frame with the focused tab (`observe`);
/// a focus that Back or Forward moved to is already the entry under the
/// cursor, so it is not recorded again.
#[derive(Default, Debug, Clone)]
pub(super) struct FocusHistory {
    entries: Vec<u32>,
    /// The entry of the focused tab; 0 while `entries` is empty.
    cursor: usize,
}

impl FocusHistory {
    /// Records `focused` when it is a new focus: the tabs after the cursor
    /// (gone back from) are dropped, as in a browser.
    pub(super) fn observe(&mut self, focused: Option<u32>) {
        let Some(id) = focused else {
            return;
        };
        if self.current() == Some(id) {
            return;
        }
        self.entries.truncate(self.cursor + 1);
        self.entries.push(id);
        if self.entries.len() > MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.cursor = self.entries.len() - 1;
    }

    /// The nearest earlier tab that is `usable` and not the focused one;
    /// the cursor moves to it. `None` changes nothing.
    pub(super) fn back(&mut self, usable: impl Fn(u32) -> bool) -> Option<u32> {
        let i = self.earlier(&usable)?;
        self.cursor = i;
        Some(self.entries[i])
    }

    /// The nearest later tab (gone back from) that is `usable` and not the
    /// focused one; the cursor moves to it. `None` changes nothing.
    pub(super) fn forward(&mut self, usable: impl Fn(u32) -> bool) -> Option<u32> {
        let i = self.later(&usable)?;
        self.cursor = i;
        Some(self.entries[i])
    }

    pub(super) fn can_go_back(&self, usable: impl Fn(u32) -> bool) -> bool {
        self.earlier(&usable).is_some()
    }

    pub(super) fn can_go_forward(&self, usable: impl Fn(u32) -> bool) -> bool {
        self.later(&usable).is_some()
    }

    /// The nearest later entry `forward` would go to.
    fn later(&self, usable: &impl Fn(u32) -> bool) -> Option<usize> {
        let current = self.current();
        (self.cursor + 1..self.entries.len())
            .find(|&i| Self::target(self.entries[i], current, usable))
    }

    /// Drops the tabs that are `gone`. The cursor stays on its tab, or on
    /// the nearest earlier one left when its tab is gone; neighbours that
    /// become the same tab merge.
    pub(super) fn forget(&mut self, gone: impl Fn(u32) -> bool) {
        let mut kept: Vec<u32> = Vec::with_capacity(self.entries.len());
        let mut cursor = 0;
        for (i, &id) in self.entries.iter().enumerate() {
            if gone(id) {
                continue;
            }
            if kept.last() != Some(&id) {
                kept.push(id);
            }
            if i <= self.cursor {
                cursor = kept.len() - 1;
            }
        }
        self.entries = kept;
        self.cursor = cursor;
    }

    fn current(&self) -> Option<u32> {
        self.entries.get(self.cursor).copied()
    }

    fn earlier(&self, usable: &impl Fn(u32) -> bool) -> Option<usize> {
        let current = self.current();
        (0..self.cursor)
            .rev()
            .find(|&i| Self::target(self.entries[i], current, usable))
    }

    fn target(id: u32, current: Option<u32>, usable: &impl Fn(u32) -> bool) -> bool {
        Some(id) != current && usable(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: u32) -> bool {
        true
    }

    fn seen(ids: &[u32]) -> FocusHistory {
        let mut h = FocusHistory::default();
        for &id in ids {
            h.observe(Some(id));
        }
        h
    }

    #[test]
    fn back_walks_focus_order() {
        let mut h = seen(&[1, 2, 3]);
        assert_eq!(h.back(all), Some(2));
        assert_eq!(h.back(all), Some(1));
        assert_eq!(h.back(all), None);
    }

    #[test]
    fn forward_returns_after_back() {
        let mut h = seen(&[1, 2, 3]);
        h.back(all);
        h.back(all);
        assert_eq!(h.forward(all), Some(2));
        assert_eq!(h.forward(all), Some(3));
        assert_eq!(h.forward(all), None);
    }

    #[test]
    fn can_go_forward_only_after_going_back() {
        let mut h = seen(&[1, 2, 3]);
        assert!(!h.can_go_forward(all));
        h.back(all);
        assert!(h.can_go_forward(all));
        assert!(!h.can_go_forward(|id| id != 3), "3 is the only later tab");
        h.forward(all);
        assert!(!h.can_go_forward(all));
    }

    #[test]
    fn going_back_is_not_recorded() {
        let mut h = seen(&[1, 2, 3]);
        assert_eq!(h.back(all), Some(2));
        h.observe(Some(2));
        assert_eq!(h.forward(all), Some(3));
    }

    #[test]
    fn focusing_after_back_drops_forward() {
        let mut h = seen(&[1, 2, 3]);
        assert_eq!(h.back(all), Some(2));
        h.observe(Some(2));
        h.observe(Some(4));
        assert_eq!(h.forward(all), None);
        assert_eq!(h.back(all), Some(2));
        assert_eq!(h.back(all), Some(1));
    }

    #[test]
    fn skips_unusable_tabs() {
        let mut h = seen(&[1, 2, 3]);
        assert_eq!(h.back(|id| id != 2), Some(1));
    }

    #[test]
    fn nothing_to_go_back_to() {
        assert!(!FocusHistory::default().can_go_back(all));
        assert!(!seen(&[1]).can_go_back(all));
        assert!(seen(&[1, 2]).can_go_back(all));
        assert!(!seen(&[1, 2]).can_go_back(|id| id == 2));
    }

    #[test]
    fn no_repeats_or_none() {
        let mut h = FocusHistory::default();
        for focus in [Some(1), Some(1), None, Some(1), Some(2)] {
            h.observe(focus);
        }
        assert_eq!(h.back(all), Some(1));
        assert_eq!(h.back(all), None);
    }

    #[test]
    fn bounded() {
        let extra = 50;
        let mut h = FocusHistory::default();
        for id in 0..(MAX_ENTRIES + extra) as u32 {
            h.observe(Some(id));
        }
        let steps = std::iter::from_fn(|| h.back(all)).count();
        assert_eq!(steps, MAX_ENTRIES - 1);
    }

    #[test]
    fn forget_closed_tabs() {
        let mut h = seen(&[1, 2, 1, 3]);
        h.forget(|id| id == 1);
        assert_eq!(h.back(all), Some(2));
        assert_eq!(h.back(all), None);

        let mut h = seen(&[1, 2, 3]);
        assert_eq!(h.back(all), Some(2));
        h.observe(Some(2));
        h.forget(|id| id == 2);
        // The cursor goes to the nearest earlier tab left: 1.
        assert_eq!(h.back(all), None);
        assert_eq!(h.forward(all), Some(3));
        assert_eq!(h.back(all), Some(1));
    }

    #[test]
    fn forget_merges_neighbours_that_become_repeats() {
        let mut h = seen(&[1, 2, 1, 3]);
        h.forget(|id| id == 2);
        // 1, 1, 3 → 1, 3
        assert_eq!(h.back(all), Some(1));
        assert_eq!(h.back(all), None);
    }

    #[test]
    fn failed_back_changes_nothing() {
        let mut h = seen(&[1, 2]);
        assert_eq!(h.back(|_| false), None);
        assert_eq!(h.back(all), Some(1));
    }

    #[test]
    fn current_tab_is_never_a_target() {
        // 1 → 2 → 1 with 2 hidden: the only earlier entry left is the
        // focused tab itself, so there is nothing to go back to.
        let mut h = seen(&[1, 2, 1]);
        assert!(!h.can_go_back(|id| id != 2));
        assert_eq!(h.back(|id| id != 2), None);
        assert_eq!(h.back(all), Some(2));
        assert_eq!(h.back(all), Some(1));
        assert_eq!(h.back(all), None);
    }
}
