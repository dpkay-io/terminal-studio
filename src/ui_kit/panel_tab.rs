//! A tab of the right panel.

use crate::theme;

const UNDERLINE_H: f32 = 2.0;
const UNDERLINE_R: u8 = 1;

/// `active`: its content is the one shown. `open`: its menu is.
/// `id` keeps its hover fade.
pub fn panel_tab(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &str,
    active: bool,
    open: bool,
) -> egui::Response {
    let t = theme::active();
    // Known before it is drawn, from where it was in the last frame. With the
    // keyboard it is filled as under the pointer.
    let filled = ui
        .ctx()
        .read_response(ui.next_auto_id())
        .is_some_and(|tab| tab.hovered() || tab.has_focus());
    let hover_t = super::animated_hover(ui.ctx(), id, filled);
    let colour = if active || open {
        t.text
    } else {
        super::hovered_tab_text(ui, hover_t)
    };
    let text = egui::RichText::new(text)
        .size(theme::FONT_UI_MD)
        .color(colour);
    let tab = ui.selectable_label(active || open, text);
    if active {
        let line = egui::Rect::from_min_max(
            egui::pos2(tab.rect.min.x + theme::SP_2, tab.rect.max.y - UNDERLINE_H),
            egui::pos2(tab.rect.max.x - theme::SP_2, tab.rect.max.y),
        );
        ui.painter()
            .rect_filled(line, egui::CornerRadius::same(UNDERLINE_R), t.accent);
    }
    tab
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// The colours of two tabs' texts after the pointer rested on the first.
    fn colours(active: bool, open: bool) -> [egui::Color32; 2] {
        let ctx = egui::Context::default();
        let mut at = egui::Pos2::ZERO;
        let mut colours = Vec::new();
        for frame in 0..10 {
            let mut input = egui::RawInput {
                time: Some(f64::from(frame) * 0.1),
                ..Default::default()
            };
            if frame > 0 {
                input.events.push(egui::Event::PointerMoved(at));
            }
            let output = run_ui(&ctx, input, |ui| {
                ui.horizontal(|ui| {
                    let first = panel_tab(ui, egui::Id::unique(1), "Directory", active, open);
                    at = first.rect.center();
                    panel_tab(ui, egui::Id::unique(2), "Git Diff", false, false);
                });
            });
            colours = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        text.galley.job.sections.first().map(|s| s.format.color)
                    }
                    _ => None,
                })
                .collect();
        }
        colours.try_into().expect("two texts")
    }

    /// The bug: the fade was asked for twice in each frame, first as not
    /// hovered, and never got on.
    #[test]
    fn a_tab_brightens_under_the_pointer() {
        let t = theme::active();
        let [hovered, other] = colours(false, false);
        assert_ne!(hovered, other);
        assert_eq!(other, t.fg_muted);
        let ctx = egui::Context::default();
        let mut full = None;
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            full = Some(super::super::hovered_tab_text(ui, 1.0));
        });
        assert_eq!(Some(hovered), full);
    }

    /// The bug: with the keyboard it is filled, and its words stayed as quiet
    /// as without a fill (2.33:1 in Solarized Light).
    #[test]
    fn a_tab_brightens_with_the_keyboard() {
        let ctx = egui::Context::default();
        let (mut colour, mut full) = (None, None);
        for frame in 0..10 {
            let input = egui::RawInput {
                time: Some(f64::from(frame) * 0.1),
                ..Default::default()
            };
            let output = run_ui(&ctx, input, |ui| {
                full = Some(super::super::hovered_tab_text(ui, 1.0));
                panel_tab(ui, egui::Id::unique(1), "Directory", false, false).request_focus();
            });
            colour = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => text.galley.job.sections.first().map(|s| s.format.color),
                _ => None,
            });
        }
        assert_eq!(colour, full);
    }

    #[test]
    fn the_shown_tab_and_an_open_one_keep_the_text_colour() {
        let text = theme::active().text;
        assert_eq!(colours(true, false)[0], text);
        assert_eq!(colours(false, true)[0], text);
    }
}
