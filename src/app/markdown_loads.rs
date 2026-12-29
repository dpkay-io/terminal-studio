//! Markdown files a terminal's program named, read on a thread for the right
//! panel of the window that terminal is in.

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;

use crate::workspace::WindowId;

/// A file read for a window.
struct Loaded {
    /// `None` = the main window.
    window: Option<WindowId>,
    path: PathBuf,
    text: String,
    workspace: Option<u64>,
}

/// The files read and not shown yet.
#[derive(Clone, Default)]
pub(super) struct MarkdownLoads(Arc<Mutex<Vec<Loaded>>>);

impl MarkdownLoads {
    /// Whether every file read has been shown.
    #[cfg(feature = "testkit")]
    pub(super) fn is_empty(&self) -> bool {
        self.0.lock().is_empty()
    }

    fn add(&self, loaded: Loaded) {
        self.0.lock().push(loaded);
    }

    /// Those for `window`, the first read first.
    fn take_for(&self, window: Option<&WindowId>) -> Vec<Loaded> {
        let mut waiting = self.0.lock();
        if waiting.is_empty() {
            return Vec::new();
        }
        let all = std::mem::take(&mut *waiting);
        let (mine, others) = all
            .into_iter()
            .partition(|loaded| loaded.window.as_ref() == window);
        *waiting = others;
        mine
    }

    /// Drops those for windows that closed.
    fn keep_only(&self, is_open: impl Fn(&WindowId) -> bool) {
        self.0
            .lock()
            .retain(|loaded| loaded.window.as_ref().is_none_or(&is_open));
    }
}

impl super::App {
    /// Reads `path` for the right panel of the window being drawn.
    pub(super) fn load_named_markdown(&self, path: PathBuf, ctx: &egui::Context) {
        let window = self.current_window_id.clone();
        let workspace = self.active_group;
        let loads = self.right_panel.markdown_loads.clone();
        let ctx = ctx.clone();
        crate::util::spawn_tracked(move || {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            loads.add(Loaded {
                window,
                path,
                text,
                workspace,
            });
            ctx.request_repaint();
        });
    }

    /// Each window's frame: shows the files read for it.
    pub(super) fn show_named_markdown(&mut self) {
        let window = self.current_window_id.clone();
        for loaded in self.right_panel.markdown_loads.take_for(window.as_ref()) {
            let Loaded {
                path,
                text,
                workspace,
                ..
            } = loaded;
            self.right_panel.markdown_texts.set(path.clone(), text);
            self.right_panel
                .view
                .md_tabs
                .entry(workspace)
                .or_default()
                .insert(path.clone());
            self.right_panel.view.shown = true;
            self.right_panel.view.tab = super::pane::RightTab::Markdown(path);
        }
        if window.is_none() {
            let windows = &self.extra_windows;
            self.right_panel
                .markdown_loads
                .keep_only(|id| windows.iter().any(|w| w.id == *id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(window: Option<&WindowId>, name: &str) -> Loaded {
        Loaded {
            window: window.cloned(),
            path: PathBuf::from(name),
            text: String::new(),
            workspace: None,
        }
    }

    fn names(loaded: Vec<Loaded>) -> Vec<String> {
        loaded
            .iter()
            .map(|l| l.path.display().to_string())
            .collect()
    }

    /// The main window took them all, so a file named in another window got
    /// its tab in the wrong one.
    #[test]
    fn each_window_takes_its_own_files_in_order() {
        let window = WindowId(7);
        let loads = MarkdownLoads::default();
        loads.add(loaded(None, "a.md"));
        loads.add(loaded(Some(&window), "b.md"));
        loads.add(loaded(None, "c.md"));
        assert_eq!(names(loads.take_for(None)), ["a.md", "c.md"]);
        assert_eq!(names(loads.take_for(Some(&window))), ["b.md"]);
        assert!(loads.take_for(Some(&window)).is_empty());
    }

    #[test]
    fn a_closed_windows_files_are_dropped() {
        let window = WindowId(7);
        let loads = MarkdownLoads::default();
        loads.add(loaded(Some(&window), "gone.md"));
        loads.add(loaded(None, "main.md"));
        loads.keep_only(|_| false);
        assert!(loads.take_for(Some(&window)).is_empty());
        assert_eq!(names(loads.take_for(None)), ["main.md"]);
    }
}
