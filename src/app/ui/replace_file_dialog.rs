//! "Replace?": a save that would destroy text the editor never showed waits
//! here for the user's answer (`save_guard`).

use super::super::save_guard::Replaces;
use super::super::App;
use super::pane_labels::file_name;
use crate::ui_kit::{self, ActionButtonStyle};

const DIALOG_W: f32 = 420.0;
const DIALOG_MAX_H: f32 = 200.0;
const REPLACE: &str = "Replace File";
const USE_FILE: &str = "Use File's Version";
const CANCEL: &str = "Cancel";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Replace,
    UseFile,
    Cancel,
}

fn title(name: &str) -> String {
    format!("Replace \u{201c}{name}\u{201d}?")
}

fn body(replaces: Replaces) -> &'static str {
    match replaces {
        Replaces::AnotherVersion => {
            "The file is not the version you started from: another program may \
             have changed it. Replacing it loses what it holds now; using the \
             file's version loses your edits."
        }
        Replaces::NotUtf8 => {
            "The file is not UTF-8 text. What can't be shown here appears as \
             \u{fffd}, and saving writes that in its place for good."
        }
        Replaces::Unreadable => {
            "The file can't be read, so what it holds now is not known. \
             Replacing it loses that."
        }
    }
}

/// The dialog's text and buttons; the button clicked this frame.
fn contents(ui: &mut egui::Ui, name: &str, replaces: Replaces) -> Option<Answer> {
    // `DialogWidth` is only the least a dialog takes.
    ui.set_max_width(DIALOG_W);
    ui_kit::dialog_header(ui, &title(name));
    ui.label(body(replaces));
    let mut answer = None;
    ui_kit::dialog_footer(ui, |ui| {
        let mut button = |label, style, chosen| {
            if ui_kit::action_button(ui, label, true, style).clicked() {
                answer = Some(chosen);
            }
        };
        button(REPLACE, ActionButtonStyle::Danger, Answer::Replace);
        if replaces == Replaces::AnotherVersion {
            button(USE_FILE, ActionButtonStyle::Danger, Answer::UseFile);
        }
        button(CANCEL, ActionButtonStyle::Cancel, Answer::Cancel);
    });
    answer
}

impl App {
    /// Every answer but Cancel loses something, so Enter picks none.
    pub(in crate::app) fn render_replace_file_dialog(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_replace else {
            return;
        };
        let Some(editor) = self.file_editor_mut(pending.pane_id) else {
            // Closed some other way meanwhile: nothing left to ask about.
            self.pending_replace = None;
            return;
        };
        let name = file_name(&editor.path);
        let config = ui_kit::DialogConfig {
            width: ui_kit::DialogWidth::Fixed(DIALOG_W),
            max_height: DIALOG_MAX_H,
            ..Default::default()
        };
        let mut answer = None;
        let shown = ui_kit::dialog(ctx, self.vp_id("replace_file"), config, |ui| {
            answer = contents(ui, &name, pending.replaces);
        });
        if shown.dismissed {
            answer = answer.or(Some(Answer::Cancel));
        }
        let Some(answer) = answer else {
            return;
        };
        self.pending_replace = None;
        match answer {
            Answer::Replace => self.replace_file_of_pane(pending.pane_id, pending.then_close),
            Answer::UseFile => {
                if let Some(editor) = self.file_editor_mut(pending.pane_id) {
                    editor.use_file_text();
                }
                ctx.request_repaint();
            }
            Answer::Cancel => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// Draws the dialog's contents and clicks `label`, when it is there.
    fn click(label: &str, replaces: Replaces) -> Option<Answer> {
        let ctx = egui::Context::default();
        let mut at = None;
        let mut answer = None;
        for pressed in [None, None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            if let Some(pos) = at {
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = pressed {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let output = run_ui(&ctx, input, |ui| {
                answer = answer.or(contents(ui, "a.txt", replaces));
            });
            at = output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            });
        }
        answer
    }

    #[test]
    fn each_button_gives_its_answer() {
        let version = Replaces::AnotherVersion;
        assert_eq!(click(REPLACE, version), Some(Answer::Replace));
        assert_eq!(click(USE_FILE, version), Some(Answer::UseFile));
        assert_eq!(click(CANCEL, version), Some(Answer::Cancel));
    }

    #[test]
    fn a_version_the_editor_cannot_show_is_not_offered() {
        for replaces in [Replaces::NotUtf8, Replaces::Unreadable] {
            assert_eq!(click(USE_FILE, replaces), None);
            assert_eq!(click(REPLACE, replaces), Some(Answer::Replace));
        }
    }

    #[test]
    fn the_title_names_the_file() {
        assert_eq!(title("a.txt"), "Replace \u{201c}a.txt\u{201d}?");
    }
}
