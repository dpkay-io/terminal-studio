//! A folder's path on one line: its last parts, the whole of it on hover.

use std::path::Path;

use crate::theme;

/// Draws `path` shortened and cut to `max_width`.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
pub fn path_line(ui: &mut egui::Ui, path: &Path, max_width: f32) -> egui::Response {
    let galley = super::elided(
        ui,
        &theme::short_path(path),
        egui::FontId::monospace(theme::FONT_UI_SM),
        theme::active().fg_path,
        max_width,
    );
    let resp = ui.add(egui::Label::new(galley).selectable(false));
    super::full_hover_text(resp, &path.display().to_string())
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{assert_draws_like, drawn};
    use crate::ui_kit::{elided, full_hover_text};

    const PATH: &str = "/Users/someone/work/terminal-studio/src/a-folder-with-a-long-name";

    #[test]
    fn draws_as_the_label_it_replaced() {
        for width in [80.0, 1000.0] {
            assert_draws_like(
                |ui| path_line(ui, Path::new(PATH), width),
                |ui| {
                    let t = theme::active();
                    let font = egui::FontId::monospace(11.0);
                    let short = theme::short_path(Path::new(PATH));
                    let galley = elided(ui, &short, font, t.fg_path, width);
                    let resp = ui.add(egui::Label::new(galley).selectable(false));
                    full_hover_text(resp, PATH)
                },
            );
        }
    }

    #[test]
    fn hovering_shows_the_whole_path() {
        let draw = |ui: &mut egui::Ui| path_line(ui, Path::new(PATH), 80.0);
        let at = drawn(true, None, draw).rect.center();
        let drawn = drawn(true, Some(at), draw);
        assert!(drawn.texts().contains(&PATH), "{:?}", drawn.texts());
    }

    #[test]
    fn its_colour_reads_in_every_theme() {
        for t in theme::all_themes() {
            let ratio = theme::contrast_between(t.fg_path, theme::rgb(t.bg_term));
            assert!(ratio >= theme::CONTRAST_AA, "{:?}: {ratio:.2}", t.id);
        }
    }
}
