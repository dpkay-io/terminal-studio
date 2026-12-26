//! What a shortcut, a menu or the command palette asked for that a window
//! does in its next frame, where the panels that do it are drawn.

use super::unsplit::Unsplit;
use crate::pane_tree::SplitDir;
use crate::pty::ShellKind;
use std::path::PathBuf;

/// Each window has its own (`WindowView`), so what is asked for in one never
/// happens in another.
#[derive(Default)]
pub(super) struct NextFrame {
    /// A new terminal.
    pub(super) spawn: Option<ShellKind>,
    pub(super) new_file: bool,
    pub(super) duplicate: bool,
    pub(super) split: Option<SplitDir>,
    pub(super) close_pane: bool,
    pub(super) unsplit: Option<Unsplit>,
    pub(super) open_workspace: Option<u64>,
    /// A file picked in the command palette.
    pub(super) open_file: Option<PathBuf>,
    /// The file to show in the directory tree: its folders open, itself lit
    /// up and scrolled to. Set by a pane switch or the shortcut, consumed
    /// once its entry is drawn.
    pub(super) reveal_file: Option<PathBuf>,
}
