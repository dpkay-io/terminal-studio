//! A box saying what git refused and why: a push in the git panel, a commit
//! in its dialog.

use crate::theme;

/// The rows of git's output shown at once; the rest is a scroll away.
const SHOWN_ROWS: f32 = 10.0;
/// The most lines kept of a longer output: the box is laid out each frame.
const MAX_LINES: usize = 200;
/// Said when git gave no reason.
const NO_REASON: &str = "Git gave no reason.";
const BG_ALPHA: f32 = 0.15;
const DISMISS_ICON: &str = "\u{2715}";

/// The part of a long reason that is in view first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum InView {
    /// Git names the problem first and advises after.
    Start,
    /// A hook reports what it does first and what is wrong last.
    End,
}

/// What the user answers to a box with buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Answer {
    Dismiss,
    /// Do it all the same.
    Anyway,
}

pub(in crate::app) fn failure_box(ui: &mut egui::Ui, title: &str, reason: &str, in_view: InView) {
    frame(ui, |ui| {
        ui.add(title_label(title));
        reason_text(ui, title, reason, in_view);
    });
}

/// The same with a ✕ and, if there is a label `anyway` for it, a button that
/// does it all the same.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
pub(in crate::app) fn failure_box_to_answer(
    ui: &mut egui::Ui,
    title: &str,
    reason: &str,
    anyway: Option<&str>,
) -> Option<Answer> {
    let mut answer = None;
    frame(ui, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            let cross = egui::Button::new(button_text(DISMISS_ICON)).frame(false);
            if clicked(ui.add(cross).on_hover_text("Dismiss")) {
                answer = Some(Answer::Dismiss);
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(title_label(title));
            });
        });
        reason_text(ui, title, reason, InView::Start);
        if let Some(label) = anyway {
            ui.add_space(theme::SP_1);
            let button = egui::Button::new(button_text(label)).corner_radius(theme::R_SM);
            if clicked(ui.add(button)) {
                answer = Some(Answer::Anyway);
            }
        }
    });
    answer
}

fn clicked(button: egui::Response) -> bool {
    let pointing = egui::CursorIcon::PointingHand;
    button.on_hover_cursor(pointing).clicked()
}

fn frame(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(tint())
        .corner_radius(theme::R_MD)
        .inner_margin(theme::margin_xy(theme::SP_3, theme::SP_2))
        .show(ui, content);
}

fn tint() -> egui::Color32 {
    theme::active().error.gamma_multiply(BG_ALPHA)
}

fn button_text(text: &str) -> egui::RichText {
    egui::RichText::new(text)
        .size(theme::FONT_UI_SM)
        .color(theme::active().text)
}

fn title_label(title: &str) -> egui::Label {
    let t = theme::active();
    let colour = theme::readable_on(t.error, t.bg_panel_fill.blend(tint()));
    let title = egui::RichText::new(title).size(theme::FONT_UI_SM);
    egui::Label::new(title.strong().color(colour)).wrap()
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 28")]
fn reason_text(ui: &mut egui::Ui, title: &str, reason: &str, in_view: InView) {
    let font = egui::FontId::monospace(theme::FONT_UI_SM);
    let row_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    egui::ScrollArea::vertical()
        .id_salt(title)
        .max_height(row_height * SHOWN_ROWS)
        .stick_to_bottom(in_view == InView::End)
        .show(ui, |ui| {
            let reason = egui::RichText::new(shown_reason(reason, in_view));
            ui.label(reason.font(font).color(theme::active().text));
        });
}

fn shown_reason(reason: &str, in_view: InView) -> &str {
    let said = reason.trim();
    if said.is_empty() {
        return NO_REASON;
    }
    match in_view {
        InView::Start => match said.match_indices('\n').nth(MAX_LINES - 1) {
            Some((end, _)) => &said[..end],
            None => said,
        },
        InView::End => match said.rmatch_indices('\n').nth(MAX_LINES - 1) {
            Some((before, _)) => &said[before + 1..],
            None => said,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_the_reason_is_there_and_silence_is_said() {
        let long = "lint 1\n2\n3\n4\n5\n6\nerror: line too long";
        for in_view in [InView::Start, InView::End] {
            assert_eq!(shown_reason(&format!("{long}\n"), in_view), long);
            assert_eq!(shown_reason(" \n", in_view), NO_REASON);
        }
    }

    #[test]
    fn of_an_endless_output_the_end_that_matters_is_kept() {
        let endless: Vec<String> = (0..MAX_LINES * 3).map(|n| n.to_string()).collect();
        let endless = endless.join("\n");
        let start = shown_reason(&endless, InView::Start);
        let end = shown_reason(&endless, InView::End);
        assert_eq!(start.lines().count(), MAX_LINES);
        assert_eq!(end.lines().count(), MAX_LINES);
        assert!(endless.starts_with(start) && endless.ends_with(end));
    }
}
