//! What the right panel keeps. Each window has a view of its own
//! (`RightPanelView`, swapped with it); the rest is shared by all of them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::actions::TabAction;
use super::size::restored_right_panel_width;
use crate::app::folder_listings::FolderListings;
use crate::app::markdown_loads::MarkdownLoads;
use crate::app::markdown_texts::MarkdownTexts;
use crate::app::pane::RightTab;
use crate::app::persistence::{AppSession, SavedRightTab};
use crate::app::state::safe_ratio;
use crate::app::ui::debounce::Debouncer;
use crate::theme;

/// The share of the panel the notes of the main window take to begin with,
/// and what a saved one that can't be used becomes.
pub(in crate::app) const MAIN_NOTES_RATIO: f32 = 0.35;
/// The same for a further window that had nothing saved.
pub(in crate::app) const FURTHER_NOTES_RATIO: f32 = 0.30;

/// How long the words of a file search have to stay before it is asked for.
const SEARCH_SETTLE: Duration = Duration::from_millis(150);

/// One window's panel. The fields are saved under the names they had on
/// `App` (`persistence.rs`).
pub(in crate::app) struct RightPanelView {
    pub shown: bool,
    pub width: f32,
    pub tab: RightTab,
    /// The Markdown files each workspace shows as tabs.
    pub md_tabs: HashMap<Option<u64>, HashSet<PathBuf>>,
    pub notes_ratio: f32,
    pub notes_collapsed: bool,
    /// The notes show their Markdown preview.
    pub notes_preview: bool,
}

impl RightPanelView {
    pub(in crate::app) fn new(notes_ratio: f32) -> Self {
        Self {
            shown: true,
            width: theme::RIGHT_SIDEBAR_W,
            tab: RightTab::Directory,
            md_tabs: HashMap::new(),
            notes_ratio,
            notes_collapsed: false,
            notes_preview: false,
        }
    }

    /// Takes over what the last session saved of the main window's panel;
    /// its Markdown tabs are `group`'s.
    pub(in crate::app) fn restore(&mut self, saved: &mut AppSession, group: Option<u64>) {
        self.notes_ratio = safe_ratio(saved.notes_panel_ratio, MAIN_NOTES_RATIO);
        self.notes_collapsed = saved.notes_panel_collapsed;
        self.notes_preview = saved.notes_panel_preview;
        self.width = restored_right_panel_width(saved.right_panel_width);
        self.tab = match &saved.right_tab {
            SavedRightTab::Directory => RightTab::Directory,
            SavedRightTab::GitDiff => RightTab::GitDiff,
            SavedRightTab::Markdown(path) => RightTab::Markdown(path.clone()),
        };
        let tabs: HashSet<PathBuf> = std::mem::take(&mut saved.shown_md_tabs)
            .into_iter()
            .collect();
        if !tabs.is_empty() {
            self.md_tabs.insert(group, tabs);
        }
    }

    /// What the tab strip asked for, in the window of workspace `group`.
    pub(super) fn apply_tab(&mut self, action: TabAction, group: Option<u64>) {
        match action {
            TabAction::Choose(tab) => self.tab = tab,
            TabAction::CloseMarkdown(path) => {
                if let Some(tabs) = self.md_tabs.get_mut(&group) {
                    tabs.remove(&path);
                }
                if self.tab == RightTab::Markdown(path) {
                    // Another of the Markdown tabs, else the files.
                    let next = self.md_tabs.get(&group);
                    let next = next.and_then(|tabs| tabs.iter().next().cloned());
                    self.tab = next.map_or(RightTab::Directory, RightTab::Markdown);
                }
            }
            TabAction::CloseAllMarkdown => {
                self.md_tabs.remove(&group);
                if matches!(self.tab, RightTab::Markdown(_)) {
                    self.tab = RightTab::Directory;
                }
            }
        }
    }

    pub(in crate::app) fn saved_tab(&self) -> SavedRightTab {
        match &self.tab {
            RightTab::Directory => SavedRightTab::Directory,
            RightTab::GitDiff => SavedRightTab::GitDiff,
            RightTab::Markdown(path) => SavedRightTab::Markdown(path.clone()),
        }
    }

