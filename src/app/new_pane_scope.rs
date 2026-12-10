//! Where a new tab belongs, so the session list still shows it.
//!
//! The session list hides tabs outside its workspace and label filters, and
//! once the tab in front is hidden the split shows the first one that is
//! not (`App::ensure_active_pane_visible`). A new tab made outside the
//! filters therefore vanished the frame it was made and an older tab came
//! to the front: New File… "opened an existing session". Every new tab
//! (terminal, duplicate, untitled buffer) is made in this scope.

use std::path::PathBuf;

use super::labels::LabelId;
use super::pane::{text_hash, FileEditorState, PaneContent, PaneEntry};

/// The workspace and labels a new tab is made with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NewPaneScope {
    /// The workspace the tab is opened in (`None` = Other).
    pub(super) workspace_id: Option<u64>,
    pub(super) labels: Vec<LabelId>,
}

impl NewPaneScope {
    /// The session list's filters first: a workspace filter, Other
    /// included, names the workspace; without one the tab joins the active
    /// workspace. A label filter gives the tab that label.
    pub(super) fn from_filters(
        workspace_filter: Option<Option<u64>>,
        label_filter: Option<LabelId>,
        active_group: Option<u64>,
    ) -> Self {
        Self {
            workspace_id: workspace_filter.unwrap_or(active_group),
            labels: label_filter.into_iter().collect(),
        }
    }
}

/// A new, empty, never-saved editor buffer at `path`, in `scope`.
pub(super) fn untitled_file_pane(
    pane_id: u32,
    path: PathBuf,
    scope: NewPaneScope,
    now_millis: u64,
) -> PaneEntry {
    PaneEntry {
        id: pane_id,
        content: PaneContent::FileEditor(FileEditorState {
            path,
            content: String::new(),
            dirty: false,
            save_error: false,
            workspace_id: scope.workspace_id,
            show_preview: false,
            stale: false,
            loading: false,
            untitled: true,
            saved_text_hash: Some(text_hash("")),
        }),
        manual_width: None,
        last_size: (0, 0),
        labels: scope.labels,
        last_active_at: now_millis,
        workspace_id: scope.workspace_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::workspace::{Workspace, WorkspaceStore};

    const ALPHA: u64 = 1;
    const BETA: u64 = 2;
    const LABEL: LabelId = 7;
    const PANE: u32 = 9;

    fn store() -> WorkspaceStore {
        let ws = |id: u64, path: &str| Workspace {
            id,
            name: format!("ws-{id}"),
            path: PathBuf::from(path),
            color: [0, 0, 0],
            host_window_id: None,
            last_activated: 0,
        };
        WorkspaceStore {
            workspaces: vec![ws(ALPHA, "/projects/alpha"), ws(BETA, "/projects/beta")],
        }
    }

    fn shown(
        pane: &PaneEntry,
        workspace_filter: Option<Option<u64>>,
        label_filter: Option<LabelId>,
    ) -> bool {
        App::pane_matches_tab_filter(pane, &[], &store(), workspace_filter, label_filter)
    }

    /// The bug: New File… with the list filtered to another workspace than
    /// the active one (or to a label, or to Other) made a tab the filter hid.
    #[test]
    fn a_new_file_stays_in_view_under_every_filter() {
        let workspace_filters = [None, Some(None), Some(Some(ALPHA)), Some(Some(BETA))];
        let label_filters = [None, Some(LABEL)];
        let active_groups = [None, Some(ALPHA), Some(BETA)];
        // Outside every workspace (a folder of its own, or none yet).
        let dirs = [
            PathBuf::from("/tmp/Untitled-1"),
            PathBuf::from("Untitled-1"),
        ];
        for ws_filter in workspace_filters {
            for label_filter in label_filters {
                for active in active_groups {
                    for path in &dirs {
                        let scope = NewPaneScope::from_filters(ws_filter, label_filter, active);
                        let pane = untitled_file_pane(PANE, path.clone(), scope, 0);
                        assert!(
                            shown(&pane, ws_filter, label_filter),
                            "hidden: filter {ws_filter:?}/{label_filter:?}, \
                             active {active:?}, {path:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_new_file_in_the_filtered_workspaces_folder_stays_in_view() {
        let scope = NewPaneScope::from_filters(Some(Some(BETA)), None, Some(ALPHA));
        let pane = untitled_file_pane(PANE, "/projects/beta/src/Untitled-1".into(), scope, 0);
        assert!(shown(&pane, Some(Some(BETA)), None));
    }

    #[test]
    fn without_filters_the_active_workspace_is_used() {
        let scope = NewPaneScope::from_filters(None, None, Some(ALPHA));
        assert_eq!(
            scope,
            NewPaneScope {
                workspace_id: Some(ALPHA),
                labels: vec![]
            }
        );
    }

    #[test]
    fn the_other_filter_opens_in_other_not_the_active_workspace() {
        let scope = NewPaneScope::from_filters(Some(None), Some(LABEL), Some(ALPHA));
        assert_eq!(
            scope,
            NewPaneScope {
                workspace_id: None,
                labels: vec![LABEL]
            }
        );
    }

    #[test]
    fn an_untitled_buffer_is_empty_saved_and_in_its_scope() {
        let scope = NewPaneScope::from_filters(Some(Some(BETA)), Some(LABEL), None);
        let pane = untitled_file_pane(PANE, "Untitled-3".into(), scope, 1234);
        assert_eq!(
            (pane.id, pane.workspace_id, pane.last_active_at),
            (PANE, Some(BETA), 1234)
        );
        assert_eq!(pane.labels, vec![LABEL]);
        let PaneContent::FileEditor(ed) = &pane.content else {
            panic!("not an editor");
        };
        assert!(ed.untitled && !ed.dirty && ed.content.is_empty());
        assert_eq!(ed.workspace_id, Some(BETA));
        assert!(
            !ed.has_unsaved_changes(),
            "a new buffer has nothing to save"
        );
    }
}
