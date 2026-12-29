//! What comes of the right panel. It is applied at two moments of the frame:
//! `apply_right_panel` before the panes are drawn, which hands back what has
//! to wait until they are (`OpenFromRightPanel`).

use std::path::PathBuf;

use crate::app::git_worker::GitPlace;
use crate::app::pane::{NoteEditorState, PaneContent, RightTab};
use crate::app::persistence::{push_recent_file, save_recent_files};
use crate::app::ui::git_panel::PanelAction;
use crate::app::ui::notes_header::NoteLinkAction;
use crate::app::workspace_ui::WorkspaceDialog;
use crate::app::App;

pub(in crate::app) enum RightPanelAction {
    /// The note of `key` was typed into.
    EditNote {
        key: Option<u64>,
        text: String,
    },
    NoteLink(NoteLinkAction),
    Tab(TabAction),
    SaveAsWorkspace(PathBuf),
    OpenFile(PathBuf),
    /// The Markdown file a tab shows, in a pane.
    OpenMarkdown(PathBuf),
    OpenNotesPane(Option<u64>),
    Git(PanelAction),
    OpenTerminalAt(PathBuf),
}

pub(in crate::app) enum TabAction {
    Choose(RightTab),
    CloseMarkdown(PathBuf),
    CloseAllMarkdown,
}

/// What is applied before the panes are drawn.
#[derive(Default)]
struct BeforePanes {
    note_text: Option<(Option<u64>, String)>,
    note_links: Vec<NoteLinkAction>,
    tabs: Vec<TabAction>,
    save_as_workspace: Option<PathBuf>,
}

/// What the panel asked to open or run, which waits until the panes are drawn.
#[derive(Default)]
pub(in crate::app) struct OpenFromRightPanel {
    file: Option<PathBuf>,
    /// A link clicked in a terminal asks for its file the same way.
    pub markdown: Option<PathBuf>,
    notes: Option<Option<u64>>,
    git: Vec<PanelAction>,
    terminal_at: Option<PathBuf>,
}

/// Which moment each action is for. Of two that ask for the same, the later
/// one counts.
fn by_moment(actions: Vec<RightPanelAction>) -> (BeforePanes, OpenFromRightPanel) {
    let mut now = BeforePanes::default();
    let mut later = OpenFromRightPanel::default();
    for action in actions {
        match action {
            RightPanelAction::EditNote { key, text } => now.note_text = Some((key, text)),
            RightPanelAction::NoteLink(action) => now.note_links.push(action),
            RightPanelAction::Tab(action) => now.tabs.push(action),
            RightPanelAction::SaveAsWorkspace(path) => now.save_as_workspace = Some(path),
            RightPanelAction::OpenFile(path) => later.file = Some(path),
            RightPanelAction::OpenMarkdown(path) => later.markdown = Some(path),
            RightPanelAction::OpenNotesPane(key) => later.notes = Some(key),
            RightPanelAction::Git(action) => later.git.push(action),
            RightPanelAction::OpenTerminalAt(path) => later.terminal_at = Some(path),
        }
    }
    (now, later)
}

impl App {
    /// Call before the panes are drawn, also when the panel is hidden: note
    /// files picked for a link are taken in here.
    pub(in crate::app) fn apply_right_panel(
        &mut self,
        actions: Vec<RightPanelAction>,
        ctx: &egui::Context,
    ) -> OpenFromRightPanel {
        let (now, later) = by_moment(actions);
        if let Some((key, text)) = now.note_text {
            self.note_store.set(key, text);
        }
        self.run_note_link_actions(now.note_links, ctx);
        self.link_picked_note_files();
        for action in now.tabs {
            self.apply_right_tab(action);
        }
        if let Some(path) = now.save_as_workspace {
            if self.workspace_dialog.is_none() {
                self.workspace_dialog = Some(WorkspaceDialog::new(path, &self.workspace_store));
            }
        }
        later
    }

    fn apply_right_tab(&mut self, action: TabAction) {
        let view = &mut self.right_panel.view;
        match action {
            TabAction::Choose(tab) => view.tab = tab,
            TabAction::CloseMarkdown(path) => {
                if let Some(tabs) = view.md_tabs.get_mut(&self.active_group) {
                    tabs.remove(&path);
                }
                if view.tab == RightTab::Markdown(path) {
                    // Another of the Markdown tabs, else the files.
                    let next = view.md_tabs.get(&self.active_group);
                    let next = next.and_then(|tabs| tabs.iter().next().cloned());
                    view.tab = next.map_or(RightTab::Directory, RightTab::Markdown);
                }
            }
            TabAction::CloseAllMarkdown => {
                view.md_tabs.remove(&self.active_group);
                if matches!(view.tab, RightTab::Markdown(_)) {
                    view.tab = RightTab::Directory;
                }
            }
        }
    }

