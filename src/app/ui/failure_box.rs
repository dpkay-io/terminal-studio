//! A box saying what git refused and why: a push in the git panel, a commit
//! in its dialog.

use crate::theme;

/// The lines of git's output shown; the first ones say what went wrong.
const SHOWN_LINES: usize = 5;
/// Said when git gave no reason.
const NO_REASON: &str = "Git gave no reason.";
const BG_ALPHA: f32 = 0.15;

pub(in crate::app) fn failure_box(ui: &mut egui::Ui, title: &str, reason: &str) {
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
            ui.label(
                egui::RichText::new(shown_reason(reason))
                    .monospace()
                    .size(theme::FONT_UI_SM)
                    .color(t.text),
            );
        });
}

fn shown_reason(reason: &str) -> String {
    let reason = reason.trim();
    if reason.is_empty() {
        return NO_REASON.into();
    }
    let lines: Vec<&str> = reason.lines().take(SHOWN_LINES).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_lines_are_shown_and_silence_is_said() {
        assert_eq!(shown_reason("a\nb\n"), "a\nb");
        assert_eq!(shown_reason("1\n2\n3\n4\n5\n6"), "1\n2\n3\n4\n5");
        assert_eq!(shown_reason(" \n"), NO_REASON);
    }
}
