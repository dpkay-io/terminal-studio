//! The text box a note is written in: the right panel's and a notes pane's.
//!
//! egui keeps a box's undo history under the box's id, whatever text the box
//! shows. The right panel has one box for every workspace's note, and a note
//! also changes without being typed in its box (the file it is linked to,
//! another program, another box). Undo would bring back the text from before
//! that, another workspace's included, and the app would save it over the
//! note. So the history is dropped whenever the box shows text it did not
//! leave itself: undo only takes back what was typed in this box.

use super::note_preview::NOTES_PLACEHOLDER;
use crate::notes::NoteKey;
use crate::theme;
use crate::ui_kit::TextEditFontHint as _;

/// Where a box remembers, beside egui's own state, what it last showed.
const SHOWN_SLOT: &str = "note_shown";

/// What a box showed when it was last drawn.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    note: NoteKey,
    text: u64,
}

impl Shown {
    fn new(note: NoteKey, text: &str) -> Self {
        Self {
            note,
            text: egui::util::hash(text),
        }
    }
}

/// Draws the box `id` with `note`'s `text`; `finish` sets what only one of
/// the boxes wants.
pub(in crate::app) fn note_text_box(
    ui: &mut egui::Ui,
    id: egui::Id,
    note: NoteKey,
    text: &mut String,
    finish: impl FnOnce(egui::TextEdit<'_>) -> egui::TextEdit<'_>,
) -> egui::Response {
    let slot = id.with(SHOWN_SLOT);
    let left = ui.data(|d| d.get_temp::<Shown>(slot));
    if left.is_some_and(|left| left != Shown::new(note, text)) {
        forget_undo(ui.ctx(), id);
    }
    let response = ui.add(finish(
        egui::TextEdit::multiline(text)
            .id(id)
            .font_with_hint(egui::TextStyle::Monospace, NOTES_PLACEHOLDER)
            .desired_width(f32::INFINITY)
            .frame(theme::frameless_text_edit()),
    ));
    ui.data_mut(|d| d.insert_temp(slot, Shown::new(note, text)));
    response
}

/// Drops the box's undo and redo history; its cursor stays.
fn forget_undo(ctx: &egui::Context, id: egui::Id) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state.clear_undoer();
        egui::TextEdit::store_state(ctx, id, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    const ALPHA: NoteKey = Some(1);
    const BETA: NoteKey = Some(2);
    /// Between two frames: longer than egui waits before it keeps an undo
    /// point (1 s without a change).
    const FRAME_GAP_SECS: f64 = 2.0;

    /// One box that has the keyboard, drawn a frame at a time.
    struct TextBox {
        ctx: egui::Context,
        time: f64,
    }

    impl TextBox {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                time: 0.0,
            }
        }

        /// A frame with `events` in which the box shows `note`'s `text`.
        fn frame(&mut self, note: NoteKey, text: &mut String, events: Vec<egui::Event>) {
            self.time += FRAME_GAP_SECS;
            let id = egui::Id::unique("note box under test");
            let input = egui::RawInput {
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let _ = run_ui(&self.ctx, input, |ui| {
                ui.memory_mut(|m| m.request_focus(id));
                note_text_box(ui, id, note, text, |text_box| text_box);
            });
        }

        /// The box shows the note until egui has kept its text to undo to.
        fn show(&mut self, note: NoteKey, text: &mut String) {
            for _ in 0..3 {
                self.frame(note, text, Vec::new());
            }
        }

        fn type_text(&mut self, note: NoteKey, text: &mut String, typed: &str) {
            self.frame(note, text, vec![egui::Event::Text(typed.into())]);
            self.show(note, text);
        }

        fn press_z(&mut self, note: NoteKey, text: &mut String, shift: egui::Modifiers) {
            let key = egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND | shift,
            };
            self.frame(note, text, vec![key]);
        }

        fn undo(&mut self, note: NoteKey, text: &mut String) {
            self.press_z(note, text, egui::Modifiers::NONE);
        }

        fn redo(&mut self, note: NoteKey, text: &mut String) {
            self.press_z(note, text, egui::Modifiers::SHIFT);
        }
    }

    #[test]
    fn undo_and_redo_step_through_what_was_typed() {
        let (mut text_box, mut text) = (TextBox::new(), String::from("plans"));
        text_box.show(ALPHA, &mut text);
        text_box.type_text(ALPHA, &mut text, "more ");
        let typed = text.clone();
        assert_ne!(typed, "plans", "the box took the typing");
        text_box.undo(ALPHA, &mut text);
        assert_eq!(text, "plans");
        text_box.redo(ALPHA, &mut text);
        assert_eq!(text, typed);
    }

    #[test]
    fn undo_never_brings_another_workspaces_note_back() {
        let mut text_box = TextBox::new();
        let (mut alpha, mut beta) = (String::from("alpha plans"), String::from("beta plans"));
        text_box.show(ALPHA, &mut alpha);
        text_box.type_text(ALPHA, &mut alpha, "x");
        text_box.show(BETA, &mut beta);
        text_box.undo(BETA, &mut beta);
        assert_eq!(beta, "beta plans");

        // What is typed there is taken back, and no further.
        text_box.type_text(BETA, &mut beta, "y");
        text_box.undo(BETA, &mut beta);
        text_box.undo(BETA, &mut beta);
        assert_eq!(beta, "beta plans");
    }

    #[test]
    fn notes_that_read_the_same_still_have_their_own_history() {
        let mut text_box = TextBox::new();
        let (mut alpha, mut beta) = (String::new(), String::new());
        text_box.type_text(ALPHA, &mut alpha, "secret");
        text_box.type_text(ALPHA, &mut alpha, "s");
        beta.clone_from(&alpha);
        text_box.show(BETA, &mut beta);
        text_box.undo(BETA, &mut beta);
        assert_eq!(beta, alpha);
    }

    #[test]
    fn undo_keeps_what_came_from_the_file() {
        let (mut text_box, mut text) = (TextBox::new(), String::from("own note"));
        text_box.show(ALPHA, &mut text);
        text_box.type_text(ALPHA, &mut text, "x");
        // Linked to a file, or changed by another program.
        text = "the file's text\n\nown note".into();
        text_box.show(ALPHA, &mut text);
        text_box.undo(ALPHA, &mut text);
        assert_eq!(text, "the file's text\n\nown note");
    }
}