    /// After the panes are drawn: the files asked for, in the editor.
    pub(in crate::app) fn open_files_from_right_panel(
        &mut self,
        later: &mut OpenFromRightPanel,
        ctx: &egui::Context,
    ) {
        if let Some(path) = later.file.take() {
            let preview = self.default_editor_preview(&path);
            self.open_recent_file(path, preview, ctx);
        }
        if let Some(path) = later.markdown.take() {
            self.open_recent_file(path, true, ctx);
        }
    }

    fn open_recent_file(&mut self, path: PathBuf, preview: bool, ctx: &egui::Context) {
        push_recent_file(&mut self.recent_files, &path);
        save_recent_files(&self.recent_files);
        self.open_file_in_editor(path, preview, ctx);
    }

    /// After the panes are drawn: the notes in a pane, then what was asked
    /// for in the git panel of `place`.
    pub(in crate::app) fn open_notes_and_run_git_from_right_panel(
        &mut self,
        later: &mut OpenFromRightPanel,
        place: Option<&GitPlace>,
        ctx: &egui::Context,
    ) {
        if let Some(key) = later.notes.take() {
            self.open_notes_pane(key);
        }
        if let Some(place) = place {
            for action in later.git.drain(..) {
                self.run_git_action(action, place, ctx);
            }
        }
    }

    /// The tab already showing the note of `key`, else a new one.
    fn open_notes_pane(&mut self, key: Option<u64>) {
        let pane_id = self.pane_state.find_note_pane(key).unwrap_or_else(|| {
            let content = PaneContent::NoteEditor(NoteEditorState {
                workspace_id: key,
                show_preview: self.right_panel.view.notes_preview,
            });
            self.pane_state.add_tab(content, self.active_group)
        });
        self.activate_and_scroll_to_pane(pane_id);
    }

    /// After the panes are drawn, last: a terminal at a folder of the tree.
    pub(in crate::app) fn open_terminal_from_right_panel(&mut self, later: OpenFromRightPanel) {
        let Some(folder) = later.terminal_at else {
            return;
        };
        let content = PaneContent::DeferredTerminal {
            cwd: Some(folder),
            pending_command: None,
            saved_title: None,
            title_pinned: false,
            scrollback_file: None,
        };
        let pane_id = self.pane_state.add_tab(content, self.active_group);
        self.activate_and_scroll_to_pane(pane_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_action() -> Vec<RightPanelAction> {
        vec![
            RightPanelAction::OpenTerminalAt("/t".into()),
            RightPanelAction::Tab(TabAction::Choose(RightTab::GitDiff)),
            RightPanelAction::OpenFile("/f".into()),
            RightPanelAction::OpenMarkdown("/m.md".into()),
            RightPanelAction::OpenNotesPane(None),
            RightPanelAction::Git(PanelAction::Refresh),
            RightPanelAction::EditNote {
                key: Some(1),
                text: "n".into(),
            },
            RightPanelAction::NoteLink(NoteLinkAction::Unlink(Some(1))),
            RightPanelAction::SaveAsWorkspace("/w".into()),
            RightPanelAction::Tab(TabAction::CloseAllMarkdown),
        ]
    }

    #[test]
    fn what_opens_or_runs_waits_for_the_panes_and_the_rest_does_not() {
        let (now, later) = by_moment(every_action());
        assert_eq!(now.note_text, Some((Some(1), "n".to_string())));
        assert_eq!(now.note_links.len(), 1);
        assert!(matches!(
            now.tabs[..],
            [
                TabAction::Choose(RightTab::GitDiff),
                TabAction::CloseAllMarkdown
            ]
        ));
        assert_eq!(now.save_as_workspace, Some("/w".into()));
        assert_eq!(later.file, Some("/f".into()));
        assert_eq!(later.markdown, Some("/m.md".into()));
        assert_eq!(later.notes, Some(None));
        assert_eq!(later.git.len(), 1);
        assert_eq!(later.terminal_at, Some("/t".into()));
    }

    #[test]
    fn the_later_of_two_askings_counts() {
        let (_, later) = by_moment(vec![
            RightPanelAction::OpenFile("/one".into()),
            RightPanelAction::OpenFile("/two".into()),
        ]);
        assert_eq!(later.file, Some("/two".into()));
    }
}
