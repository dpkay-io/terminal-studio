//! The divider between two splits: a line that lights up on hover with its
//! grab dots, dragged to resize, and right-clicked for a menu that turns
//! the pair side by side ↔ top and bottom (`SplitEdit::Flip`).
//!
//! Drawing only reports what was asked (`SplitEdit`); the frame applies the
//! edits once every split is drawn (`App::apply_split_edits`, in
//! `features/panes/layout_actions.rs`).

use crate::pane_tree::SplitDir;
use crate::theme;
use crate::ui_kit::{Axis, Divider, MenuItem};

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

/// The axis the divider of a split of `dir` moves on.
fn axis(dir: SplitDir) -> Axis {
    match dir {
        SplitDir::Horizontal => Axis::X,
        SplitDir::Vertical => Axis::Y,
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
    let divider = Divider::new(div_id, axis(dir)).show(ui, div_rect);
    if let Some(at) = divider.dragged_to {
        edits.push(SplitEdit::Resize {
            split_id,
            ratio: ratio_at(dir, rect, at, ratio),
        });
    }
    divider.response.context_menu(|ui| {
        let flip = MenuItem::new(flip_label(dir)).show(ui);
        if flip.on_hover_text(FLIP_TOOLTIP).clicked() {
            edits.push(SplitEdit::Flip { split_id });
            ui.close();
        }
    });
    // Not while dragging or with the menu open: it would sit over them.
    if !divider.response.dragged() && !divider.menu_open {
        divider.response.on_hover_text_at_pointer(DIVIDER_TOOLTIP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu names what the split becomes, never what it is.
    #[test]
    fn the_menu_entry_names_the_other_layout() {
        assert_eq!(flip_label(SplitDir::Horizontal), "Switch to Top and Bottom");
        assert_eq!(flip_label(SplitDir::Vertical), "Switch to Side by Side");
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
