//! Duplicate: a new terminal like a tab, in that tab's split. The tab is the
//! one whose row or tab the menu was opened on, or the one in front (the
//! Duplicate button and shortcut).

use std::path::PathBuf;

use super::claude_session::is_claude_process;
use super::labels::LabelId;
use super::new_pane_scope::NewPaneScope;
use super::pane::{PaneContent, PaneEntry};
use super::run_again::command_to_run_again;
use super::split_terminal::{start_size, SIZE_NOT_DRAWN};
use super::App;
use crate::pty::foreground::ForegroundProcess;
use crate::pty::ShellKind;

/// The tab a Duplicate is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DuplicateOf {
    /// The tab in front.
    Front,
    Tab(u32),
}

/// What is read of the tab that is duplicated.
pub(super) trait TabSource {
    fn tab(&self, pane_id: u32) -> Option<&PaneEntry>;
    /// The shell that runs in the tab, else the one set as default.
    fn shell(&self, tab: &PaneEntry) -> ShellKind;
    /// The program running in a terminal.
    fn program(&self, session_id: u32) -> Option<ForegroundProcess>;
    /// Where the tab is at work, else its workspace's folder.
    fn folder(&self, tab: &PaneEntry) -> Option<PathBuf>;
    /// The workspace the tab is listed under.
    fn workspace(&self, tab: &PaneEntry) -> Option<u64>;
    /// The label the session list is filtered to.
    fn label_filter(&self) -> Option<LabelId>;
}

/// What the copy of a tab starts with.
#[derive(Debug)]
pub(super) struct TabCopy {
    /// The tab copied: the copy goes next to it.
    pub(super) of: u32,
    pub(super) shell: ShellKind,
    pub(super) folder: Option<PathBuf>,
    /// Typed into the new shell to start the tab's program again.
    pub(super) command: Option<String>,
    pub(super) scope: NewPaneScope,
}

/// The copy of `pane_id`'s tab; None when the tab is gone.
pub(super) fn copy_of(tabs: &impl TabSource, pane_id: u32) -> Option<TabCopy> {
    let tab = tabs.tab(pane_id)?;
    let shell = tabs.shell(tab);
    let program = match tab.content {
        PaneContent::Terminal(sid) => tabs.program(sid),
        _ => None,
    };
    Some(TabCopy {
        of: pane_id,
        command: program.and_then(|program| command_for_copy(&program, &shell)),
        folder: tabs.folder(tab),
        shell,
        scope: NewPaneScope {
            workspace_id: tabs.workspace(tab),
            labels: with_label(tab.labels.clone(), tabs.label_filter()),
        },
    })
}

/// `labels` with that of the list's filter: a tab the filter hides (the one
/// in front) has a copy it shows, and the filter stays.
fn with_label(mut labels: Vec<LabelId>, filter: Option<LabelId>) -> Vec<LabelId> {
    labels.extend(filter.filter(|label| !labels.contains(label)));
    labels
}

impl TabSource for App {
    fn tab(&self, pane_id: u32) -> Option<&PaneEntry> {
        self.pane_state.find(pane_id)
    }

    fn shell(&self, tab: &PaneEntry) -> ShellKind {
        self.shell_of(tab)
    }

    fn program(&self, session_id: u32) -> Option<ForegroundProcess> {
        self.workers.foreground_worker.get(session_id)
    }

    fn folder(&self, tab: &PaneEntry) -> Option<PathBuf> {
        self.pane_folder(tab)
            .or_else(|| self.workspace_path(self.workspace(tab)))
    }

    fn workspace(&self, tab: &PaneEntry) -> Option<u64> {
        Self::pane_group(&self.session_state.sessions, &self.workspace_store, tab)
    }

    fn label_filter(&self) -> Option<LabelId> {
        self.session_label_filter
    }
}

impl App {
    /// Opens the copy next to the tab copied, in its split, and in front.
    /// With no tab to copy, a new terminal.
    pub(super) fn duplicate(&mut self, of: DuplicateOf) {
        let asked = match of {
            DuplicateOf::Tab(pane_id) => Some(pane_id),
            DuplicateOf::Front => self.pane_state.active_pane_id,
        };
        let Some(asked) = asked else {
            let folder = self.workspace_path(self.new_pane_scope().workspace_id);
            self.spawn_terminal_pane(&self.configured_shell(), folder);
            return;
        };
        let Some(copy) = copy_of(self, asked) else {
            return;
        };
        let size = self.pane_state.find(copy.of).map(start_size);
        let (cols, rows) = size.unwrap_or(SIZE_NOT_DRAWN);
        let Some(sid) = self.spawn_session(&copy.shell, cols, rows, copy.folder) else {
            return;
        };
        if let Some(entry) = self.session_state.find_mut(sid) {
            entry.pending_command = copy.command;
        }
        let pane_id = self.add_terminal_pane(sid, (cols, rows), copy.scope, Some(copy.of));
        if let Some(group_id) = self.pane_state.group_of(copy.of) {
            self.pane_state.focused_group_id = group_id;
        }
        self.add_to_focused_split(pane_id, Some(copy.of));
    }
}

