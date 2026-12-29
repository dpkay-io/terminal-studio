//! The right panel: what it is drawn with.

use crate::app::drag::DragState;
use crate::app::next_frame::NextFrame;
use crate::app::window_id;
use crate::file_search_worker::FileSearchWorker;
use crate::notes::NoteStore;
use crate::shortcuts::ShortcutRegistry;
use crate::workspace::WindowId;
use crate::workspace::WorkspaceStore;

/// The rest of the app the panel reads or changes while it is drawn.
pub(in crate::app) struct RightPanelParts<'a> {
    /// The window being drawn, for its widgets' ids.
    pub window: Option<&'a WindowId>,
    pub shortcuts: &'a ShortcutRegistry,
    pub workspaces: &'a WorkspaceStore,
    pub notes: &'a NoteStore,
    pub drag: &'a mut DragState,
    pub file_search: &'a FileSearchWorker,
    pub next_frame: &'a mut NextFrame,
}

impl RightPanelParts<'_> {
    pub(super) fn id(&self, base: &str) -> egui::Id {
        window_id(self.window, base)
    }
}
