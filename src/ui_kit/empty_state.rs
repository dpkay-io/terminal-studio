//! What is said where there is nothing to show.

use crate::theme;

/// The size of words in the middle of an empty area.
#[derive(Clone, Copy, Debug)]
pub enum FillSize {
    /// Something that can't be shown, such as a binary file.
    Notice,
    /// Where a terminal or a list of them would be.
    Term,
    Body,
}

impl FillSize {
    fn points(self) -> f32 {
        match self {
            Self::Notice => theme::FONT_STATUS,
            Self::Term => theme::FONT_TERM,
            Self::Body => theme::FONT_UI_MD,
        }
    }
}

enum Look<'a> {
    Inline,
    Fill(FillSize),
    Summary { hint: &'a str },
}

/// As it is, an italic line where the content would start.
pub struct EmptyState<'a> {
    title: &'a str,
    look: Look<'a>,
}

impl<'a> EmptyState<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            look: Look::Inline,
        }
    }

    /// In the middle of the area instead.
    pub fn fill(mut self, size: FillSize) -> Self {
        self.look = Look::Fill(size);
        self
    }

    /// Centred near the top instead, with a smaller line under it.
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.look = Look::Summary { hint };
        self
    }

    /// Draws it; the title's response.
    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let colour = colour(theme::active());
        let title = egui::RichText::new(self.title).color(colour);
        match self.look {
            Look::Inline => ui.label(title.italics().size(theme::FONT_UI_MD)),
            Look::Fill(size) => {
                ui.centered_and_justified(|ui| ui.label(title.size(size.points())))
                    .inner
            }
            Look::Summary { hint } => {
                ui.add_space(theme::SP_4);
                ui.vertical_centered(|ui| {
                    let title = ui.label(title.italics().size(theme::FONT_UI_LG));
                    let hint = egui::RichText::new(hint).size(theme::FONT_UI_SM);
                    ui.label(hint.color(colour));
                    title
                })
                .inner
            }
        }
    }
}

fn colour(t: &theme::Theme) -> egui::Color32 {
    t.overlay0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::assert_draws_like;

    const TITLE: &str = "No changes";
    const HINT: &str = "Working tree is clean";

    fn inline_by_hand(ui: &mut egui::Ui) -> egui::Response {
        ui.label(
            egui::RichText::new(TITLE)
                .italics()
                .color(theme::active().overlay0)
                .size(theme::FONT_UI_MD),
        )
    }

    fn fill_by_hand(ui: &mut egui::Ui, size: f32) -> egui::Response {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new(TITLE)
                    .color(theme::active().overlay0)
                    .size(size),
            )
        })
        .inner
    }

    /// The git panel's `nothing_changed`.
    fn summary_by_hand(ui: &mut egui::Ui) -> egui::Response {
        let colour = theme::active().overlay0;
        ui.add_space(theme::SP_4);
        ui.vertical_centered(|ui| {
            let title = ui.label(
                egui::RichText::new(TITLE)
                    .italics()
                    .color(colour)
                    .size(theme::FONT_UI_LG),
            );
            ui.label(
                egui::RichText::new(HINT)
                    .size(theme::FONT_UI_SM)
                    .color(colour),
            );
            title
        })
        .inner
    }

    #[test]
    fn each_look_draws_as_the_code_it_replaces() {
        assert_draws_like(|ui| EmptyState::new(TITLE).show(ui), inline_by_hand);
        for (size, points) in [
            (FillSize::Notice, theme::FONT_STATUS),
            (FillSize::Term, theme::FONT_TERM),
            (FillSize::Body, theme::FONT_UI_MD),
        ] {
            assert_draws_like(
                |ui| EmptyState::new(TITLE).fill(size).show(ui),
                |ui| fill_by_hand(ui, points),
            );
        }
        assert_draws_like(
            |ui| EmptyState::new(TITLE).hint(HINT).show(ui),
            summary_by_hand,
        );
    }

    #[test]
    fn several_lines_are_all_shown() {
        const LINES: &str = "No sessions.\nUse '+ New' in the Sessions panel to add one.";
        let output = run_ui(&egui::Context::default(), egui::RawInput::default(), |ui| {
            EmptyState::new(LINES).fill(FillSize::Term).show(ui);
        });
        assert!(format!("{:?}", output.shapes).contains("Sessions panel"));
    }

    #[test]
    fn its_words_read_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            for (name, fill) in [("pane", t.bg_term), ("panel", t.surface0)] {
                let ratio = theme::contrast_between(colour(t), theme::rgb(fill));
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {name} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
