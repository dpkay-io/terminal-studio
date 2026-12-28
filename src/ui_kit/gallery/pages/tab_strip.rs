use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::{Tab, TabStrip, TabTrailing};

/// Three tabs: one with a tooltip, a plain one and one with `trailing`.
fn tabs(ui: &egui::Ui, trailing: TabTrailing) -> [Option<Tab<'static>>; 3] {
    [
        Some(Tab::new(ui.scope_id().with(0), "Directory").tip("Directory (\u{2318}1)".into())),
        Some(Tab::new(ui.scope_id().with(1), "Git Diff (2)")),
        Some(Tab::new(ui.scope_id().with(2), "読んで 📘.md").trailing(trailing)),
    ]
}

fn close() -> TabTrailing {
    TabTrailing::Close {
        tip: "Close tab".into(),
    }
}

pub(super) const PAGE: Page = Page {
    name: "tab_strip",
    on: Surface::Panel,
    specimens: &[
        // Its tabs are those of `tabs()`, written out for whoever copies them.
        specimen!("first chosen", Rest, |ui| {
            let directory = Tab::new(ui.scope_id().with(0), "Directory");
            let git = Tab::new(ui.scope_id().with(1), "Git Diff (2)");
            let file = Tab::new(ui.scope_id().with(2), "読んで 📘.md");
            let close = TabTrailing::Close {
                tip: "Close tab".into(),
            };
            TabStrip::new(
                ui.scope_id().with("strip"),
                [
                    Some(directory.tip("Directory (\u{2318}1)".into())),
                    Some(git),
                    Some(file.trailing(close)),
                ],
            )
            .active(Some(0))
            .show(ui)
        }),
        specimen!("hovered, with a tooltip", Hover, |ui| {
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, close())).show(ui)
        }),
        specimen!("close button hovered", Hover, |ui| {
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, close()))
                .show(ui)
                .close[2]
                .clone()
        }),
        specimen!("focused", Focus, |ui| {
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, close())).show(ui)
        }),
        specimen!("menu arrow", Rest, |ui| {
            let shut = TabTrailing::Menu { open: false };
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, shut)).show(ui)
        }),
        specimen!("menu arrow, open", Rest, |ui| {
            let open = TabTrailing::Menu { open: true };
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, open)).show(ui)
        }),
        specimen!("narrow, more to the right", Rest, |ui| {
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, close()))
                .active(Some(0))
                .show(narrow(ui))
        }),
        specimen!("narrow, scrolled, more to the left", Wheel, |ui| {
            TabStrip::new(ui.scope_id().with("strip"), tabs(ui, close()))
                .active(Some(2))
                .show(narrow(ui))
        }),
    ],
};
