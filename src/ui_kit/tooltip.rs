/// Hover text shown whole, each of its lines on one line. egui keeps a
/// tooltip at the size it first had and wrapping text never widens it, so a
/// text that grows (a renamed tab) would otherwise break between its words.
pub fn full_hover_text(resp: egui::Response, text: &str) -> egui::Response {
    resp.on_hover_ui(|ui| {
        ui.add(egui::Label::new(text).extend());
    })
}

/// `resp` with `text` as its hover text, when there is one.
pub(super) fn with_hover_text(resp: egui::Response, text: Option<&str>) -> egui::Response {
    match text {
        Some(text) => resp.on_hover_text(text),
        None => resp,
    }
}

/// A tooltip next to the pointer for a spot that is not a widget of its own
/// (an icon painted inside a row), shown for as long as this is called.
/// `id` names the spot; it must be unique in the window.
pub fn tooltip_at_pointer(ui: &egui::Ui, id: egui::Id, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Tooltip::always_open(
        ui.ctx().clone(),
        ui.layer_id(),
        id,
        egui::PopupAnchor::Pointer,
    )
    .show(add_contents);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// Longer than egui's tooltip width, so it would wrap if it could.
    const LONG: &str = "a tab renamed to a rather long name that goes on and on, \
                        past the width egui gives a tooltip, and on some more";

    /// Every text a frame painted, with its number of lines and whether it
    /// was cut short.
    fn painted(output: &egui::FullOutput) -> Vec<(String, usize, bool)> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.galley.rows.len(),
                    text.galley.elided,
                )),
                _ => None,
            })
            .collect()
    }

    /// Hovers the widget `show` draws until its tooltip is up.
    fn hovered(mut show: impl FnMut(&mut egui::Ui) -> egui::Rect) -> Vec<(String, usize, bool)> {
        let ctx = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let mut texts = Vec::new();
        for frame in 0..8 {
            let events = (frame == 1).then(|| egui::Event::PointerMoved(rect.center()));
            let input = egui::RawInput {
                events: events.into_iter().collect(),
                time: Some(f64::from(frame)),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(2000.0, 600.0),
                )),
                ..Default::default()
            };
            texts = painted(&run_ui(&ctx, input, |ui| rect = show(ui)));
        }
        texts
    }

    #[test]
    fn a_hover_text_is_shown_whole_on_one_line() {
        let texts = hovered(|ui| full_hover_text(ui.label("tab"), LONG).rect);
        assert!(texts.contains(&(LONG.to_owned(), 1, false)), "{texts:?}");
    }

    #[test]
    fn a_tooltip_at_the_pointer_shows_what_it_is_given() {
        let texts = hovered(|ui| {
            let spot = ui.label("row").rect;
            tooltip_at_pointer(ui, egui::Id::unique("spot"), |ui| {
                ui.label("Favourite");
            });
            spot
        });
        assert!(
            texts.iter().any(|(text, ..)| text == "Favourite"),
            "{texts:?}"
        );
    }
}
