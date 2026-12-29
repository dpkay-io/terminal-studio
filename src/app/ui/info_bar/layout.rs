//! Where everything in an info bar goes, and where the button that shows a
//! hidden one appears. Pure geometry.

use crate::theme;

const BTN_SIZE: f32 = 16.0;
const TOGGLE_ICON_SIZE: f32 = 14.0;

/// Hot zone, in reveal-button widths and heights, at the top-right of a pane
/// whose info bar is hidden. The reveal button only appears while the pointer
/// is inside it, so the button never sits on top of terminal text otherwise.
const REVEAL_ZONE_W_BUTTONS: f32 = 3.0;
const REVEAL_ZONE_H_BUTTONS: f32 = 2.0;

/// A button of the info bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarButton {
    Hide,
    Toggle,
    Close,
    Unsplit,
    SplitV,
    SplitH,
}

/// The buttons from the right edge.
const FROM_THE_RIGHT: [BarButton; 6] = [
    BarButton::Hide,
    BarButton::Toggle,
    BarButton::Close,
    BarButton::Unsplit,
    BarButton::SplitV,
    BarButton::SplitH,
];

/// Which stay when the split is too narrow for all, the first the longest.
const MOST_NEEDED: [BarButton; 6] = [
    BarButton::Close,
    BarButton::Unsplit,
    BarButton::Hide,
    BarButton::Toggle,
    BarButton::SplitV,
    BarButton::SplitH,
];

/// Where everything in one info bar goes. The buttons are right-aligned
/// ([`FROM_THE_RIGHT`]; unsplit only while there are splits), and those that
/// don't fit are left out. The text gets whatever is left of them, so it can
/// never run under a button however many there are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct InfoBarLayout {
    pub(super) text: egui::Rect,
    pub(super) hide: Option<egui::Rect>,
    pub(super) toggle: Option<egui::Rect>,
    pub(super) close: Option<egui::Rect>,
    pub(super) unsplit: Option<egui::Rect>,
    pub(super) split_v: Option<egui::Rect>,
    pub(super) split_h: Option<egui::Rect>,
}

pub(super) fn info_bar_layout(rect: egui::Rect, with_unsplit: bool) -> InfoBarLayout {
    let pad_x = theme::SP_4;
    let step = BTN_SIZE + theme::SP_1;
    // The last one needs no gap. A negative width fits none.
    let fits = ((rect.width() - pad_x * 2.0 + theme::SP_1) / step) as usize;
    let wanted = |button: &BarButton| with_unsplit || *button != BarButton::Unsplit;
    let kept = || MOST_NEEDED.into_iter().filter(wanted).take(fits);
    let size = egui::vec2(BTN_SIZE, BTN_SIZE);
    let btn_y = rect.center().y - BTN_SIZE / 2.0;
    let first_x = rect.max.x - pad_x - BTN_SIZE;
    let place = |button: BarButton| {
        let mut shown = FROM_THE_RIGHT
            .into_iter()
            .filter(|&button| kept().any(|b| b == button));
        let slot = shown.position(|b| b == button)?;
        let min = egui::pos2(first_x - step * slot as f32, btn_y);
        Some(egui::Rect::from_min_size(min, size))
    };
    let text_min_x = rect.min.x + pad_x;
    let buttons_min_x = rect.max.x - pad_x - step * kept().count() as f32 + theme::SP_1;
    // Never inverted, which egui would not draw correctly.
    let text_max_x = (buttons_min_x - theme::SP_2).max(text_min_x);
    InfoBarLayout {
        text: egui::Rect::from_min_max(
            egui::pos2(text_min_x, rect.min.y),
            egui::pos2(text_max_x, rect.max.y),
        ),
        hide: place(BarButton::Hide),
        toggle: place(BarButton::Toggle),
        close: place(BarButton::Close),
        unsplit: place(BarButton::Unsplit),
        split_v: place(BarButton::SplitV),
        split_h: place(BarButton::SplitH),
    }
}

