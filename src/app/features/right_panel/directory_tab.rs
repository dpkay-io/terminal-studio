//! The Directory tab: the folder's tree, or the files a search found.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::actions::RightPanelAction;
use super::data::RightPanelData;
use super::state::RightPanelState;
use super::view::RightPanelParts;
use crate::app::drag;
use crate::app::file_browser::FileEntry;
use crate::app::folder_listings::{FolderListings, Listing};
use crate::app::next_frame::SearchBox;
use crate::file_search_worker::Found;
use crate::theme;
use crate::ui_kit::{EmptyState, MenuItem, SearchField, SmallAccentButton};
use crate::workspace::WorkspaceStore;

/// A search that takes longer than this says so; until then, what was found
/// for the words before stays.
const SEARCHING_SHOWN_AFTER: Duration = Duration::from_millis(200);

/// What the Directory tab says without a folder to list.
fn no_folder_text(has_tab: bool) -> &'static str {
    if has_tab {
        "(this tab has no folder yet)"
    } else {
        "(no active session)"
    }
}

/// How soon the panel is drawn again while the search words still change.
const SEARCH_WAIT: Duration = Duration::from_millis(160);
/// The room the save button takes beside the path, and the least the path is
/// given.
const SAVE_BUTTON_W: f32 = 24.0;
const PATH_MIN_W: f32 = 20.0;

const REVEAL_HIGHLIGHT_DURATION: std::time::Duration = std::time::Duration::from_millis(1500);

/// The file to reveal in the tree, and the one just revealed.
struct RevealState {
    path: Option<PathBuf>,
    highlight: Option<(PathBuf, std::time::Instant)>,
}

/// What the rows of the tree change.
struct Tree<'a> {
    folders: &'a mut FolderListings,
    drag: &'a mut drag::DragState,
    actions: &'a mut Vec<RightPanelAction>,
    reveal: RevealState,
}

pub(in crate::app) fn show(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
    actions: &mut Vec<RightPanelAction>,
) {
    let Some(cwd) = data.cwd.as_ref() else {
        EmptyState::new(no_folder_text(data.has_tab)).show(ui);
        return;
    };
    folder_line(ui, cwd, parts.workspaces, actions);
    search_field(ui, parts, state);
    ui.add_space(theme::SP_2);
    if state.search_query.is_empty() {
        folder_tree(ui, data.listing.as_ref(), parts, state, actions);
    } else {
        search_results(ui, cwd, parts, state, actions);
    }
}

/// The folder's workspace and path, and a button to save it as one.
fn folder_line(
    ui: &mut egui::Ui,
    cwd: &Path,
    workspaces: &WorkspaceStore,
    actions: &mut Vec<RightPanelAction>,
) {
    ui.horizontal(|ui| {
        let already_saved = workspaces.find_for_path(cwd).is_some();
        let save_btn_reserve = if already_saved { 0.0 } else { SAVE_BUTTON_W };
        if let Some(ws) = workspaces.find_for_cwd(cwd) {
            let colour = theme::ensure_readable(ws.color, theme::active().mantle_rgb);
            let name = egui::RichText::new(&ws.name)
                .strong()
                .size(theme::FONT_UI_SM)
                .color(colour);
            ui.add(egui::Label::new(name).truncate())
                .on_hover_text(&ws.name);
            ui.label(
                egui::RichText::new("›")
                    .size(theme::FONT_UI_SM)
                    .color(theme::active().overlay0),
            );
        }
        let path_max = (ui.available_width() - save_btn_reserve).max(PATH_MIN_W);
        let room = egui::vec2(path_max, ui.spacing().interact_size.y);
        ui.allocate_ui(room, |ui| {
            let path = egui::RichText::new(theme::short_path(cwd))
                .monospace()
                .size(theme::FONT_UI_SM)
                .color(theme::active().fg_path);
            ui.add(egui::Label::new(path).truncate())
                .on_hover_text(cwd.display().to_string());
        });
        if !already_saved
            && SmallAccentButton::new("+")
                .show(ui)
                .on_hover_text("Save as workspace")
                .clicked()
        {
            actions.push(RightPanelAction::SaveAsWorkspace(cwd.to_path_buf()));
        }
    });
}

fn search_field(ui: &mut egui::Ui, parts: &mut RightPanelParts<'_>, state: &mut RightPanelState) {
    let focus = parts.next_frame.search_box_takes_keyboard(SearchBox::Files);
    let field = SearchField::new(parts.id("dir_search_input"), &mut state.search_query)
        .hint("Search files\u{2026}")
        .take_keyboard(focus)
        .show(ui);
    if field.escaped {
        state.search_query.clear();
        state.search_debouncer.reset();
        parts.file_search.cancel();
    }
    state.search_debouncer.update(&state.search_query);
}

/// Asks the worker once the words have settled, and lists what it has found.
fn search_results(
    ui: &mut egui::Ui,
    root: &Path,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
    actions: &mut Vec<RightPanelAction>,
) {
    if state.search_debouncer.ready() || !state.search_debouncer.pending() {
        parts.file_search.search(&state.search_query, root);
    } else {
        state.search_changed_at = crate::clock::now();
        ui.ctx().request_repaint_after(SEARCH_WAIT);
    }
    let found = parts.file_search.found(root);
    let shown_for = crate::clock::elapsed(state.search_changed_at);
    if found.completed || shown_for <= SEARCHING_SHOWN_AFTER {
        if !found.completed {
            ui.ctx().request_repaint_after(SEARCHING_SHOWN_AFTER);
        }
        render_flat_file_list(ui, &found, root, parts.drag, actions);
    } else {
        EmptyState::new("Searching…").show(ui);
    }
}