/// The line that starts `program` again in a copy of its terminal. Claude
/// Code starts anew, without the arguments that name its conversation.
fn command_for_copy(program: &ForegroundProcess, shell: &ShellKind) -> Option<String> {
    if !is_claude_process(&program.name, &program.cmdline) {
        return command_to_run_again(program, shell);
    }
    let name = program.name.to_lowercase();
    let is_the_program = name == "claude" || name == "claude.exe";
    Some(if is_the_program {
        program.name.clone()
    } else {
        "claude".to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const FRONT: u32 = 1;
    const OTHER_ROW: u32 = 2;
    const FILE: u32 = 3;
    const LABEL: LabelId = 7;

    struct Tabs {
        panes: Vec<PaneEntry>,
        programs: HashMap<u32, &'static str>,
        filter: Option<LabelId>,
    }

    impl TabSource for Tabs {
        fn tab(&self, pane_id: u32) -> Option<&PaneEntry> {
            self.panes.iter().find(|p| p.id == pane_id)
        }

        fn shell(&self, tab: &PaneEntry) -> ShellKind {
            match tab.id {
                FRONT => ShellKind::Zsh,
                OTHER_ROW => ShellKind::Fish,
                _ => ShellKind::Sh,
            }
        }

        fn program(&self, session_id: u32) -> Option<ForegroundProcess> {
            let name = self.programs.get(&session_id)?;
            Some(ForegroundProcess {
                name: (*name).to_owned(),
                cmdline: vec![(*name).to_owned()],
                args_known: true,
                pid: Some(session_id),
            })
        }

        fn folder(&self, tab: &PaneEntry) -> Option<PathBuf> {
            Some(PathBuf::from(format!("/folder/{}", tab.id)))
        }

        fn workspace(&self, tab: &PaneEntry) -> Option<u64> {
            Some(u64::from(tab.id))
        }

        fn label_filter(&self) -> Option<LabelId> {
            self.filter
        }
    }

    fn pane(id: u32, content: PaneContent, labels: Vec<LabelId>) -> PaneEntry {
        PaneEntry {
            id,
            content,
            manual_width: None,
            last_size: (80, 24),
            labels,
            last_active_at: 0,
            workspace_id: None,
        }
    }

    /// The front tab runs `top`; the other row runs `program`.
    fn tabs(program: Option<&'static str>) -> Tabs {
        let note = PaneContent::NoteEditor(crate::app::pane::NoteEditorState {
            workspace_id: None,
            show_preview: false,
        });
        let mut programs = HashMap::from([(10, "top")]);
        programs.extend(program.map(|p| (20, p)));
        Tabs {
            panes: vec![
                pane(FRONT, PaneContent::Terminal(10), vec![]),
                pane(OTHER_ROW, PaneContent::Terminal(20), vec![LABEL]),
                pane(FILE, note, vec![]),
            ],
            programs,
            filter: None,
        }
    }

    /// The bug: Duplicate in another row's menu copied the tab in front.
    #[test]
    fn a_rows_duplicate_is_of_that_rows_tab() {
        let copy = copy_of(&tabs(Some("htop")), OTHER_ROW).expect("the tab is there");
        assert_eq!(copy.of, OTHER_ROW);
        assert_eq!(copy.shell, ShellKind::Fish);
        assert_eq!(copy.folder, Some(PathBuf::from("/folder/2")));
        assert_eq!(copy.command.as_deref(), Some("htop"));
        assert_eq!(copy.scope.workspace_id, Some(2));
        assert_eq!(copy.scope.labels, vec![LABEL]);
    }

    /// The bug: the program of the tab in front was typed into the copy, and
    /// so started a second time.
    #[test]
    fn the_program_in_front_is_never_started_by_another_tabs_duplicate() {
        for of in [OTHER_ROW, FILE] {
            let copy = copy_of(&tabs(None), of).expect("the tab is there");
            assert_eq!(copy.command, None, "tab {of}");
        }
    }

    /// The bug: the copy of a tab the label filter hid was hidden too, and
    /// showing it took the filter off.
    #[test]
    fn the_copy_has_the_filtered_label_once() {
        for (of, expected) in [(FRONT, vec![LABEL]), (OTHER_ROW, vec![LABEL])] {
            let mut source = tabs(None);
            source.filter = Some(LABEL);
            let copy = copy_of(&source, of).expect("the tab is there");
            assert_eq!(copy.scope.labels, expected, "tab {of}");
        }
    }

    #[test]
    fn claude_starts_anew_and_a_gone_tab_has_no_copy() {
        let copy = copy_of(&tabs(Some("claude")), OTHER_ROW).expect("the tab is there");
        assert_eq!(copy.command.as_deref(), Some("claude"));
        assert!(copy_of(&tabs(None), 99).is_none());
    }
}
