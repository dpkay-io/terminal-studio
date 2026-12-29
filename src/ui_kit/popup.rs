//! A list that opens under a widget.

/// A popup list under `anchor`, laid out as egui 0.28's `popup_below_widget`
/// was (egui 0.37's `Popup` sizes each item to its text instead): items fill
/// the list's width, which is at least the anchor's. `open` opens, closes or
/// toggles it (`None` leaves egui's memory as it is); returns what
/// `add_contents` returned while it is open.
pub fn popup_below<R>(
    anchor: &egui::Response,
    id: egui::Id,
    open: Option<egui::SetOpenCommand>,
    close: egui::PopupCloseBehavior,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let frame_margin = egui::Frame::popup(&anchor.ctx.global_style()).total_margin();
    let inner_width = (anchor.rect.width() - frame_margin.sum().x).max(0.0);
    egui::Popup::from_response(anchor)
        .id(id)
        .open_memory(open)
        .close_behavior(close)
        .layout(egui::Layout::top_down_justified(egui::Align::LEFT))
        .width(inner_width)
        .show(|ui| {
            ui.set_min_width(inner_width);
            add_contents(ui)
        })
        .map(|r| r.inner)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use crate::egui_test_frames::run_ui;

    #[test]
    fn popup_items_fill_the_list_at_least_as_wide_as_its_anchor() {
        const ANCHOR_W: f32 = 240.0;
        let ctx = egui::Context::default();
        let popup_id = egui::Id::unique("popup_below_test");
        egui::Popup::open_id(&ctx, popup_id);
        let mut item_widths = Vec::new();
        // A popup's first frame open is egui's invisible sizing pass; the
        // second is the one shown.
        for _ in 0..2 {
            item_widths.clear();
            let _ = run_ui(&ctx, egui::RawInput::default(), |ui| {
                let anchor = ui.allocate_response(egui::vec2(ANCHOR_W, 20.0), egui::Sense::click());
                super::popup_below(
                    &anchor,
                    popup_id,
                    None,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        for label in ["A", "Longer item"] {
                            item_widths.push(ui.button(label).rect.width());
                        }
                    },
                );
            });
        }
        let margin = egui::Frame::popup(&ctx.global_style())
            .total_margin()
            .sum()
            .x;
        assert_eq!(item_widths.len(), 2, "the open popup drew its items");
        for w in item_widths {
            assert!(w >= ANCHOR_W - margin - 0.5, "item width {w}");
        }
    }
}
