//! The divider between two splits: a line that lights up on hover with its
//! grab dots, dragged to resize, and right-clicked for a menu that turns
//! the pair side by side ↔ top and bottom (`SplitEdit::Flip`).
//!
//! Drawing only reports what was asked (`SplitEdit`); the frame applies the
//! edits once every split is drawn (`App::apply_split_edits`).

use crate::editor_group::GroupNode;
use crate::pane_tree::SplitDir;
use crate::theme;

/// A change asked for on a divider this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum SplitEdit {
    /// Dragged: the share of the space the first (left / top) side takes.
    Resize { split_id: u32, ratio: f32 },
    /// Side by side becomes top and bottom, or the other way round.
    Flip { split_id: u32 },
}

/// The divider menu's entry: what the split becomes.
pub(in crate::app) fn flip_label(dir: SplitDir) -> &'static str {
    match dir {
        SplitDir::Horizontal => "Switch to Top and Bottom",
        SplitDir::Vertical => "Switch to Side by Side",
    }
}

/// Its hover text.
const FLIP_TOOLTIP: &str = "Keeps both tabs and their sizes";

/// The divider's hover text: what a drag and a right-click do.
const DIVIDER_TOOLTIP: &str = "Drag to resize \u{00b7} right-click to switch the layout";

/// A point's coordinate along the axis a divider of `dir` moves on.
fn along(dir: SplitDir, p: egui::Pos2) -> f32 {
    match dir {
        SplitDir::Horizontal => p.x,
        SplitDir::Vertical => p.y,
    }
}

/// The ratio that puts the divider of a split covering `rect` at `at`
/// (along its axis), kept so neither side gets narrower than a pane may
/// be. Broken input keeps `ratio`.
pub(in crate::app) fn ratio_at(dir: SplitDir, rect: egui::Rect, at: f32, ratio: f32) -> f32 {
    let (start, extent, min_pane) = match dir {
        SplitDir::Horizontal => (rect.min.x, rect.width(), theme::MIN_PANE_W),
        SplitDir::Vertical => (rect.min.y, rect.height(), theme::MIN_PANE_H),
    };
    if !extent.is_finite() || extent <= 0.0 || !at.is_finite() || !start.is_finite() {
        return ratio;
    }
    let min_ratio = (min_pane / extent).clamp(0.1, 0.4);
    ((at - start) / extent).max(min_ratio).min(1.0 - min_ratio)
}

