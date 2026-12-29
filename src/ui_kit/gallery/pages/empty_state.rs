use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{EmptyState, FillSize};

pub(super) const PAGE: Page = Page {
    name: "empty_state",
    on: Surface::Panel,
    specimens: &[
        specimen!("inline", Rest, |ui| EmptyState::new("(empty directory)")
            .show(ui)),
        specimen!("fill, notice", Rest, |ui| EmptyState::new("Binary file")
            .fill(FillSize::Notice)
            .show(ui)),
        specimen!("fill, terminal", Rest, |ui| EmptyState::new("No sessions")
            .fill(FillSize::Term)
            .show(ui)),
        specimen!("fill, body", Rest, |ui| EmptyState::new("No matches")
            .fill(FillSize::Body)
            .show(ui)),
        specimen!("with a hint", Rest, |ui| EmptyState::new("Nothing closed")
            .hint("Closed sessions are listed here")
            .show(ui)),
        specimen!("narrow", Rest, |ui| EmptyState::new(
            "No files match what was typed"
        )
        .show(narrow(ui))),
        specimen!("CJK and emoji", Rest, |ui| EmptyState::new(
            "何もありません 🌱"
        )
        .show(ui)),
    ],
};
