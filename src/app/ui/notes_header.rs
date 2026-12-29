//! The notes header, the same in the right panel's notes and in a notes
//! pane: the title row every Markdown view shares (`preview_header`: the
//! title, the preview toggle 👁 beside it), a warning (⚠) only while
//! something is wrong, and on the right the notes file button (⚙) with its
//! menu, before whatever buttons the caller adds.
//!
//! A note lives in Terminal Studio's own file unless the user picks a file
//! of their own (an Obsidian vault page, a text file), which is then edited
//! both here and in other apps.

mod file_menu;

use std::path::{Path, PathBuf};

use file_menu::{file_button, file_label, FILE_ICON};

use super::preview_header::{
    HeaderResponse, PreviewTips, PreviewToggle, TitleBadge, TitleRow, ICON_GAP,
};
use crate::notes::{NoteKey, NoteStatus};
use crate::theme;
use crate::ui_kit;

/// Shown while saving or linking has a problem.
const PROBLEM_ICON: &str = "\u{26A0}";

/// Something asked of a notes header's file menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) enum NoteLinkAction {
    /// Pick an existing file to link.
    PickExisting(NoteKey),
    /// Pick where to create a file to link.
    PickNew(NoteKey),
    /// Go back to the app's own file.
    Unlink(NoteKey),
    CopyPath(PathBuf),
    Reveal(PathBuf),
}

/// What a notes header shows for its note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct NotesHeaderInfo {
    pub(in crate::app) key: NoteKey,
    /// "Notes · <workspace>".
    pub(in crate::app) title: String,
    /// The user's file the note is linked to.
    pub(in crate::app) link: Option<PathBuf>,
    /// The file the note is kept in: `link`, else the app's own.
    pub(in crate::app) file: Option<PathBuf>,
    pub(in crate::app) status: NoteStatus,
}

impl NotesHeaderInfo {
    /// Whether the note is Markdown, so it can be previewed: the app's own
    /// files are; a linked file is when its name says so (not a `.txt`).
    pub(in crate::app) fn is_markdown(&self) -> bool {
        note_is_markdown(self.link.as_deref())
    }
}

/// Whether a note linked to `link` (`None`: kept in the app's own file) is
/// Markdown. Pure.
pub(in crate::app) fn note_is_markdown(link: Option<&std::path::Path>) -> bool {
    link.is_none_or(crate::util::is_markdown_path)
}

/// A notes header to draw.
pub(in crate::app) struct NotesHeader<'a> {
    pub(in crate::app) info: &'a NotesHeaderInfo,
    /// What the title says ("Notes", "Notes · api").
    pub(in crate::app) title: &'a str,
    pub(in crate::app) title_size: f32,
    /// Whether the preview is showing; `None` hides the toggle (not
    /// Markdown, or nothing shown under the header).
    pub(in crate::app) previewing: Option<bool>,
    pub(in crate::app) preview_tips: &'a PreviewTips,
}

impl NotesHeader<'_> {
    /// Draws the header one row high across the space given. `trailing`
    /// adds the caller's buttons at the far right, rightmost first; the
    /// notes file button goes just left of them. What the file menu asks
    /// is pushed to `actions`.
    pub(in crate::app) fn show(
        self,
        ui: &mut egui::Ui,
        actions: &mut Vec<NoteLinkAction>,
        trailing: impl FnOnce(&mut egui::Ui),
    ) -> HeaderResponse {
        let problem = problem_line(self.info.link.as_deref(), &self.info.status);
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::HEADER_H),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = ICON_GAP;
                trailing(ui);
                file_button(ui, self.info, problem.as_ref(), actions);
                let badge = problem.as_ref().map(|p| TitleBadge {
                    width: BADGE_W,
                    draw: Box::new(move |ui: &mut egui::Ui| problem_badge(ui, p)),
                });
                TitleRow {
                    title: self.title,
                    title_size: self.title_size,
                    toggle: self.previewing.map(|on| PreviewToggle {
                        on,
                        tips: self.preview_tips,
                    }),
                }
                .show(ui, badge)
            },
        )
        .inner
    }
}

