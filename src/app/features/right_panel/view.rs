//! The right panel: what it is drawn with.

use crate::app::window_id;
use crate::shortcuts::ShortcutRegistry;
use crate::workspace::WindowId;

/// The rest of the app the panel reads or changes while it is drawn.
pub(in crate::app) struct RightPanelParts<'a> {
    /// The window being drawn, for its widgets' ids.
    pub window: Option<&'a WindowId>,
    pub shortcuts: &'a ShortcutRegistry,
}

impl RightPanelParts<'_> {
    pub(super) fn id(&self, base: &str) -> egui::Id {
        window_id(self.window, base)
    }
}
