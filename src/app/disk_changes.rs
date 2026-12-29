//! What the watcher saw change on disk, taken to those that show it: the file
//! tree, the open files and the Markdown tabs of the right panel.

use std::path::{Path, PathBuf};

use super::pane::PaneContent;
use super::watcher::Changes;

impl super::App {
    pub(super) fn take_in_changes(&mut self, changes: Changes, ctx: &egui::Context) {
        for folder in &changes.folders {
            self.right_panel.folder_listings.changed(folder);
        }
        if changes.missed_some {
            self.right_panel.folder_listings.all_changed();
        }
        for path in &changes.removed {
            self.close_markdown_tab(path);
        }
        for path in &changes.modified {
            self.right_panel.markdown_texts.changed(path, ctx);
            for pane in &mut self.pane_state.panes {
                if let PaneContent::FileEditor(editor) = &mut pane.content {
                    if editor.path == *path && !editor.dirty {
                        editor.stale = true;
                    }
                }
            }
        }
    }

    /// Each frame, with the main window's view in place: the texts read for
    /// the tabs, and those of closed ones dropped.
    pub(super) fn follow_markdown_files(&mut self, ctx: &egui::Context) {
        for missing in self.right_panel.markdown_texts.take_read(ctx) {
            self.close_markdown_tab(&missing);
        }
        let mut texts = std::mem::take(&mut self.right_panel.markdown_texts);
        texts.keep_only(|path| self.markdown_tabs().any(|tab| tab == path));
        self.right_panel.markdown_texts = texts;
    }

    /// The Markdown tabs of every window, with the main window's view in
    /// place.
    pub(super) fn markdown_tabs(&self) -> impl Iterator<Item = &PathBuf> {
        let others = self
            .extra_windows
            .iter()
            .map(|w| &w.view.right_panel.md_tabs);
        std::iter::once(&self.right_panel.view.md_tabs)
            .chain(others)
            .flat_map(|tabs| tabs.values().flatten())
    }

    /// Its file is gone.
    fn close_markdown_tab(&mut self, path: &Path) {
        let others = self
            .extra_windows
            .iter_mut()
            .map(|w| &mut w.view.right_panel.md_tabs);
        for tabs in std::iter::once(&mut self.right_panel.view.md_tabs).chain(others) {
            for tabs in tabs.values_mut() {
                tabs.remove(path);
            }
        }
    }
}
