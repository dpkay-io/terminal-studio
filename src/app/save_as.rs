//! Saving what the editors asked to save in one frame. A new buffer has no
//! file yet: a system dialog, on its own thread, asks where it goes, and a
//! later frame writes it.

use std::path::PathBuf;

use super::pane::{FileEditorState, PaneContent};
use super::App;
use crate::util::StartThread as _;

/// Where the dialog's answer waits for the next frame: `(pane id, file)`.
const ANSWER: &str = "pending_save_as";
/// Offered for a buffer whose name can't be used.
const FALLBACK_NAME: &str = "untitled.txt";

impl App {
    fn file_editor(&self, pane_id: u32) -> Option<&FileEditorState> {
        match &self.pane_state.find(pane_id)?.content {
            PaneContent::FileEditor(editor) => Some(editor),
            _ => None,
        }
    }

    /// Saves these file tabs, asking for a file where there is none yet.
    pub(super) fn save_files(&mut self, pane_ids: &[u32], ctx: &egui::Context) {
        for &pane_id in pane_ids {
            let new = self.file_editor(pane_id).filter(|editor| editor.untitled);
            let Some(editor) = new else {
                self.save_file_pane(pane_id, None);
                continue;
            };
            let name = editor.path.file_name().and_then(|name| name.to_str());
            let name = name.unwrap_or(FALLBACK_NAME).to_owned();
            let start_dir = self.active_pane_cwd().or_else(|| {
                let workspace = self.workspace_store.find(self.active_group?)?;
                Some(workspace.path.clone())
            });
            ask_for_file(pane_id, name, start_dir, ctx.clone());
        }
    }

    /// Writes a new buffer to the file chosen for it, once it is.
    pub(super) fn finish_save_as(&mut self, ctx: &egui::Context) {
        let answer = ctx.data_mut(|d| d.remove_temp::<(u32, PathBuf)>(egui::Id::unique(ANSWER)));
        let Some((pane_id, path)) = answer else {
            return;
        };
        let preview = crate::util::is_markdown_path(&path) && self.md_prefer_preview;
        let Some(PaneContent::FileEditor(editor)) =
            self.pane_state.find_mut(pane_id).map(|p| &mut p.content)
        else {
            return;
        };
        if let Err(e) = std::fs::write(&path, &editor.content) {
            log::error!("Failed to save {}: {e}", path.display());
            editor.save_error = true;
            return;
        }
        editor.show_preview = preview;
        editor.path = path.clone();
        editor.untitled = false;
        editor.mark_saved();
        // Its folder decides its workspace from now on.
        if self.pane_state.active_pane_id == Some(pane_id) {
            self.let_filters_show(pane_id);
        }
        crate::app::persistence::push_recent_file(&mut self.recent_files, &path);
        crate::app::persistence::save_recent_files(&self.recent_files);
        self.save_session();
    }
}

fn ask_for_file(pane_id: u32, name: String, start_dir: Option<PathBuf>, ctx: egui::Context) {
    let asked = std::thread::Builder::new()
        .name("save-as-picker".into())
        .spawn_tracked(move || {
            let request = crate::desktop::SaveRequest {
                title: None,
                filter: None,
                start_in: start_dir,
                file_name: name,
            };
            if let Some(path) = crate::desktop::desktop().save_file(request) {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique(ANSWER), (pane_id, path)));
                ctx.request_repaint();
            }
        });
    if let Err(e) = asked {
        log::error!("Could not ask where to save: {e}");
    }
}
