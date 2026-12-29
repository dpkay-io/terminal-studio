//! The Directory tab: the folder's tree, or the files a search found.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::app::drag;
use crate::app::folder_listings::{FolderListings, Listing};
use crate::ui_kit::{EmptyState, MenuItem};

/// A search that takes longer than this says so; until then, what was found
/// for the words before stays.
pub(in crate::app) const SEARCHING_SHOWN_AFTER: Duration = Duration::from_millis(200);

/// What the Directory tab says without a folder to list.
pub(in crate::app) fn no_folder_text(has_tab: bool) -> &'static str {
    if has_tab {
        "(this tab has no folder yet)"
    } else {
        "(no active session)"
    }
}

const REVEAL_HIGHLIGHT_DURATION: std::time::Duration = std::time::Duration::from_millis(1500);

pub(in crate::app) struct RevealState {
    pub(in crate::app) path: Option<PathBuf>,
    pub(in crate::app) highlight: Option<(PathBuf, std::time::Instant)>,
}

/// The tree of a folder; nothing while it is read for the first time.
#[expect(clippy::too_many_lines, reason = "restructure: Task 15")]
pub(in crate::app) fn render_dir_tree(
    ui: &mut egui::Ui,
    listing: Option<&Listing>,
    open_editor: &mut Option<PathBuf>,
    open_terminal_at: &mut Option<PathBuf>,
    folders: &mut FolderListings,
    drag_state: &mut drag::DragState,
    reveal: &mut RevealState,
) {
    use crate::theme;
    let entries = match listing {
        None => return,
        Some(Ok(entries)) if !entries.is_empty() => entries,
        Some(none) => {
            EmptyState::new(none.as_ref().err().map_or("(empty directory)", |why| why)).show(ui);
            return;
        }
    };

    // Expire stale highlight
    if let Some((_, t)) = reveal.highlight.as_ref() {
        if crate::clock::elapsed(*t) >= REVEAL_HIGHLIGHT_DURATION {
            reveal.highlight = None;
        }
    }

    ui.spacing_mut().item_spacing.y = theme::SP_1;

    for entry in entries.iter() {
        let is_reveal_ancestor = reveal
            .path
            .as_ref()
            .map(|rp| rp.starts_with(&entry.path) && *rp != entry.path)
            .unwrap_or(false);
        let is_reveal_target = reveal
            .path
            .as_ref()
            .map(|rp| *rp == entry.path)
            .unwrap_or(false);
        let highlight_alpha = reveal
            .highlight
            .as_ref()
            .filter(|(p, _)| *p == entry.path)
            .map(|(_, t)| {
                let elapsed = crate::clock::elapsed(*t).as_secs_f32();
                let total = REVEAL_HIGHLIGHT_DURATION.as_secs_f32();
                (1.0 - (elapsed / total)).clamp(0.0, 1.0)
            });
        let is_highlighted = is_reveal_target || highlight_alpha.is_some();

        if entry.is_dir {
            let id = ui.make_persistent_id(&entry.path);
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            );
            if is_reveal_ancestor && !state.is_open() {
                state.set_open(true);
            }
            let chevron = if state.is_open() { "▼" } else { "▶" };
            let resp = ui
                .add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} {}", chevron, entry.name))
                            .color(theme::active().fg_dir_entry)
                            .size(theme::FONT_UI_MD),
                    )
                    .truncate()
                    .sense(egui::Sense::click()),
                )
                .on_hover_text("Double-click to open terminal here");
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.double_clicked() {
                *open_terminal_at = Some(entry.path.clone());
            } else if resp.clicked() {
                state.toggle(ui);
            }
            resp.context_menu(|ui| {
                dir_entry_context_menu(ui, &entry.path);
            });
            state.show_body_indented(&resp, ui, |ui| {
                let children = folders.get(&entry.path, ui.ctx());
                render_dir_tree(
                    ui,
                    children.as_ref(),
                    open_editor,
                    open_terminal_at,
                    folders,
                    drag_state,
                    reveal,
                );
            });
        } else {
            let ext = entry
                .path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            let is_md = ext == "md";
            let base_color = if is_md {
                theme::active().fg_md_file
            } else {
                theme::active().fg_other_file
            };

            let text_color = if is_highlighted {
                theme::active().fg_path
            } else {
                base_color
            };
            let mut label = egui::RichText::new(format!("{} {}", file_icon(ext), entry.name))
                .color(text_color)
                .size(theme::FONT_UI_MD);
            if is_highlighted {
                label = label.strong();
            }

            let resp = ui
                .add(
                    egui::Label::new(label)
                        .truncate()
                        .sense(egui::Sense::click_and_drag()),
                )
                .on_hover_text(&entry.name);

            if is_highlighted {
                let alpha = highlight_alpha.unwrap_or(1.0);
                let bg_rect = resp.rect.expand2(egui::vec2(2.0, 1.0));
                ui.painter().rect_filled(
                    bg_rect,
                    crate::theme::R_SM,
                    theme::active()
                        .accent
                        .linear_multiply(theme::BLEND_SUBTLE * alpha),
                );
            }

            if is_reveal_target {
                resp.scroll_to_me(Some(egui::Align::Center));
                reveal.highlight = Some((entry.path.clone(), crate::clock::now()));
                reveal.path = None;
                ui.ctx().request_repaint();
            }

            if highlight_alpha.is_some() {
                ui.ctx().request_repaint();
            }

            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                *open_editor = Some(entry.path.clone());
            }
            if resp.drag_started() {
                let origin = resp.interact_pointer_pos().unwrap_or_default();
                drag_state.set_payload(
                    drag::DragPayload::File(entry.path.clone()),
                    origin,
                    &entry.name,
                );
            }
            resp.context_menu(|ui| {
                dir_entry_context_menu(ui, &entry.path);
            });
        }
    }
}

