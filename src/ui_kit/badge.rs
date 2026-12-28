use crate::theme;

fn text_colour(t: &theme::Theme) -> egui::Color32 {
    theme::ensure_readable(t.subtext0_rgb, t.surface1_rgb)
}

/// A keyboard shortcut in a small chip. A padded frame, rather than an inline
/// text background, keeps fallback-font symbols such as the Option and Shift
/// glyphs fully inside the chip.
pub struct Badge<'a> {
    text: &'a str,
}

impl<'a> Badge<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text }
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let t = theme::active();
        let text = egui::RichText::new(self.text)
            .size(theme::FONT_UI_SM)
            .color(text_colour(t));
        egui::Frame::NONE
            .fill(t.surface1)
            .corner_radius(egui::CornerRadius::same(theme::R_SM))
            .inner_margin(theme::margin_xy(theme::SP_2, theme::SP_0))
            .show(ui, |ui| ui.label(text))
            .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::assert_draws_like;

    const KEYS: &str = "\u{2325}\u{21E7}K";

    /// What `shortcut_badge` added.
    fn by_hand(ui: &mut egui::Ui) -> egui::Response {
        let t = theme::active();
        let fg = theme::ensure_readable(t.subtext0_rgb, t.surface1_rgb);
        egui::Frame::NONE
            .fill(t.surface1)
            .corner_radius(egui::CornerRadius::same(theme::R_SM))
            .inner_margin(theme::margin_xy(theme::SP_2, theme::SP_0))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(KEYS).size(theme::FONT_UI_SM).color(fg))
            })
            .inner
    }

    #[test]
    fn it_draws_as_the_function_it_replaces() {
        assert_draws_like(|ui| Badge::new(KEYS).show(ui), by_hand);
    }

    #[test]
    fn the_text_reads_in_every_theme() {
        for t in theme::all_themes() {
            let ratio = theme::contrast_between(text_colour(t), t.surface1_rgb);
            assert!(ratio >= theme::CONTRAST_AA, "{:?}: {ratio:.2}", t.id);
        }
    }
}
