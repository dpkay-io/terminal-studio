//! A box saying what git refused and why: a push in the git panel, a commit
//! in its dialog.

use crate::theme;

/// The rows of git's output shown at once; the rest is a scroll away.
const SHOWN_ROWS: f32 = 10.0;
/// Said when git gave no reason.
const NO_REASON: &str = "Git gave no reason.";
const BG_ALPHA: f32 = 0.15;

/// The part of a long reason that is in view first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum InView {
    /// Git names the problem first and advises after.
    Start,
    /// A hook reports what it does first and what is wrong last.
    End,
}

pub(in crate::app) fn failure_box(ui: &mut egui::Ui, title: &str, reason: &str, in_view: InView) {
    let t = theme::active();
    egui::Frame::NONE
        .fill(t.error.gamma_multiply(BG_ALPHA))
        .corner_radius(theme::R_MD)
        .inner_margin(theme::margin_xy(theme::SP_3, theme::SP_2))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(title)
                    .strong()
                    .size(theme::FONT_UI_SM)
                    .color(t.error),
            );
            let font = egui::FontId::monospace(theme::FONT_UI_SM);
            let row_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
            egui::ScrollArea::vertical()
                .id_salt(title)
                .max_height(row_height * SHOWN_ROWS)
                .stick_to_bottom(in_view == InView::End)
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(shown_reason(reason))
                            .font(font)
                            .color(t.text),
                    );
                });
        });
}

fn shown_reason(reason: &str) -> &str {
    match reason.trim() {
        "" => NO_REASON,
        said => said,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_the_reason_is_there_and_silence_is_said() {
        let long = "lint 1\n2\n3\n4\n5\n6\nerror: line too long";
        assert_eq!(shown_reason(&format!("{long}\n")), long);
        assert_eq!(shown_reason(" \n"), NO_REASON);
    }
}
