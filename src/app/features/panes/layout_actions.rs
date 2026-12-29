//! What changes the layout of the splits once they are drawn.

use crate::app::close_guard::TabClose;
use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::ui::SplitEdit;
use crate::app::App;
use crate::editor_group::GroupNode;

impl LayoutRequests {
    /// These, over what was asked for `earlier`: what a frame's keys ask wins.
    pub(super) fn over(self, earlier: Self) -> Self {
        Self {
            split: self.split.or(earlier.split),
            unsplit: self.unsplit.or(earlier.unsplit),
            close_pane: self.close_pane || earlier.close_pane,
            activate_pane: self.activate_pane.or(earlier.activate_pane),
        }
    }
}

/// Apply `edit` to `layout`; whether its split was there. One for a split
/// no longer in `layout` (closed while its menu was open) changes nothing.
pub(in crate::app) fn apply_to_layout(layout: &mut GroupNode, edit: SplitEdit) -> bool {
    match edit {
        SplitEdit::Resize { split_id, ratio } => match layout.find_split_ratio_mut(split_id) {
            Some(r) => {
                *r = ratio;
                true
            }
            None => false,
        },
        SplitEdit::Flip { split_id } => layout.flip_split(split_id),
    }
}

impl App {
    /// Apply this frame's divider edits, once every split is drawn. A flip
    /// is saved at once (the layout is part of the session); the terminals
    /// follow their panes' new sizes as on any resize.
    pub(in crate::app) fn apply_split_edits(&mut self, edits: Vec<SplitEdit>) {
        let mut flipped = false;
        for edit in edits {
            if apply_to_layout(&mut self.pane_state.group_layout, edit) {
                flipped |= matches!(edit, SplitEdit::Flip { .. });
                continue;
            }
            // A split inside one tab (the older layout) can still be dragged.
            if let SplitEdit::Resize { split_id, ratio } = edit {
                if let Some(r) = self
                    .pane_state
                    .pane_trees
                    .values_mut()
                    .find_map(|tree| tree.find_split_ratio_mut(split_id))
                {
                    *r = ratio;
                }
            }
        }
        if flipped {
            log::debug!("split layout flipped");
            self.save_session();
        }
    }

    /// Splits, then unsplits, then closes the focused tab. The focus, which
    /// `activate_pane` asks for, comes after the panes' own requests
    /// (`focus_click.rs`).
    pub(super) fn apply_layout_requests(&mut self, asked: LayoutRequests, ctx: &egui::Context) {
        if let Some(dir) = asked.split {
            if let Some(beside) = self.pane_state.active_pane_id {
                self.split_beside(beside, dir, ctx);
            }
        }
        // Unsplit: a split's tabs join its neighbour, nothing is closed.
        if let Some(request) = asked.unsplit {
            self.apply_unsplit(request);
            ctx.request_repaint();
        }
        if asked.close_pane {
            if let Some(pane_id) = self.pane_state.active_pane_id {
                self.request_close_tab(pane_id, TabClose::Pane);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::unsplit::Unsplit;
    use crate::pane_tree::SplitDir;

    #[test]
    fn a_frames_keys_win_over_what_was_asked_before_it() {
        let earlier = || LayoutRequests {
            split: Some(SplitDir::Horizontal),
            unsplit: Some(Unsplit::All),
            close_pane: true,
            activate_pane: Some(1),
        };
        let kept = LayoutRequests::default().over(earlier());
        assert_eq!(kept.split, Some(SplitDir::Horizontal));
        assert_eq!(kept.unsplit, Some(Unsplit::All));
        assert!(kept.close_pane);
        assert_eq!(kept.activate_pane, Some(1));

        let keys = LayoutRequests {
            split: Some(SplitDir::Vertical),
            unsplit: Some(Unsplit::Split(4)),
            close_pane: false,
            activate_pane: Some(2),
        };
        let won = keys.over(earlier());
        assert_eq!(won.split, Some(SplitDir::Vertical));
        assert_eq!(won.unsplit, Some(Unsplit::Split(4)));
        assert!(won.close_pane, "a close asked for is never taken back");
        assert_eq!(won.activate_pane, Some(2));
    }

    fn pair() -> GroupNode {
        GroupNode::Split {
            split_id: 7,
            dir: SplitDir::Horizontal,
            ratio: 0.3,
            a: Box::new(GroupNode::Leaf { group_id: 1 }),
            b: Box::new(GroupNode::Leaf { group_id: 2 }),
        }
    }

    /// A flip turns side by side into top and bottom and back, keeping
    /// both sides, their order and the size the first one had.
    #[test]
    fn a_flip_switches_the_layout_and_keeps_tabs_and_sizes() {
        let mut layout = pair();
        assert!(apply_to_layout(
            &mut layout,
            SplitEdit::Flip { split_id: 7 }
        ));
        let GroupNode::Split {
            dir, ratio, a, b, ..
        } = &layout
        else {
            panic!("still a split");
        };
        assert_eq!(*dir, SplitDir::Vertical);
        assert_eq!(*ratio, 0.3);
        assert_eq!((a.first_group_id(), b.first_group_id()), (1, 2));
        assert!(apply_to_layout(
            &mut layout,
            SplitEdit::Flip { split_id: 7 }
        ));
        assert!(matches!(
            layout,
            GroupNode::Split {
                dir: SplitDir::Horizontal,
                ..
            }
        ));
    }

    #[test]
    fn a_resize_sets_the_ratio() {
        let mut layout = pair();
        assert!(apply_to_layout(
            &mut layout,
            SplitEdit::Resize {
                split_id: 7,
                ratio: 0.6
            }
        ));
        assert!(matches!(layout, GroupNode::Split { ratio, .. } if ratio == 0.6));
    }

    /// A split closed while its menu was open: nothing changes.
    #[test]
    fn an_edit_for_a_split_that_is_gone_does_nothing() {
        let mut layout = pair();
        for edit in [
            SplitEdit::Flip { split_id: 99 },
            SplitEdit::Resize {
                split_id: 99,
                ratio: 0.9,
            },
        ] {
            assert!(!apply_to_layout(&mut layout, edit));
        }
        assert!(matches!(
            layout,
            GroupNode::Split {
                dir: SplitDir::Horizontal,
                ratio,
                ..
            } if ratio == 0.3
        ));
        let mut leaf = GroupNode::Leaf { group_id: 1 };
        assert!(!apply_to_layout(&mut leaf, SplitEdit::Flip { split_id: 7 }));
    }
}
