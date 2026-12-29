//! The title over a list or a part of a side panel, with its buttons at the
//! right edge.

use super::{full_hover_text, one_line_elided};
use crate::theme;

/// Draws the title, then `actions` from the right edge of the row. A title
/// wider than what they leave ends in …, with the whole of it on hover.
pub fn title_and_actions(
    ui: &mut egui::Ui,
    title: &str,
    colour: Option<egui::Color32>,
    actions: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    // The actions are drawn after the title: the width they took last frame.
    let cache = ui.next_auto_id().with("title_actions_width");
    let taken: f32 = ui.data(|data| data.get_temp(cache)).unwrap_or(0.0);
    let fit = Fit::of(ui, title, colour);
    let shown = if fit.width > fit.room - taken {
        let cut = one_line_elided(ui, title, fit.font, fit.ink, fit.room - taken);
        let cut = egui::Label::new(cut).show_tooltip_when_elided(false);
        full_hover_text(ui.add(cut), title)
    } else {
        let mut text = egui::RichText::new(title).strong().size(theme::FONT_UI_MD);
        if let Some(colour) = colour {
            text = text.color(colour);
        }
        ui.label(text)
    };
    let now = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            actions(ui);
            ui.min_rect().width()
        })
        .inner;
    if now != taken {
        ui.data_mut(|data| data.insert_temp(cache, now));
        if fit.width > fit.room - now {
            ui.ctx().request_repaint();
        }
    }
    shown
}

/// A title's width in one line, the room in the row, and what it is laid out
/// with.
struct Fit {
    width: f32,
    room: f32,
    font: egui::FontId,
    ink: egui::Color32,
}

impl Fit {
    fn of(ui: &egui::Ui, title: &str, colour: Option<egui::Color32>) -> Fit {
        let ink = colour.unwrap_or_else(|| ui.visuals().strong_text_color());
        // The font the title is laid out in: the body's, at the title's size.
        let mut font = egui::TextStyle::Body.resolve(ui.style());
        font.size = theme::FONT_UI_MD;
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(title.to_owned(), font.clone(), ink));
        Fit {
            width: galley.size().x,
            room: ui.available_width() - ui.spacing().item_spacing.x,
            font,
            ink,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    const TITLE: &str = "Workspaces (12)";

    /// Where the title ends and the button begins in a row `width` wide, how
    /// wide the row got, and how often the whole title is among the texts
    /// while the pointer rests on it.
    fn row(width: f32) -> (f32, f32, f32, usize) {
        let ctx = egui::Context::default();
        let mut found = (0.0, 0.0, 0.0, 0);
        for frame in 0..30 {
            let input = egui::RawInput {
                events: match frame {
                    0..=1 => vec![egui::Event::PointerMoved(egui::pos2(20.0, 14.0))],
                    _ => Vec::new(),
                },
                time: Some(f64::from(frame) * 0.1),
                ..Default::default()
            };
            let output = run_ui(&ctx, input, |ui| {
                ui.set_max_width(width);
                let mut button = 0.0;
                let row = ui.horizontal(|ui| {
                    title_and_actions(ui, TITLE, None, |ui| {
                        button = ui.button("\u{25bc}").rect.left();
                    })
                });
                found = (row.inner.rect.right(), button, row.response.rect.width(), 0);
            });
            let whole = |shape: &&egui::epaint::ClippedShape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == TITLE);
            found.3 = output.shapes.iter().filter(whole).count();
        }
        found
    }

    /// The bug: the title was drawn in full whatever the room, and the column
    /// grew wider than its panel.
    #[test]
    fn a_title_wider_than_its_room_is_cut_before_the_actions() {
        const NARROW: f32 = 90.0;
        let (title, button, width, texts) = row(NARROW);
        assert!(title <= button, "title to {title}, button from {button}");
        assert!(width <= NARROW, "a row of {width}");
        // The cut one keeps its whole text; the second is the hover text.
        assert_eq!(texts, 2);
    }

    #[test]
    fn a_title_with_room_is_drawn_whole_without_a_hover_text() {
        let (title, button, _, texts) = row(300.0);
        assert!(title < button);
        assert_eq!(texts, 1);
    }
}