/// The ⚠'s width.
const BADGE_W: f32 = theme::ICON_MD + 2.0 * theme::ICON_PAD;

/// How a problem reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Warning,
    Error,
}

/// What is wrong with a note's file, for the ⚠ and its tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProblemLine {
    /// The short form ("todo.md is missing"), the tooltip's first line.
    text: String,
    tone: Tone,
    /// What happened and what to do.
    tip: String,
}

/// What is wrong, or `None` while the note saves fine.
fn problem_line(link: Option<&Path>, status: &NoteStatus) -> Option<ProblemLine> {
    match status {
        NoteStatus::Synced => None,
        NoteStatus::LinkFailed(reason) => Some(ProblemLine {
            text: "Link failed".into(),
            tone: Tone::Error,
            tip: format!("Could not use that file: {reason}.\nThese notes stay where they were."),
        }),
        NoteStatus::Failed(reason) => Some(ProblemLine {
            text: "Not saved".into(),
            tone: Tone::Error,
            tip: format!(
                "Could not save to {}: {reason}.\nYour text is kept here and saving is \
                 tried again.",
                link.map(|p| p.display().to_string())
                    .unwrap_or_else(|| "the notes file".into())
            ),
        }),
        NoteStatus::Missing => {
            let path = link?;
            Some(ProblemLine {
                text: format!("{} is missing", file_label(path)),
                tone: Tone::Warning,
                tip: format!(
                    "{} was moved or deleted.\nYour text is kept here: typing writes the \
                     file again, or choose another file ({FILE_ICON}).",
                    path.display()
                ),
            })
        }
    }
}

/// The ⚠, coloured by how bad it is; the tooltip says what happened.
fn problem_badge(ui: &mut egui::Ui, problem: &ProblemLine) {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(BADGE_W, theme::HEADER_H), egui::Sense::hover());
    let colour = tone_color(problem.tone);
    let icon = PROBLEM_ICON.to_owned();
    let glyph = ui_kit::unwrapped_sized(ui, icon, theme::FONT_UI_MD, colour);
    let at = egui::Align2::CENTER_CENTER.anchor_size(rect.center(), glyph.size());
    ui.painter().galley(at.min, glyph, colour);
    ui_kit::full_hover_text(resp, &format!("{}\n{}", problem.text, problem.tip));
}

