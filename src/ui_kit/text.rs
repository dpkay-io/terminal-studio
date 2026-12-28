use std::sync::Arc;

use crate::theme;

/// Lay `text` out on one line no wider than `max_width`, ending in "…" when
/// it does not fit (`Galley::elided` then says so, for a hover with the
/// whole text).
pub fn elided(
    ui: &egui::Ui,
    text: &str,
    font_id: egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat {
            font_id,
            color,
            ..Default::default()
        },
    );
    job.wrap = one_line_wrap(max_width);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Like [`elided`], but cut at the start: of a path, the end tells
/// the most. Also says whether it was cut.
pub fn elided_at_start(
    ui: &egui::Ui,
    text: &str,
    font_id: egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> (Arc<egui::Galley>, bool) {
    let one_line = |text: String| {
        let format = egui::TextFormat::simple(font_id.clone(), color);
        let mut job = egui::text::LayoutJob::single_section(text, format);
        job.break_on_newline = false;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let whole = one_line(text.to_owned());
    if whole.size().x <= max_width {
        return (whole, false);
    }
    let ellipsis_w = ui.fonts_mut(|f| f.glyph_width(&font_id, ELLIPSIS));
    let from = whole.size().x - (max_width - ellipsis_w);
    let glyphs = whole.rows.iter().flat_map(|row| &row.glyphs);
    let kept = glyphs.skip_while(|glyph| glyph.pos.x < from);
    let shown = std::iter::once(ELLIPSIS).chain(kept.map(|glyph| glyph.chr));
    (one_line(shown.collect()), true)
}

const ELLIPSIS: char = '\u{2026}';

/// One line no wider than `max_width`, ending in "…" when it is cut short.
pub fn one_line_wrap(max_width: f32) -> egui::text::TextWrapping {
    egui::text::TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some(ELLIPSIS),
    }
}

/// [`elided`], of a text built here (size, colour, monospace).
pub fn elided_text(ui: &egui::Ui, text: egui::RichText, max_width: f32) -> Arc<egui::Galley> {
    laid_out(ui, text, one_line_wrap(max_width))
}

/// `text` laid out as it is, however wide, to be painted or measured.
pub fn unwrapped_text(ui: &egui::Ui, text: egui::RichText) -> Arc<egui::Galley> {
    laid_out(ui, text, egui::text::TextWrapping::no_max_width())
}

fn laid_out(
    ui: &egui::Ui,
    text: egui::RichText,
    wrap: egui::text::TextWrapping,
) -> Arc<egui::Galley> {
    // Glyphs stand on the line's bottom, as in a job built by hand.
    let job = egui::WidgetText::from(text).into_layout_job(
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::BOTTOM,
    );
    let mut job = Arc::unwrap_or_clone(job);
    job.wrap = wrap;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A title above a list or a group.
pub fn heading(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).strong().size(theme::FONT_UI_LG)
}

/// Body text.
pub fn label(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).size(theme::FONT_UI_MD)
}

/// Body text that names a field or goes with something more important.
pub fn secondary(text: impl Into<String>) -> egui::RichText {
    label(text).color(theme::active().subtext0)
}

/// Small text that explains, or says what can be done.
pub fn muted(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .size(theme::FONT_UI_SM)
        .color(theme::active().overlay0)
}

/// A path, an id or other text read character by character.
pub fn code(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .monospace()
        .size(theme::FONT_UI_SM)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    const TEXT: &str = "terminal-studio";

    #[test]
    fn each_text_looks_as_it_did() {
        let t = theme::active();
        let new = || egui::RichText::new(TEXT);
        assert_eq!(heading(TEXT), new().strong().size(theme::FONT_UI_LG));
        assert_eq!(label(TEXT), new().size(theme::FONT_UI_MD));
        assert_eq!(
            secondary(TEXT),
            new().size(theme::FONT_UI_MD).color(t.subtext0)
        );
        assert_eq!(muted(TEXT), new().size(theme::FONT_UI_SM).color(t.overlay0));
        assert_eq!(code(TEXT), new().monospace().size(theme::FONT_UI_SM));
    }

    #[test]
    fn text_too_long_for_its_room_ends_in_an_ellipsis() {
        const ROOM: f32 = 60.0;
        let ctx = egui::Context::default();
        let font = egui::FontId::default();
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            let cut = elided(ui, TEXT, font.clone(), egui::Color32::WHITE, ROOM);
            assert!(cut.elided);
            assert!(cut.size().x <= ROOM, "{}", cut.size().x);
            let whole = elided(ui, TEXT, font.clone(), egui::Color32::WHITE, 1000.0);
            assert!(!whole.elided);
        });
    }

    /// Text of the app's sizes, with a fallback font's glyphs among them, is
    /// laid out as with the font named by hand.
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "tests build what they draw with egui directly"
    )]
    fn a_built_text_is_laid_out_as_the_font_named_by_hand() {
        const MIXED: &str = "src/\u{6f22}\u{5b57} \u{1f680}\nsecond line";
        let ink = egui::Color32::WHITE;
        let ctx = crate::ui_kit::testing::app_context();
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            let fonts = [
                egui::FontId::proportional(theme::FONT_UI_SM),
                egui::FontId::monospace(theme::FONT_UI_SM),
            ];
            for font in fonts {
                let mut text = egui::RichText::new(MIXED).size(font.size).color(ink);
                if font.family == egui::FontFamily::Monospace {
                    text = text.monospace();
                }
                for width in [40.0, 1000.0, f32::INFINITY] {
                    let cut = elided_text(ui, text.clone(), width);
                    let by_hand = elided(ui, MIXED, font.clone(), ink, width);
                    assert_eq!(cut.rows, by_hand.rows, "{width}");
                }
                let whole = unwrapped_text(ui, text);
                let by_hand =
                    ui.fonts_mut(|f| f.layout_no_wrap(MIXED.to_owned(), font.clone(), ink));
                assert_eq!(whole.rows, by_hand.rows);
            }
        });
    }

    /// Its colour reads (AA) on a dialog in every theme.
    #[test]
    fn secondary_and_muted_text_read_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            for (name, colour) in [("secondary", t.subtext0), ("muted", t.overlay0)] {
                let ratio = theme::contrast_between(colour, theme::rgb(t.bg_term));
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {name} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