fn folder_tree(
    ui: &mut egui::Ui,
    listing: Option<&Listing>,
    parts: &mut RightPanelParts<'_>,
    state: &mut RightPanelState,
    actions: &mut Vec<RightPanelAction>,
) {
    let mut tree = Tree {
        folders: &mut state.folder_listings,
        drag: parts.drag,
        actions,
        reveal: RevealState {
            path: parts.next_frame.reveal_file.take(),
            highlight: state.reveal_highlight.take(),
        },
    };
    render_dir_tree(ui, listing, &mut tree);
    parts.next_frame.reveal_file = tree.reveal.path;
    state.reveal_highlight = tree.reveal.highlight;
}

/// The tree of a folder; nothing while it is read for the first time.
fn render_dir_tree(ui: &mut egui::Ui, listing: Option<&Listing>, tree: &mut Tree<'_>) {
    let entries = match listing {
        None => return,
        Some(Ok(entries)) if !entries.is_empty() => entries,
        Some(none) => {
            EmptyState::new(none.as_ref().err().map_or("(empty directory)", |why| why)).show(ui);
            return;
        }
    };

    // Expire stale highlight
    if let Some((_, t)) = tree.reveal.highlight.as_ref() {
        if crate::clock::elapsed(*t) >= REVEAL_HIGHLIGHT_DURATION {
            tree.reveal.highlight = None;
        }
    }

    ui.spacing_mut().item_spacing.y = theme::SP_1;

    for entry in entries.iter() {
        if entry.is_dir {
            folder_row(ui, entry, tree);
        } else {
            file_row(ui, entry, tree);
        }
    }
}

fn folder_row(ui: &mut egui::Ui, entry: &FileEntry, tree: &mut Tree<'_>) {
    let is_reveal_ancestor = tree
        .reveal
        .path
        .as_ref()
        .is_some_and(|rp| rp.starts_with(&entry.path) && *rp != entry.path);
    let id = ui.make_persistent_id(&entry.path);
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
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
        tree.actions
            .push(RightPanelAction::OpenTerminalAt(entry.path.clone()));
    } else if resp.clicked() {
        state.toggle(ui);
    }
    resp.context_menu(|ui| {
        dir_entry_context_menu(ui, &entry.path);
    });
    state.show_body_indented(&resp, ui, |ui| {
        let children = tree.folders.get(&entry.path, ui.ctx());
        render_dir_tree(ui, children.as_ref(), tree);
    });
}

fn file_row(ui: &mut egui::Ui, entry: &FileEntry, tree: &mut Tree<'_>) {
    let is_reveal_target = tree.reveal.path.as_ref() == Some(&entry.path);
    let highlight_alpha = tree
        .reveal
        .highlight
        .as_ref()
        .filter(|(p, _)| *p == entry.path)
        .map(|(_, t)| {
            let elapsed = crate::clock::elapsed(*t).as_secs_f32();
            let total = REVEAL_HIGHLIGHT_DURATION.as_secs_f32();
            (1.0 - (elapsed / total)).clamp(0.0, 1.0)
        });
    let is_highlighted = is_reveal_target || highlight_alpha.is_some();
    let (ext, base_color) = file_look(&entry.path);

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
            theme::R_SM,
            theme::active()
                .accent
                .linear_multiply(theme::BLEND_SUBTLE * alpha),
        );
    }

    if is_reveal_target {
        resp.scroll_to_me(Some(egui::Align::Center));
        tree.reveal.highlight = Some((entry.path.clone(), crate::clock::now()));
        tree.reveal.path = None;
        ui.ctx().request_repaint();
    }

    if highlight_alpha.is_some() {
        ui.ctx().request_repaint();
    }

    file_gestures(ui, resp, &entry.path, &entry.name, tree.drag, tree.actions);
}

/// The files a search found, by their paths under `root`.
fn render_flat_file_list(
    ui: &mut egui::Ui,
    found: &Found,
    root: &Path,
    drag: &mut drag::DragState,
    actions: &mut Vec<RightPanelAction>,
) {
    if found.matches.is_empty() {
        if found.completed {
            EmptyState::new("No matching files").show(ui);
        }
        return;
    }

    ui.spacing_mut().item_spacing.y = 2.0;
    for entry in found.matches.iter() {
        let (ext, color) = file_look(&entry.path);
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
        file_gestures(ui, resp, &entry.path, &display, drag, actions);
    }
}

/// A file's extension, and the colour its name has.
fn file_look(path: &Path) -> (&str, egui::Color32) {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let t = theme::active();
    let colour = if ext == "md" {
        t.fg_md_file
    } else {
        t.fg_other_file
    };
    (ext, colour)
}

/// What a file's row does: a click opens it, a drag carries it under the name
/// `label`, and it has a menu.
fn file_gestures(
    ui: &egui::Ui,
    resp: egui::Response,
    path: &Path,
    label: &str,
    drag: &mut drag::DragState,
    actions: &mut Vec<RightPanelAction>,
) {
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        actions.push(RightPanelAction::OpenFile(path.to_path_buf()));
    }
    if resp.drag_started() {
        let origin = resp.interact_pointer_pos().unwrap_or_default();
        drag.set_payload(drag::DragPayload::File(path.to_path_buf()), origin, label);
    }
    resp.context_menu(|ui| {
        dir_entry_context_menu(ui, path);
    });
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

fn file_icon(ext: &str) -> &'static str {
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
