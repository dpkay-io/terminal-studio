//! The file editor's highlighted text, kept from frame to frame. Colouring it
//! reads the whole file, so it is done once per text, theme and size; a new
//! width only wraps the coloured text again.

use std::sync::Arc;

use egui::text::LayoutJob;

use crate::theme;

#[derive(Clone)]
struct Highlighted {
    text_hash: u64,
    theme_id: theme::ThemeId,
    /// The text's size when laid out: a zoom lays it out again.
    font_size: f32,
    wrap_width: f32,
    galley: Arc<egui::Galley>,
}

fn fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// `text` laid out, wrapped at `wrap_width`, in the colours `colour` gives
/// it. `id` tells the text boxes apart.
pub(in crate::app) fn highlighted_galley(
    ui: &egui::Ui,
    id: egui::Id,
    text: &str,
    wrap_width: f32,
    colour: impl FnOnce() -> LayoutJob,
) -> Arc<egui::Galley> {
    let text_hash = fingerprint(text);
    let theme_id = theme::active().id;
    let font_size = ui.style().text_styles[&egui::TextStyle::Monospace].size;
    let cached: Option<Highlighted> = ui.ctx().data(|d| d.get_temp(id));
    let coloured = cached
        .filter(|c| c.text_hash == text_hash && c.theme_id == theme_id && c.font_size == font_size);
    let mut job = match coloured {
        Some(c) if c.wrap_width == wrap_width => return c.galley,
        // A galley keeps the coloured job it was laid out from.
        Some(c) => (*c.galley.job).clone(),
        None => colour(),
    };
    job.wrap.max_width = wrap_width;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let kept = Highlighted {
        text_hash,
        theme_id,
        font_size,
        wrap_width,
        galley: galley.clone(),
    };
    ui.ctx().data_mut(|d| d.insert_temp(id, kept));
    galley
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// The bug: every frame of a divider drag coloured the whole file again.
    #[test]
    fn a_new_width_wraps_again_without_colouring_again() {
        let ctx = egui::Context::default();
        let text = "word ".repeat(40);
        let mut coloured = 0;
        let mut rows = |text: &str, width: f32| {
            let mut rows = 0;
            let _ = run_ui(&ctx, Default::default(), |ui| {
                let id = egui::Id::unique("highlight");
                let galley = highlighted_galley(ui, id, text, width, || {
                    coloured += 1;
                    let font = egui::FontId::monospace(12.0);
                    let format = egui::TextFormat::simple(font, egui::Color32::WHITE);
                    LayoutJob::single_section(text.to_owned(), format)
                });
                rows = galley.rows.len();
            });
            (rows, coloured)
        };
        let (wide, _) = rows(&text, 600.0);
        let (narrow, coloured) = rows(&text, 300.0);
        assert!(narrow > wide, "wrapped again: {wide}, {narrow}");
        assert_eq!(coloured, 1);
        assert_eq!(rows("other", 300.0).1, 2, "a new text is coloured");
    }
}