pub(in crate::app) fn render_flat_file_list(
    ui: &mut egui::Ui,
    found: &crate::file_search_worker::Found,
    root: &Path,
    open_editor: &mut Option<PathBuf>,
    drag_state: &mut drag::DragState,
) {
    use crate::theme;
    if found.matches.is_empty() {
        if found.completed {
            EmptyState::new("No matching files").show(ui);
        }
        return;
    }

    ui.spacing_mut().item_spacing.y = 2.0;
    for entry in found.matches.iter() {
        let ext = entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let is_md = ext == "md";
        let color = if is_md {
            theme::active().fg_md_file
        } else {
            theme::active().fg_other_file
        };
        let rel = entry.path.strip_prefix(root).unwrap_or(&entry.path);
        let display = rel.display().to_string();
        let resp = ui
            .add(
                egui::Label::new(
                    egui::RichText::new(format!("{} {}", file_icon(ext), display))
                        .color(color)
                        .size(theme::FONT_UI_MD),
                )
                .truncate()
                .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_text(entry.path.display().to_string());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *open_editor = Some(entry.path.clone());
        }
        if resp.drag_started() {
            let origin = resp.interact_pointer_pos().unwrap_or_default();
            drag_state.set_payload(
                drag::DragPayload::File(entry.path.clone()),
                origin,
                &display,
            );
        }
        resp.context_menu(|ui| {
            dir_entry_context_menu(ui, &entry.path);
        });
    }
}

fn dir_entry_context_menu(ui: &mut egui::Ui, path: &Path) {
    if MenuItem::new("Copy path").clicked(ui) {
        let text = path.display().to_string();
        crate::util::spawn_tracked(move || {
            let _ = crate::desktop::desktop().set_clipboard(text);
        });
        ui.close();
    }
    if MenuItem::new(crate::util::REVEAL_IN_FILE_MANAGER_LABEL).clicked(ui) {
        crate::desktop::desktop().reveal(path);
        ui.close();
    }
}

pub(in crate::app) fn file_icon(ext: &str) -> &'static str {
    match ext {
        "rs" => "⚙",
        "md" => "📝",
        "toml" | "yaml" | "yml" => "≡",
        "json" => "≡",
        "txt" => "≡",
        "sh" | "bat" | "ps1" | "cmd" => "▸",
        "py" => "▸",
        "js" | "ts" | "jsx" | "tsx" => "▸",
        _ => "·",
    }
}