/// Draw the divider of split `split_id` (`dir`, at `ratio`) in `div_rect`,
/// the split covering `rect`, and record a drag or a menu pick in `edits`.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 12")]
pub(in crate::app) fn split_divider(
    ui: &mut egui::Ui,
    split_id: u32,
    dir: SplitDir,
    ratio: f32,
    rect: egui::Rect,
    div_rect: egui::Rect,
    edits: &mut Vec<SplitEdit>,
) {
    let div_id = egui::Id::unique(("group_split_div", split_id));
    let div_resp = ui.interact(div_rect, div_id, egui::Sense::CLICK | egui::Sense::DRAG);
    let menu_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&div_resp));
    let is_active = div_resp.dragged() || div_resp.hovered() || menu_open;
    let anim_t = ui
        .ctx()
        .animate_bool_with_time(div_id.with("anim"), is_active, theme::ANIM_FAST);
    let t = theme::active();
    let drag_t =
        ui.ctx()
            .animate_bool_with_time(div_id.with("drag"), div_resp.dragged(), theme::ANIM_FAST);
    let line_width = theme::STROKE_THIN + (theme::STROKE_MEDIUM - theme::STROKE_THIN) * drag_t;
    let line_color = theme::lerp_color(t.border_subtle, t.border_focus, anim_t);
    let stroke = egui::Stroke::new(line_width, line_color);
    let center = div_rect.center();
    match dir {
        SplitDir::Horizontal => ui.painter().line_segment(
            [
                egui::pos2(center.x, div_rect.min.y),
                egui::pos2(center.x, div_rect.max.y),
            ],
            stroke,
        ),
        SplitDir::Vertical => ui.painter().line_segment(
            [
                egui::pos2(div_rect.min.x, center.y),
                egui::pos2(div_rect.max.x, center.y),
            ],
            stroke,
        ),
    };
    // Grab handle dots, along the line.
    if anim_t > 0.01 {
        let dot_color = theme::lerp_color(
            egui::Color32::TRANSPARENT,
            theme::lerp_color(t.overlay0, t.fg_secondary, anim_t),
            anim_t,
        );
        for i in [-1.0_f32, 0.0, 1.0] {
            let offset = i * theme::DOT_GAP;
            let dot = match dir {
                SplitDir::Horizontal => egui::pos2(center.x, center.y + offset),
                SplitDir::Vertical => egui::pos2(center.x + offset, center.y),
            };
            ui.painter().circle_filled(dot, theme::DOT_R, dot_color);
        }
    }

    // The divider follows the pointer, held where it was pressed: a drag
    // is only reported past egui's threshold (the divider also takes
    // clicks, for its menu), so adding up deltas would leave it behind.
    let grab_id = div_id.with("grab");
    if div_resp.drag_started() {
        let pressed_at = ui.input(|i| i.pointer.press_origin());
        let offset = pressed_at.map_or(0.0, |p| along(dir, p) - along(dir, center));
        ui.data_mut(|d| d.insert_temp(grab_id, offset));
    }
    if div_resp.dragged() {
        if let Some(pointer) = div_resp.interact_pointer_pos() {
            let offset = ui.data(|d| d.get_temp::<f32>(grab_id)).unwrap_or(0.0);
            let new_ratio = ratio_at(dir, rect, along(dir, pointer) - offset, ratio);
            edits.push(SplitEdit::Resize {
                split_id,
                ratio: new_ratio,
            });
        }
    }

    if div_resp.hovered() || div_resp.dragged() {
        ui.ctx().set_cursor_icon(match dir {
            SplitDir::Horizontal => egui::CursorIcon::ResizeHorizontal,
            SplitDir::Vertical => egui::CursorIcon::ResizeVertical,
        });
    }
    div_resp.context_menu(|ui| {
        if ui
            .button(flip_label(dir))
            .on_hover_text(FLIP_TOOLTIP)
            .clicked()
        {
            edits.push(SplitEdit::Flip { split_id });
            ui.close();
        }
    });
    // Not while dragging or with the menu open: it would sit over them.
    if !div_resp.dragged() && !menu_open {
        div_resp.on_hover_text_at_pointer(DIVIDER_TOOLTIP);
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

impl crate::app::App {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> GroupNode {
        GroupNode::Split {
            split_id: 7,
            dir: SplitDir::Horizontal,
            ratio: 0.3,
            a: Box::new(GroupNode::Leaf { group_id: 1 }),
            b: Box::new(GroupNode::Leaf { group_id: 2 }),
        }
    }

    /// The menu names what the split becomes, never what it is.
    #[test]
    fn the_menu_entry_names_the_other_layout() {
        assert_eq!(flip_label(SplitDir::Horizontal), "Switch to Top and Bottom");
        assert_eq!(flip_label(SplitDir::Vertical), "Switch to Side by Side");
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

    /// The ratio puts the divider where asked, along its own axis only,
    /// never where a pane would get too small; broken input changes nothing.
    #[test]
    fn the_ratio_puts_the_divider_where_asked_within_limits() {
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(1000.0, 500.0));
        let h = SplitDir::Horizontal;
        assert!((ratio_at(h, rect, 700.0, 0.5) - 0.6).abs() < 1e-6);
        assert!((ratio_at(SplitDir::Vertical, rect, 175.0, 0.5) - 0.25).abs() < 1e-6);
        assert!((ratio_at(h, rect, 99_999.0, 0.5) - 0.9).abs() < 1e-6);
        assert!((ratio_at(h, rect, -99_999.0, 0.5) - 0.1).abs() < 1e-6);
        // A small split: each side keeps a pane's minimum, up to 40 %.
        let small = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        assert!((ratio_at(h, small, 0.0, 0.5) - 0.2).abs() < 1e-6);
        let empty = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(0.0, 0.0));
        assert_eq!(ratio_at(h, empty, 10.0, 0.5), 0.5);
        assert_eq!(ratio_at(h, rect, f32::NAN, 0.5), 0.5);
    }

    /// A drag moves the divider with the pointer from the first frame it
    /// counts as a drag, keeping the spot it was grabbed at under the
    /// pointer: the movement before egui's drag threshold is not lost.
    #[test]
    fn a_drag_keeps_the_divider_under_the_pointer() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let mut ratio = 0.5;
        // Grabbed 1 point right of the divider's centre (x = 400).
        let grab = egui::pos2(401.0, 300.0);
        let mut last = Vec::new();
        let frame = |events: Vec<egui::Event>, ratio: &mut f32| {
            let mut edits = Vec::new();
            let input = egui::RawInput {
                events,
                screen_rect: Some(rect),
                ..Default::default()
            };
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                let (_, div, _) = crate::pane_tree::split_rect(rect, SplitDir::Horizontal, *ratio);
                split_divider(ui, 7, SplitDir::Horizontal, *ratio, rect, div, &mut edits);
            });
            for edit in &edits {
                if let SplitEdit::Resize { ratio: r, .. } = edit {
                    *ratio = *r;
                }
            }
            edits
        };
        frame(vec![egui::Event::PointerMoved(grab)], &mut ratio);
        frame(
            vec![egui::Event::PointerButton {
                pos: grab,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            &mut ratio,
        );
        for x in [405.0, 420.0, 481.0] {
            last = frame(
                vec![egui::Event::PointerMoved(egui::pos2(x, 300.0))],
                &mut ratio,
            );
        }
        assert!(!last.is_empty(), "the drag resizes");
        // Pointer at 481, grabbed 1 right of centre: the centre is at 480.
        assert!((ratio - 0.6).abs() < 1e-4, "ratio {ratio}");
    }

    /// Right-click on the divider opens its menu; picking the entry asks
    /// for a flip of that split (real egui frames).
    #[test]
    fn right_click_on_the_divider_offers_the_flip() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let div = egui::Rect::from_center_size(egui::pos2(400.0, 300.0), egui::vec2(4.0, 600.0));
        let press = |button, pressed, at| egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let on_div = div.center();
        let mut edits = Vec::new();
        let frame = |events: Vec<egui::Event>, edits: &mut Vec<SplitEdit>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(rect),
                ..Default::default()
            };
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                split_divider(ui, 7, SplitDir::Horizontal, 0.5, rect, div, edits);
            });
        };
        frame(vec![egui::Event::PointerMoved(on_div)], &mut edits);
        frame(
            vec![press(egui::PointerButton::Secondary, true, on_div)],
            &mut edits,
        );
        frame(
            vec![press(egui::PointerButton::Secondary, false, on_div)],
            &mut edits,
        );
        frame(vec![], &mut edits);
        assert!(edits.is_empty(), "opening the menu changes nothing");
        // The menu's area, laid out last frame: its one entry fills it.
        let menu_id = egui::Id::unique(("group_split_div", 7_u32)).with("popup");
        let menu = ctx
            .memory(|m| m.area_rect(menu_id))
            .expect("the divider's menu is open");
        let entry = menu.center();
        frame(vec![egui::Event::PointerMoved(entry)], &mut edits);
        frame(
            vec![press(egui::PointerButton::Primary, true, entry)],
            &mut edits,
        );
        frame(
            vec![press(egui::PointerButton::Primary, false, entry)],
            &mut edits,
        );
        assert_eq!(edits, vec![SplitEdit::Flip { split_id: 7 }]);
        frame(vec![], &mut edits);
        assert!(
            ctx.memory(|m| m.area_rect(menu_id)).is_none()
                || !egui::Popup::is_id_open(&ctx, menu_id),
            "the menu closed"
        );
    }
}
