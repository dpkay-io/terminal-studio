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

/// The terminal's font at `size`: what its cells are measured and typed in.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn terminal_font(size: f32) -> egui::FontId {
    egui::FontId::monospace(size)
}

/// [`elided`] in the UI's own font at `size`, for a caller that names none.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn elided_sized(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    colour: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let font = egui::FontId::proportional(size);
    elided(ui, text, font, colour, max_width)
}

/// `text` in that font laid out as it is, however wide, to be painted or
/// measured.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn unwrapped_sized(
    ui: &egui::Ui,
    text: String,
    size: f32,
    colour: egui::Color32,
) -> Arc<egui::Galley> {
    let font = egui::FontId::proportional(size);
    ui.fonts_mut(|f| f.layout_no_wrap(text, font, colour))
}

/// [`unwrapped_sized`] in the small monospace of [`code`], to be painted.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn unwrapped_code(ui: &egui::Ui, text: String, colour: egui::Color32) -> Arc<egui::Galley> {
    let font = egui::FontId::monospace(theme::FONT_UI_SM);
    ui.fonts_mut(|f| f.layout_no_wrap(text, font, colour))
}

/// `text` in the UI's own font at `size`, broken into lines no wider than
/// `max_width`, for what is painted over a part of the window.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn wrapped_sized(
    painter: &egui::Painter,
    text: String,
    size: f32,
    colour: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    painter.layout(text, egui::FontId::proportional(size), colour, max_width)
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

    const INK: egui::Color32 = egui::Color32::RED;
    const SIZE: f32 = 17.0;
    const LONG: &str = "a title much longer than the room there is for it";

    fn laid_out(
        width: f32,
        lay: impl Fn(&egui::Ui, f32) -> Arc<egui::Galley>,
    ) -> Arc<egui::Galley> {
        let ctx = egui::Context::default();
        let mut galley = None;
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            galley = Some(lay(ui, width));
        });
        galley.expect("a frame laid it out")
    }

    fn font(size: f32, family: egui::FontFamily) -> egui::FontId {
        egui::FontId { size, family }
    }

    fn format_of(galley: &egui::Galley) -> (egui::FontId, egui::Color32) {
        let format = &galley.job.sections[0].format;
        (format.font_id.clone(), format.color)
    }

    #[test]
    fn a_sized_text_is_cut_to_one_line_at_its_width() {
        let cut = |width| laid_out(width, |ui, w| elided_sized(ui, LONG, SIZE, INK, w));
        for width in [100.0, 20.0, 0.0] {
            let galley = cut(width);
            assert!(galley.elided, "{width}");
            assert_eq!(galley.rows.len(), 1, "{width}");
        }
        let galley = cut(100.0);
        assert!(galley.size().x <= 100.0, "{}", galley.size().x);
        assert!(galley.rows[0].glyphs.iter().any(|g| g.chr == '\u{2026}'));
        let whole = cut(1000.0);
        assert!(!whole.elided);
        assert_eq!(whole.text(), LONG);
        let ui_font = font(SIZE, egui::FontFamily::Proportional);
        assert_eq!(format_of(&whole), (ui_font, INK));
    }

    #[test]
    fn an_unwrapped_text_stays_on_one_line_however_long() {
        let long = LONG.repeat(20);
        let ui_font = font(SIZE, egui::FontFamily::Proportional);
        let galley = laid_out(0.0, |ui, _| unwrapped_sized(ui, long.clone(), SIZE, INK));
        assert_eq!((galley.rows.len(), galley.elided), (1, false));
        assert_eq!(format_of(&galley), (ui_font, INK));
        let code = laid_out(0.0, |ui, _| unwrapped_code(ui, long.clone(), INK));
        let mono = font(theme::FONT_UI_SM, egui::FontFamily::Monospace);
        assert_eq!((code.rows.len(), format_of(&code)), (1, (mono, INK)));
    }

    #[test]
    fn a_wrapped_text_breaks_at_its_width_and_keeps_every_word() {
        let wrapped = |width| {
            laid_out(width, |ui, w| {
                wrapped_sized(ui.painter(), LONG.to_owned(), SIZE, INK, w)
            })
        };
        let galley = wrapped(100.0);
        assert!(galley.rows.len() > 1 && !galley.elided);
        assert!(galley.size().x <= 100.0, "{}", galley.size().x);
        assert_eq!(wrapped(1000.0).rows.len(), 1);
        let ui_font = font(SIZE, egui::FontFamily::Proportional);
        assert_eq!(format_of(&galley), (ui_font, INK));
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