/// The hot zone that reveals the "show info bar" button on a pane whose bar
/// is hidden, and the button inside it.
pub(super) fn reveal_zone(content_rect: egui::Rect) -> (egui::Rect, egui::Rect) {
    let size = TOGGLE_ICON_SIZE;
    let margin = theme::SP_2;
    let zone = egui::Rect::from_min_max(
        egui::pos2(
            (content_rect.max.x - size * REVEAL_ZONE_W_BUTTONS - margin).max(content_rect.min.x),
            content_rect.min.y,
        ),
        egui::pos2(
            content_rect.max.x,
            (content_rect.min.y + size * REVEAL_ZONE_H_BUTTONS + margin).min(content_rect.max.y),
        ),
    );
    let button = egui::Rect::from_min_size(
        egui::pos2(
            content_rect.max.x - size - margin,
            content_rect.min.y + margin,
        ),
        egui::vec2(size, size),
    );
    (zone, button)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(width: f32) -> egui::Rect {
        egui::Rect::from_min_size(
            egui::pos2(100.0, 50.0),
            egui::vec2(width, theme::INFO_BAR_H),
        )
    }

    /// Every button drawn, right to left.
    fn buttons(l: &InfoBarLayout) -> Vec<egui::Rect> {
        [l.hide, l.toggle, l.close, l.unsplit, l.split_v, l.split_h]
            .into_iter()
            .flatten()
            .collect()
    }

    #[test]
    fn layout_buttons_are_right_aligned_in_order_without_overlap() {
        let rect = bar(600.0);
        for with_unsplit in [false, true] {
            let l = info_bar_layout(rect, with_unsplit);
            let b = buttons(&l);
            assert_eq!(b.len(), if with_unsplit { 6 } else { 5 });
            assert_eq!(b[0].max.x, rect.max.x - theme::SP_4);
            for pair in b.windows(2) {
                // Each button sits left of the previous one, with a gap.
                assert!(pair[1].max.x < pair[0].min.x, "{pair:?}");
            }
            for r in b {
                assert_eq!(r.size(), egui::vec2(BTN_SIZE, BTN_SIZE));
                assert!((r.center().y - rect.center().y).abs() < f32::EPSILON);
                assert!(rect.contains_rect(r));
            }
        }
    }

    #[test]
    fn layout_unsplit_sits_between_close_and_the_split_buttons() {
        let l = info_bar_layout(bar(600.0), true);
        let unsplit = l.unsplit.expect("unsplit slot while there are splits");
        assert!(unsplit.max.x < l.close.unwrap().min.x);
        assert!(l.split_v.unwrap().max.x < unsplit.min.x);
        // Without splits there is no gap where it would be.
        let alone = info_bar_layout(bar(600.0), false);
        assert!(alone.unsplit.is_none());
        assert_eq!(alone.split_v, Some(unsplit));
    }

    #[test]
    fn layout_text_never_runs_under_a_button() {
        for with_unsplit in [false, true] {
            for width in [600.0, 200.0, 140.0] {
                let l = info_bar_layout(bar(width), with_unsplit);
                for r in buttons(&l) {
                    assert!(
                        l.text.max.x <= r.min.x,
                        "width {width}: text {:?} vs {r:?}",
                        l.text
                    );
                }
                assert_eq!(l.text.min.x, bar(width).min.x + theme::SP_4);
            }
        }
    }

    #[test]
    fn layout_text_rect_never_inverts_on_a_narrow_split() {
        for with_unsplit in [false, true] {
            for width in 0..200 {
                let l = info_bar_layout(bar(width as f32), with_unsplit);
                assert!(l.text.width() >= 0.0, "width {width}");
            }
        }
    }

    /// Five splits side by side: the buttons ran past the left edge, over
    /// the split beside it.
    #[test]
    fn buttons_never_leave_their_split() {
        for with_unsplit in [false, true] {
            for width in 0..200 {
                let rect = bar(width as f32);
                let l = info_bar_layout(rect, with_unsplit);
                for b in buttons(&l) {
                    assert!(rect.contains_rect(b), "width {width}: {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_narrow_split_keeps_the_buttons_most_needed() {
        let shown = |width| {
            let l = info_bar_layout(bar(width), true);
            [
                l.close.is_some(),
                l.unsplit.is_some(),
                l.hide.is_some(),
                l.toggle.is_some(),
                l.split_v.is_some(),
                l.split_h.is_some(),
            ]
        };
        assert_eq!(
            shown(theme::MIN_PANE_W),
            [true, true, true, false, false, false]
        );
        assert_eq!(shown(40.0), [true, false, false, false, false, false]);
        assert_eq!(shown(20.0), [false; 6]);
        // Those that stay close up to the right edge.
        let l = info_bar_layout(bar(40.0), true);
        assert_eq!(l.close.unwrap().max.x, bar(40.0).max.x - theme::SP_4);
    }

    #[test]
    fn layout_text_spans_the_full_bar_height() {
        let rect = bar(600.0);
        let l = info_bar_layout(rect, true);
        assert_eq!(l.text.min.y, rect.min.y);
        assert_eq!(l.text.max.y, rect.max.y);
    }

    #[test]
    fn reveal_zone_holds_its_button_in_the_top_right_corner() {
        let content = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(800.0, 400.0));
        let (zone, button) = reveal_zone(content);
        assert!(zone.contains_rect(button));
        assert!(content.contains_rect(zone));
        assert_eq!(zone.max.x, content.max.x);
        assert_eq!(zone.min.y, content.min.y);
        // Small enough that it only covers the corner, not the first row.
        assert!(zone.width() < content.width() / 4.0);
    }

    #[test]
    fn reveal_zone_stays_inside_a_tiny_pane() {
        let content = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(20.0, 10.0));
        let (zone, _) = reveal_zone(content);
        assert!(content.contains_rect(zone));
    }
}
