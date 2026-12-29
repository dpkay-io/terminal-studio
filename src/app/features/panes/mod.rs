//! The splits once they are drawn: what drawing them collected, and what is
//! done with it, in the order a frame needs.
//!
//! It has no `view`, `Data` or list of actions of its own: the pane renderer
//! draws (`ui/pane_renderer.rs`) and fills [`PanesDrawn`], and what is done
//! with that changes sessions and the layout at once, so it is methods on
//! `App`.

mod context_actions;
mod focus_click;
mod layout_actions;
pub(in crate::app) mod pty_resize;
mod resize;

use crate::app::editor_texts::EditorTexts;
use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::next_frame::NextFrame;
use crate::app::ui::{PaneContextAction, SplitEdit};
use crate::app::App;
use crate::editor_group::GroupId;

/// What drawing the panes collected, all of it of one frame.
#[must_use = "what was asked for in the frame is lost unless `App::apply_panes_drawn` gets it"]
pub(in crate::app) struct PanesDrawn {
    /// Each editor's text, copied out as its text box was drawn.
    pub texts: EditorTexts,
    /// The split a click was in.
    pub clicked_split: Option<GroupId>,
    /// The editor tabs that asked to be saved.
    pub saves: Vec<u32>,
    /// The panes whose Markdown preview was toggled.
    pub preview_toggles: Vec<u32>,
    /// Where each pane's content was drawn.
    pub rects: Vec<(u32, egui::Rect)>,
    pub split_edits: Vec<SplitEdit>,
    pub context_actions: Vec<PaneContextAction>,
    /// The tab and split keys of this frame.
    pub keys: LayoutRequests,
    /// The size of a terminal cell in the font drawn with.
    pub cell: egui::Vec2,
    /// What was asked for before this frame; its keys win over it.
    asked_before: LayoutRequests,
}

impl PanesDrawn {
    /// Before the panes are drawn: takes what was asked of this frame, since
    /// drawing them asks for the next one.
    pub fn new(next_frame: &mut NextFrame) -> Self {
        Self {
            texts: EditorTexts::default(),
            clicked_split: None,
            saves: Vec::new(),
            preview_toggles: Vec::new(),
            rects: Vec::new(),
            split_edits: Vec::new(),
            context_actions: Vec::new(),
            keys: LayoutRequests::default(),
            cell: egui::Vec2::ZERO,
            asked_before: LayoutRequests {
                split: next_frame.split.take(),
                unsplit: next_frame.unsplit.take(),
                close_pane: std::mem::take(&mut next_frame.close_pane),
                activate_pane: None,
            },
        }
    }
}

impl App {
    /// Does what drawing the panes collected. The order matters: the layout
    /// first; then typed text, saves and closes, in that order, so a closing
    /// tab loses nothing; then the focus, so that a restored terminal it
    /// brings on screen starts in this frame; the terminals' sizes last.
    pub(in crate::app) fn apply_panes_drawn(&mut self, drawn: PanesDrawn, ctx: &egui::Context) {
        let asked = drawn.keys.over(drawn.asked_before);
        let asked_pane = asked.activate_pane;

        self.terminal.window.ime.end_frame();
        self.apply_split_edits(&drawn.split_edits);
        self.apply_layout_requests(asked, ctx);
        self.apply_tab_bar_actions();
        self.apply_pane_context_actions(drawn.context_actions);
        // What was typed, saved and chosen in this frame first: a tab asked
        // to close in the same one would drop it, without asking.
        self.apply_edited_texts(drawn.texts);
        self.save_files(&drawn.saves, ctx);
        self.run_asked_closes();
        self.focus_after_click(drawn.clicked_split, asked_pane);
        self.start_shown_restored_sessions(ctx);
        self.take_claude_ids();
        self.toggle_previews(&drawn.preview_toggles);
        self.resize_terminals(&drawn.rects, drawn.cell, ctx);
    }
}