    /// The Markdown tabs of every workspace, as the session keeps them.
    pub(in crate::app) fn saved_md_tabs(&self) -> Vec<PathBuf> {
        self.md_tabs.values().flatten().cloned().collect()
    }
}

pub(in crate::app) struct RightPanelState {
    /// The view of the window being drawn.
    pub view: RightPanelView,
    /// The words of the file search, and since when it waits for an answer.
    pub search_query: String,
    pub search_debouncer: Debouncer,
    pub search_changed_at: Instant,
    /// A file just revealed in the tree, fading out.
    pub reveal_highlight: Option<(PathBuf, Instant)>,
    /// What the open folders of the file tree hold.
    pub folder_listings: FolderListings,
    /// The text of the Markdown tabs, of every window.
    pub markdown_texts: MarkdownTexts,
    /// The Markdown files programs named, being read.
    pub markdown_loads: MarkdownLoads,
    /// The folder the panel was last on: its git state is asked for when it
    /// changes.
    pub followed_cwd: Option<PathBuf>,
}

impl Default for RightPanelState {
    fn default() -> Self {
        Self {
            view: RightPanelView::new(MAIN_NOTES_RATIO),
            search_query: String::new(),
            search_debouncer: Debouncer::new(SEARCH_SETTLE),
            search_changed_at: crate::clock::now(),
            reveal_highlight: None,
            folder_listings: Default::default(),
            markdown_texts: Default::default(),
            markdown_loads: Default::default(),
            followed_cwd: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_panel_comes_back_with_its_tabs_in_the_window_s_workspace() {
        let mut saved = AppSession {
            shown_md_tabs: vec![PathBuf::from("a.md")],
            right_tab: SavedRightTab::Markdown(PathBuf::from("a.md")),
            notes_panel_ratio: f32::NAN,
            notes_panel_collapsed: true,
            notes_panel_preview: true,
            ..Default::default()
        };
        let mut view = RightPanelView::new(FURTHER_NOTES_RATIO);
        view.restore(&mut saved, Some(7));
        assert_eq!(view.notes_ratio, MAIN_NOTES_RATIO, "not a number");
        assert!(view.notes_collapsed && view.notes_preview);
        assert!(matches!(view.saved_tab(), SavedRightTab::Markdown(_)));
        assert_eq!(view.saved_md_tabs(), [PathBuf::from("a.md")]);
        assert!(view.md_tabs.contains_key(&Some(7)));
    }

    #[test]
    fn a_session_without_markdown_tabs_adds_no_empty_set() {
        let mut view = RightPanelView::new(MAIN_NOTES_RATIO);
        view.restore(&mut AppSession::default(), Some(7));
        assert!(view.md_tabs.is_empty());
    }

    #[test]
    fn closing_the_markdown_tab_in_front_shows_another_one_then_the_files() {
        let mut view = RightPanelView::new(MAIN_NOTES_RATIO);
        let [a, b] = ["a.md", "b.md"].map(PathBuf::from);
        view.md_tabs
            .insert(None, HashSet::from([a.clone(), b.clone()]));
        view.apply_tab(TabAction::Choose(RightTab::Markdown(a.clone())), None);
        view.apply_tab(TabAction::CloseMarkdown(a), None);
        assert!(view.tab == RightTab::Markdown(b.clone()));
        view.apply_tab(TabAction::CloseMarkdown(b), None);
        assert!(view.tab == RightTab::Directory);
    }

    #[test]
    fn closing_all_markdown_tabs_leaves_the_other_workspaces_and_the_git_tab() {
        let mut view = RightPanelView::new(MAIN_NOTES_RATIO);
        let a = PathBuf::from("a.md");
        view.md_tabs.insert(None, HashSet::from([a.clone()]));
        view.md_tabs.insert(Some(1), HashSet::from([a]));
        view.tab = RightTab::GitDiff;
        view.apply_tab(TabAction::CloseAllMarkdown, None);
        assert!(view.tab == RightTab::GitDiff);
        assert!(!view.md_tabs.contains_key(&None));
        assert!(view.md_tabs.contains_key(&Some(1)));
    }
}
