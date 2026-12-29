//! Saving what the editors asked to save in one frame. A new buffer has no
//! file yet: a system dialog, on its own thread, asks where it goes, and a
//! later frame writes it.

use std::path::PathBuf;

use std::sync::Arc;

use parking_lot::Mutex;

use crate::app::pane::{FileEditorState, PaneContent};
use crate::app::App;
use crate::util::StartThread as _;
use crate::workspace::WindowId;

/// A file chosen for a new buffer.
struct Answer {
    /// The window it was asked in (`None` = the main one), whose list is to
    /// show the tab once it is saved.
    window: Option<WindowId>,
    pane_id: u32,
    path: PathBuf,
}

/// The files chosen and not written yet.
#[derive(Clone, Default)]
pub(in crate::app) struct SaveAsAnswers(Arc<Mutex<Vec<Answer>>>);

impl SaveAsAnswers {
    fn add(&self, answer: Answer) {
        self.0.lock().push(answer);
    }

    /// Those for `window`. The main one also takes those of windows that have
    /// closed since: their tabs are in it now.
    fn take_for(
        &self,
        window: Option<&WindowId>,
        is_open: impl Fn(&WindowId) -> bool,
    ) -> Vec<Answer> {
        let is_for_it = |answer: &mut Answer| match (&answer.window, window) {
            (Some(asked), None) => !is_open(asked),
            (asked, window) => asked.as_ref() == window,
        };
        self.0.lock().extract_if(.., is_for_it).collect()
    }
}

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
    pub(in crate::app) fn save_files(&mut self, pane_ids: &[u32], ctx: &egui::Context) {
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
            self.ask_for_file(pane_id, name, start_dir, ctx.clone());
        }
    }

    fn ask_for_file(
        &self,
        pane_id: u32,
        name: String,
        start_dir: Option<PathBuf>,
        ctx: egui::Context,
    ) {
        let answers = self.save_as_answers.clone();
        let window = self.current_window_id.clone();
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
                    answers.add(Answer {
                        window,
                        pane_id,
                        path,
                    });
                    ctx.request_repaint();
                }
            });
        if let Err(e) = asked {
            log::error!("Could not ask where to save: {e}");
        }
    }

    /// Each window's frame: writes the new buffers a file was chosen for.
    pub(in crate::app) fn finish_save_as(&mut self) {
        let windows = &self.extra_windows;
        let is_open = |id: &WindowId| windows.iter().any(|w| w.id == *id);
        let answers = self
            .save_as_answers
            .take_for(self.current_window_id.as_ref(), is_open);
        for answer in answers {
            self.save_new_file(answer.pane_id, answer.path);
        }
    }

    fn save_new_file(&mut self, pane_id: u32, path: PathBuf) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_takes_its_own_answers_and_the_main_one_those_of_closed_windows() {
        let answers = SaveAsAnswers::default();
        let (open, closed) = (WindowId(1), WindowId(2));
        for (pane_id, window) in [
            (1, Some(&open)),
            (2, None),
            (3, Some(&closed)),
            (4, Some(&open)),
        ] {
            answers.add(Answer {
                window: window.cloned(),
                pane_id,
                path: "file.txt".into(),
            });
        }
        let take = |window: Option<&WindowId>| -> Vec<u32> {
            let mine = answers.take_for(window, |id| *id == open);
            mine.iter().map(|answer| answer.pane_id).collect()
        };
        assert_eq!(take(None), [2, 3]);
        assert_eq!(take(Some(&open)), [1, 4]);
        assert!(take(Some(&open)).is_empty());
    }
}
