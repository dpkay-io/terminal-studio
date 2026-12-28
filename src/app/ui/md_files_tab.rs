//! The right panel's tab for Markdown files: its name, the file it shows,
//! and, for several of them, the menu under it (each file with a × to close
//! it, then Close All).

use super::preview_header;
use crate::app::markdown::render_markdown;
use crate::app::markdown_texts::MarkdownText;
use crate::theme;
use crate::ui_kit::{self, Danger, MenuItem};
use std::path::{Path, PathBuf};

/// The narrowest the list is.
const LIST_MIN_W: f32 = 200.0;
/// How much of the window's height the files may take before they scroll,
/// and the least they are given.
const LIST_HEIGHT_SHARE: f32 = 0.5;
const LIST_MIN_MAX_H: f32 = 120.0;

/// The tab names the file `shown`, else the first, and says how many there
/// are; no tab without files.
pub(in crate::app) fn md_tab_label(shown: Option<&PathBuf>, files: &[PathBuf]) -> Option<String> {
    let path = shown.or(files.first()).filter(|_| !files.is_empty())?;
    let name = super::file_name(path);
    Some(match files.len() {
        1 => name,
        count => format!("{name} ({count})"),
    })
}

#[derive(Default)]
pub(in crate::app) struct MdFilesChoice {
    pub show: Option<PathBuf>,
    pub close: Option<PathBuf>,
    pub close_all: bool,
}

/// The menu of `files` under `tab`, which a click on it opens and shuts.
/// `shown` is the file the panel shows.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
pub(in crate::app) fn md_files_menu(
    tab: &egui::Response,
    popup_id: egui::Id,
    files: &[PathBuf],
    shown: Option<&PathBuf>,
) -> MdFilesChoice {
    let mut choice = MdFilesChoice::default();
    let screen_h = tab.ctx.content_rect().height();
    let max_h = (screen_h * LIST_HEIGHT_SHARE).max(LIST_MIN_MAX_H);
    ui_kit::popup_below(
        tab,
        popup_id,
        tab.clicked().then_some(egui::SetOpenCommand::Toggle),
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            let t = theme::active();
            ui.set_min_width(LIST_MIN_W);
            egui::ScrollArea::vertical()
                .max_height(max_h)
                .show(ui, |ui| {
                    for path in files {
                        let name = super::file_name(path);
                        ui.horizontal(|ui| {
                            let entry = MenuItem::new(&name).small().checked(shown == Some(path));
                            if entry.clicked(ui) {
                                choice.show = Some(path.clone());
                            }
                            let right = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(right, |ui| {
                                let cross = egui::RichText::new("×")
                                    .size(theme::FONT_UI_SM)
                                    .color(t.overlay1);
                                let close = ui.add(egui::Button::new(cross).frame(false));
                                if close.on_hover_text("Close").clicked() {
                                    choice.close = Some(path.clone());
                                }
                            });
                        });
                    }
                });
            ui.separator();
            let count = format!("Close All ({})", files.len());
            let close_all = MenuItem::new(&count)
                .small()
                .checked(false)
                .danger(Danger::Strong);
            choice.close_all = close_all.clicked(ui);
        },
    );
    choice
}

/// The panel under the tab: the notes header's row, with the name and the
/// same ⬜ that opens it in a pane (always a preview here, so no 👁), and the
/// file. Whether the ⬜ was clicked.
pub(in crate::app) fn md_file_view(
    ui: &mut egui::Ui,
    path: &Path,
    text: Option<&MarkdownText>,
) -> bool {
    let name = super::file_name(path);
    let mut open = false;
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), theme::HEADER_H),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = preview_header::ICON_GAP;
            open = preview_header::open_in_pane_button(ui).clicked();
            preview_header::TitleRow {
                title: &name,
                title_size: theme::FONT_UI_MD,
                toggle: None,
            }
            .show(ui, None);
        },
    );
    ui.separator();
    let content = match text {
        Some(Ok(text)) => text.as_str(),
        Some(Err(why)) => why,
        None => "",
    };
    let width = ui.available_width().max(0.0);
    ui.push_id("right_panel_md", |ui| {
        ui.set_max_width(width);
        ui.set_min_width(0.0);
        render_markdown(ui, content);
    });
    open
}
