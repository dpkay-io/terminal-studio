//! Feeds the window's left nav order (`NavOrder`) from the panes, once per
//! window frame, whether or not the left panel is drawn: ⌘1–9 read the same
//! order the list shows, so it has to be current while the list is hidden.

use super::ui::left_panel::list_sort::SessionSort;
use super::ui::left_panel::nav_order::{NavPane, SectionKey, NUMBERED_TAB_COUNT};
use super::ui::left_panel::sections;
use super::App;
use crate::editor_group::GroupId;
use fuzzy_matcher::skim::SkimMatcherV2;

/// The Time sorts keep no row in place: most recently used first.
pub(super) const TIME_STABLE_ROWS: usize = 0;

/// The section ⌘1–9 count through: the whole list while there is one split
/// (the list is drawn flat then), else the focused split's section.
fn numbered_section(has_splits: bool, focused: GroupId) -> Option<SectionKey> {
    has_splits.then_some(SectionKey::Group(focused))
}

impl App {
    /// One `NavPane` per pane, in `panes` order, into `out` (cleared first),
    /// each in the section the session list draws it under
    /// (`PaneState::pane_sections_into`).
    pub(super) fn nav_panes_into(&mut self, out: &mut Vec<NavPane>) {
        let mut sections = std::mem::take(&mut self.nav_sections_buf);
        self.pane_state.pane_sections_into(&mut sections);
        out.clear();
        out.extend(self.pane_state.panes.iter().map(|p| {
            NavPane {
                id: p.id,
                section: sections
                    .get(&p.id)
                    .copied()
                    .map_or(SectionKey::Other, SectionKey::Group),
                last_active_at: p.last_active_at,
            }
        }));
        self.nav_sections_buf = sections;
    }

    /// Bring this window's order up to date. Held when the pointer was over
    /// the list last frame; a hidden list never holds it.
    pub(super) fn refresh_nav_order(&mut self) {
        let hold = std::mem::take(&mut self.nav_list_hovered) && self.show_left_panel;
        let mut panes = std::mem::take(&mut self.nav_panes_buf);
        self.nav_panes_into(&mut panes);
        self.nav_order
            .refresh(&panes, self.settings.nav_stable_rows, hold);
        // The Time sort: one section, no rows kept in place.
        for pane in &mut panes {
            pane.section = SectionKey::Other;
        }
        self.session_time_order
            .refresh(&panes, TIME_STABLE_ROWS, hold);
        self.nav_panes_buf = panes;
    }

    /// Show the split view in this window's session list when this frame
    /// made a split or gave one a tab (`PaneState::take_split_change`); the
    /// user can pick another sort until the next such change. Called where
    /// a window's frame ends, so the change goes to the window that made it.
    pub(super) fn note_split_change(&mut self) {
        let changed = self.pane_state.take_split_change();
        if changed && self.session_sort != SessionSort::Splits {
            self.session_sort = SessionSort::Splits;
            self.save_session();
        }
    }

    /// Pane ids ⌘1–9 open, of the rows the session list shows (its text,
    /// workspace and label filters): under the Auto sort the focused
    /// split's rows in left nav order, under any other the focused split's
    /// tabs in their order (`SessionSort::numbers_follow_the_list`).
    pub(super) fn numbered_tab_targets(&self) -> Vec<u32> {
        let matcher = SkimMatcherV2::default();
        let shown = |id: u32| {
            self.pane_state
                .panes
                .iter()
                .position(|p| p.id == id)
                .is_some_and(|idx| self.pane_shown_in_list(idx, &matcher))
        };
        if !self.session_sort.numbers_follow_the_list() {
            let tabs = self
                .pane_state
                .groups
                .get(&self.pane_state.focused_group_id)
                .map(|g| g.pane_ids.as_slice())
                .unwrap_or_default();
            return tabs
                .iter()
                .copied()
                .filter(|&id| shown(id))
                .take(NUMBERED_TAB_COUNT)
                .collect();
        }
        let has_splits = !sections::section_labels(&self.pane_state.group_layout).is_empty();
        let section = numbered_section(has_splits, self.pane_state.focused_group_id);
        self.nav_order.numbered(section, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_counts_the_whole_list_without_splits() {
        assert_eq!(numbered_section(false, 4), None);
    }

    #[test]
    fn numbered_counts_the_focused_split_with_splits() {
        assert_eq!(numbered_section(true, 4), Some(SectionKey::Group(4)));
    }
}
