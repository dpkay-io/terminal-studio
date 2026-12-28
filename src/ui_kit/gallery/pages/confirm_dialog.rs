use crate::ui_kit::gallery::shown::{opened, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{ConfirmDialog, Consequence};

pub(super) const PAGE: Page = Page {
    name: "confirm_dialog",
    on: Surface::Dialog,
    specimens: &[
        specimen!("loses", Click, |ui| opened(ui, |ctx, id| {
            let lost = Consequence::Loses { note: None };
            let ask = ConfirmDialog::new(id, "Quit", "Quit with 3 sessions?".into(), "Quit", lost);
            ask.show(ctx).is_some()
        })),
        specimen!("loses, with a note", Click, |ui| opened(ui, |ctx, id| {
            let note = Some("2 files have unsaved changes.".into());
            let lost = Consequence::Loses { note };
            let ask =
                ConfirmDialog::new(id, "Close All", "Close 3 sessions?".into(), "Close", lost);
            ask.show(ctx).is_some()
        })),
        specimen!("for good", Click, |ui| opened(ui, |ctx, id| {
            let ask = ConfirmDialog::new(
                id,
                "Delete File",
                "Delete 設定.json 🗑?".into(),
                "Delete",
                Consequence::ForGood,
            );
            ask.cancel("Keep").show(ctx).is_some()
        })),
    ],
};