fn tone_color(tone: Tone) -> egui::Color32 {
    let t = theme::active();
    match tone {
        Tone::Warning => t.warning,
        Tone::Error => t.error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    pub(super) const OWN: &str = "/cfg/notes/api.md";
    pub(super) const VAULT: &str = "/vault/todo.md";

    pub(super) fn info(link: Option<&str>, status: NoteStatus) -> NotesHeaderInfo {
        NotesHeaderInfo {
            key: Some(1),
            title: "Notes \u{00b7} api".into(),
            link: link.map(PathBuf::from),
            file: Some(PathBuf::from(link.unwrap_or(OWN))),
            status,
        }
    }

    #[test]
    fn a_note_that_saves_fine_shows_no_problem() {
        assert_eq!(problem_line(None, &NoteStatus::Synced), None);
        assert_eq!(
            problem_line(Some(Path::new(VAULT)), &NoteStatus::Synced),
            None
        );
    }

    #[test]
    fn problems_say_what_happened() {
        let path = Some(Path::new(VAULT));
        let missing = problem_line(path, &NoteStatus::Missing).unwrap();
        assert_eq!(missing.text, "todo.md is missing");
        assert_eq!(missing.tone, Tone::Warning);

        let failed = problem_line(path, &NoteStatus::Failed("disk full".into())).unwrap();
        assert_eq!(failed.text, "Not saved");
        assert_eq!(failed.tone, Tone::Error);
        assert!(failed.tip.contains("/vault/todo.md: disk full"));

        let own_failed = problem_line(None, &NoteStatus::Failed("denied".into())).unwrap();
        assert!(own_failed.tip.contains("the notes file: denied"));

        let link = problem_line(
            None,
            &NoteStatus::LinkFailed("it is not a text file".into()),
        )
        .unwrap();
        assert_eq!(link.text, "Link failed");
        assert!(link.tip.contains("it is not a text file"));
    }

    #[test]
    fn only_markdown_notes_can_be_previewed() {
        assert!(info(None, NoteStatus::Synced).is_markdown());
        assert!(info(Some(VAULT), NoteStatus::Synced).is_markdown());
        assert!(!info(Some("/vault/todo.txt"), NoteStatus::Synced).is_markdown());
        assert!(note_is_markdown(Some(Path::new("/vault/Todo.MARKDOWN"))));
    }

    pub(super) fn click(pos: egui::Pos2) -> egui::RawInput {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        egui::RawInput {
            events: vec![egui::Event::PointerMoved(pos), press(true), press(false)],
            ..Default::default()
        }
    }

    /// One frame of `draw`; what it returns.
    pub(super) fn frame<T>(
        ctx: &egui::Context,
        input: egui::RawInput,
        mut draw: impl FnMut(&mut egui::Ui) -> T,
    ) -> T {
        let mut out = None;
        let _ = run_ui(ctx, input, |ui| out = Some(draw(ui)));
        out.expect("the frame ran")
    }

    /// One frame of a header with a preview toggle across the screen; the
    /// rects of its title, toggle and file button (the rightmost square, no
    /// buttons being added after it), and whether its title / toggle was
    /// clicked.
    fn header_frame(
        ctx: &egui::Context,
        info: &NotesHeaderInfo,
        input: egui::RawInput,
    ) -> ([egui::Rect; 3], bool, bool) {
        let mut actions = Vec::new();
        let tips = PreviewTips::new(str::to_string);
        let out = frame(ctx, input, |ui| {
            let r = NotesHeader {
                info,
                title: &info.title,
                title_size: theme::FONT_UI_MD,
                previewing: Some(false),
                preview_tips: &tips,
            }
            .show(ui, &mut actions, |_| {});
            let toggle = r.preview.as_ref().expect("a toggle");
            let right = ui.max_rect().right();
            let gear = egui::Rect::from_min_max(
                egui::pos2(right - theme::HEADER_H, r.title.rect.top()),
                egui::pos2(right, r.title.rect.bottom()),
            );
            (
                [r.title.rect, toggle.rect, gear],
                r.title.clicked(),
                r.preview_toggled(),
            )
        });
        assert!(actions.is_empty(), "the header itself picks nothing");
        out
    }

    #[test]
    fn the_toggle_sits_by_the_title_and_the_gear_opens_the_menu() {
        let ctx = egui::Context::default();
        let own = info(None, NoteStatus::Synced);
        let ([title, toggle, gear], ..) = header_frame(&ctx, &own, egui::RawInput::default());
        assert!(
            title.right() <= toggle.left(),
            "the toggle is beside the title"
        );
        assert!(toggle.right() < gear.left(), "the gear is on the right");

        let (_, title_clicked, toggled) = header_frame(&ctx, &own, click(title.center()));
        assert!(
            !title_clicked && !toggled,
            "a click on the title does nothing (it never collapses the notes)"
        );
        let (_, title_clicked, toggled) = header_frame(&ctx, &own, click(toggle.center()));
        assert!(toggled && !title_clicked);

        assert!(!egui::Popup::is_any_open(&ctx));
        header_frame(&ctx, &own, click(gear.center()));
        assert!(egui::Popup::is_any_open(&ctx), "a click opens the menu");
    }

    #[test]
    fn a_long_title_never_pushes_the_icons_out() {
        const WIDTH: f32 = 200.0;
        let ctx = egui::Context::default();
        let mut long = info(None, NoteStatus::Failed("denied".into()));
        long.title = "Notes \u{00b7} a workspace with a very long name indeed ".repeat(4);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(WIDTH, 100.0),
            )),
            ..Default::default()
        };
        // The second frame lays out at the screen size the first one took.
        header_frame(&ctx, &long, input());
        let ([title, toggle, gear], ..) = header_frame(&ctx, &long, input());
        assert!(title.right() <= toggle.left());
        assert!(toggle.right() < gear.left());
        assert!(gear.right() <= WIDTH, "the gear stays on screen");
    }
}
