//! The right panel's tab for Markdown files: its name, the file it shows,
//! and, for several of them, the menu under it (each file with a × to close
//! it, then Close All).

use super::actions::RightPanelAction;
use crate::app::markdown::render_markdown;
use crate::app::markdown_texts::{MarkdownText, MarkdownTexts};
use crate::app::ui::{self, preview_header};
use crate::theme;
use crate::ui_kit::{self, BareButton, Danger, MenuItem};
use std::path::{Path, PathBuf};

/// The narrowest the list is.
const LIST_MIN_W: f32 = 200.0;

/// How much of the window's height the files may take before they scroll,
/// and the least they are given.
const LIST_HEIGHT_SHARE: f32 = 0.5;
const LIST_MIN_MAX_H: f32 = 120.0;

/// The tab names the file `shown`, else the first, and says how many there
/// are; no tab without files.
pub(super) fn md_tab_label(shown: Option<&PathBuf>, files: &[PathBuf]) -> Option<String> {
    let path = shown.or(files.first()).filter(|_| !files.is_empty())?;
    let name = ui::file_name(path);
    Some(match files.len() {
        1 => name,
        count => format!("{name} ({count})"),
    })
}

#[derive(Default)]
pub(super) struct MdFilesChoice {
    pub show: Option<PathBuf>,
    pub close: Option<PathBuf>,
    pub close_all: bool,
}

/// The menu of `files` under `tab`, which a click on it opens and shuts.
/// `shown` is the file the panel shows.
pub(super) fn md_files_menu(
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
                        let name = ui::file_name(path);
                        let row = |ui: &mut egui::Ui| {
                            let entry = MenuItem::new(&name).small().checked(shown == Some(path));
                            if entry.clicked(ui) {
                                choice.show = Some(path.clone());
                            }
                            let right = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(right, |ui| {
                                let close = BareButton::new("×").colour(t.overlay1).small();
                                if close.show(ui).on_hover_text("Close").clicked() {
                                    choice.close = Some(path.clone());
                                }
                            });
                        };
                        ui_kit::known_row(ui, path, |ui| ui.horizontal(row));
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

/// The content of the Markdown tab showing `path`.
pub(super) fn show(
    ui: &mut egui::Ui,
    path: &Path,
    texts: &mut MarkdownTexts,
    actions: &mut Vec<RightPanelAction>,
) {
    let text = texts.get(path, ui.ctx());
    if md_file_view(ui, path, text.as_ref()) {
        actions.push(RightPanelAction::OpenMarkdown(path.to_path_buf()));
    }
}

/// The panel under the tab: the notes header's row, with the name and the
/// same ⬜ that opens it in a pane (always a preview here, so no 👁), and the
/// file. Whether the ⬜ was clicked.
fn md_file_view(ui: &mut egui::Ui, path: &Path, text: Option<&MarkdownText>) -> bool {
    let name = ui::file_name(path);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{click_at, run_ui};

    fn files() -> Vec<PathBuf> {
        ["/w/a.md", "/w/b.md"].map(PathBuf::from).to_vec()
    }

    #[test]
    fn the_tab_names_the_shown_file_and_counts_them() {
        let files = files();
        assert_eq!(md_tab_label(None, &[]), None);
        assert_eq!(md_tab_label(Some(&files[1]), &[]), None);
        assert_eq!(md_tab_label(None, &files[..1]).as_deref(), Some("a.md"));
        assert_eq!(md_tab_label(None, &files).as_deref(), Some("a.md (2)"));
        let shown = md_tab_label(Some(&files[1]), &files);
        assert_eq!(shown.as_deref(), Some("b.md (2)"));
    }

    /// Opens the menu by its tab and presses the `nth` text that reads
    /// `text`: what it answered.
    fn pick(text: &str, nth: usize) -> MdFilesChoice {
        let ctx = egui::Context::default();
        let popup = egui::Id::unique("md_files_under_test");
        let files = files();
        let mut choice = MdFilesChoice::default();
        let mut tab = egui::Rect::NOTHING;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 500.0),
                )),
                ..Default::default()
            };
            let output = run_ui(&ctx, input, |ui| {
                let response = MenuItem::new("tab").show(ui);
                tab = response.rect;
                let got = md_files_menu(&response, popup, &files, Some(&files[1]));
                choice.show = got.show.or(choice.show.take());
                choice.close = got.close.or(choice.close.take());
                choice.close_all |= got.close_all;
            });
            (output, tab)
        };
        let (_, tab) = frame(Vec::new());
        frame(vec![egui::Event::PointerMoved(tab.center())]);
        frame(click_at(tab.center()).events);
        frame(Vec::new());
        let (output, _) = frame(Vec::new());
        let at = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .nth(nth)
            .unwrap_or_else(|| panic!("{text} is in the menu"));
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(click_at(at).events);
        choice
    }

    #[test]
    fn each_thing_in_the_menu_answers_for_itself() {
        let files = files();
        let shown = pick("a.md", 0);
        assert_eq!(shown.show.as_ref(), Some(&files[0]));
        assert!(shown.close.is_none() && !shown.close_all);
        let closed = pick("\u{d7}", 1);
        assert_eq!(closed.close.as_ref(), Some(&files[1]));
        assert!(closed.show.is_none() && !closed.close_all);
        let all = pick("Close All (2)", 0);
        assert!(all.close_all && all.show.is_none() && all.close.is_none());
    }
}
