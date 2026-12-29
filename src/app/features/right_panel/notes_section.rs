//! The notes under the right panel's tabs, and the line between them.

use super::actions::RightPanelAction;
use super::data::RightPanelData;
use super::state::RightPanelView;
use super::view::RightPanelParts;
use crate::app::content_zoom;
use crate::app::layout_shortcuts::notes_text_id;
use crate::app::notes_link::notes_header_info;
use crate::app::preview_shortcut::{notes_preview_id, preview_tips};
use crate::app::shortcut_tips::shortcut_tooltip;
use crate::app::ui::note_preview::render_note_preview;
use crate::app::ui::note_text_box::note_text_box;
use crate::app::ui::notes_header::NotesHeader;
use crate::app::ui::preview_header::open_in_pane_button;
use crate::shortcuts::AppAction;
use crate::theme;
use crate::ui_kit::{collapse_arrow, scroll_area, PanelDivider, ScrollKind};

const TITLE: &str = "Notes";
/// The height of the line that is dragged.
const DIVIDER_H: f32 = 8.0;
/// The notes folded away: their title row alone.
const COLLAPSED_H: f32 = theme::HEADER_H;
/// The least the tabs and the open notes are given.
const PART_MIN_H: f32 = 60.0;
/// Notes dragged lower than this fold away.
const FOLD_BELOW_H: f32 = 40.0;

/// How the panel's height is shared.
#[derive(Clone, Copy)]
pub(in crate::app) struct Heights {
    pub(in crate::app) tabs: f32,
    pub(in crate::app) notes: f32,
    total: f32,
}

impl Heights {
    pub(in crate::app) fn of(view: &RightPanelView, total: f32) -> Self {
        let (tabs, notes) = if view.notes_collapsed {
            (total - COLLAPSED_H - DIVIDER_H, COLLAPSED_H)
        } else {
            let notes = (total * view.notes_ratio).max(PART_MIN_H);
            ((total - notes - DIVIDER_H).max(PART_MIN_H), notes)
        };
        Self { tabs, notes, total }
    }
}

/// Resizes the notes by a drag of the line, `down` being positive; far enough
/// down folds them away, and up from folded opens them.
fn drag_line(view: &mut RightPanelView, heights: Heights, down: f32) {
    let from = if view.notes_collapsed {
        COLLAPSED_H
    } else {
        heights.notes
    };
    let notes = from - down;
    if notes < FOLD_BELOW_H {
        view.notes_collapsed = true;
        return;
    }
    view.notes_collapsed = false;
    view.notes_ratio = notes.min(heights.total - PART_MIN_H - DIVIDER_H) / heights.total;
}

/// The line under the tabs; where the notes begin.
pub(in crate::app) fn divider(
    ui: &mut egui::Ui,
    parts: &RightPanelParts<'_>,
    view: &mut RightPanelView,
    panel: egui::Rect,
    heights: Heights,
) -> f32 {
    let top = panel.min.y + heights.tabs;
    let rect = egui::Rect::from_min_size(
        egui::pos2(panel.left(), top),
        egui::vec2(panel.width(), DIVIDER_H),
    );
    let line = PanelDivider::new(parts.id("notes_panel_divider")).show(ui, rect);
    if line.dragged() {
        drag_line(view, heights, line.drag_delta().y);
    }
    top + DIVIDER_H
}

/// The title row and, unless folded away, the note or its preview.
pub(in crate::app) fn show(
    ui: &mut egui::Ui,
    data: &RightPanelData,
    parts: &mut RightPanelParts<'_>,
    view: &mut RightPanelView,
    actions: &mut Vec<RightPanelAction>,
) {
    backgrounds(ui, view.notes_collapsed);
    let key = data.workspace;
    let info = notes_header_info(parts.notes, parts.workspaces, key);
    let previewing = info.is_markdown() && view.notes_preview;
    let preview_tips = preview_tips(parts.shortcuts);
    let toggle_tip = shortcut_tooltip(parts.shortcuts, "Toggle notes", AppAction::ToggleNotes);
    let collapsed = view.notes_collapsed;
    let mut collapse_clicked = false;
    let mut links = Vec::new();
    let header = NotesHeader {
        info: &info,
        title: TITLE,
        title_size: theme::FONT_UI_MD,
        previewing: (!collapsed && info.is_markdown()).then_some(previewing),
        preview_tips: &preview_tips,
    }
    .show(ui, &mut links, |ui| {
        collapse_clicked = collapse_arrow(ui, collapsed, toggle_tip).clicked();
        if open_in_pane_button(ui).clicked() {
            actions.push(RightPanelAction::OpenNotesPane(key));
        }
    });
    actions.extend(links.into_iter().map(RightPanelAction::NoteLink));
    if collapse_clicked {
        view.notes_collapsed = !view.notes_collapsed;
    }
    if header.preview_toggled() {
        view.notes_preview = !view.notes_preview;
    }

    if view.notes_collapsed {
        return;
    }
    if previewing {
        preview(ui, parts, key);
    } else {
        text_box(ui, parts, key, actions);
    }
}

/// The title row's fill and lower edge, and the fill behind an open note.
fn backgrounds(ui: &egui::Ui, collapsed: bool) {
    let notes = ui.max_rect();
    let header = egui::Rect::from_min_size(notes.min, egui::vec2(notes.width(), theme::HEADER_H));
    ui.painter()
        .rect_filled(header, 0.0, theme::active().bg_workspace_fill);
    let edge = egui::Rect::from_min_size(
        egui::pos2(notes.min.x, header.max.y - 1.0),
        egui::vec2(notes.width(), 1.0),
    );
    ui.painter()
        .rect_filled(edge, 0.0, theme::active().border_subtle);
    if !collapsed {
        let content = egui::Rect::from_min_max(
            egui::pos2(notes.left(), notes.min.y + theme::HEADER_H),
            notes.max,
        );
        ui.painter()
            .rect_filled(content, 0.0, theme::active().bg_term);
    }
}

fn preview(ui: &mut egui::Ui, parts: &RightPanelParts<'_>, key: Option<u64>) {
    takes_keyboard(ui, notes_preview_id(parts.window));
    scroll_area(ui, parts.id("notes_preview_scroll"), ScrollKind::Page).show(ui, |ui| {
        render_note_preview(ui, parts.notes.get(key), content_zoom::ZOOM_DEFAULT)
    });
}

/// Lets the preview hold the keyboard, as the text box would, so the shortcut
/// finds these notes after a click in them. Call before drawing the preview:
/// the area lies under it and senses no clicks, so the preview's links still
/// take theirs.
fn takes_keyboard(ui: &mut egui::Ui, id: egui::Id) {
    let area = ui.interact(
        ui.available_rect_before_wrap(),
        id,
        egui::Sense::focusable_noninteractive(),
    );
    // egui gives a widget's focus up on a click over any other widget (a link
    // here) as it draws it, so this comes after.
    let clicked_inside = ui.input(|i| i.pointer.any_click()) && ui.rect_contains_pointer(area.rect);
    if clicked_inside {
        area.request_focus();
    }
}

fn text_box(
    ui: &mut egui::Ui,
    parts: &RightPanelParts<'_>,
    key: Option<u64>,
    actions: &mut Vec<RightPanelAction>,
) {
    // The text is copied out of the store only while its text box is on
    // screen, and only an edit sends it back.
    let mut text = parts.notes.get(key).to_string();
    let typed = scroll_area(ui, parts.id("notes_scroll"), ScrollKind::Document)
        .show(ui, |ui| {
            let id = notes_text_id(parts.window);
            let text_box = note_text_box(ui, id, key, &mut text, |b| b);
            text_box.response.response.changed()
        })
        .inner;
    if typed {
        actions.push(RightPanelAction::EditNote { key, text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOTAL: f32 = 600.0;

    fn view(ratio: f32, collapsed: bool) -> RightPanelView {
        let mut view = RightPanelView::new(ratio);
        view.notes_collapsed = collapsed;
        view
    }

    #[test]
    fn the_height_is_shared_by_the_ratio_and_neither_part_vanishes() {
        let heights = Heights::of(&view(0.5, false), TOTAL);
        assert_eq!((heights.tabs, heights.notes), (292.0, 300.0));
        let small = Heights::of(&view(0.01, false), TOTAL);
        assert_eq!(small.notes, PART_MIN_H);
        let large = Heights::of(&view(0.99, false), TOTAL);
        assert_eq!(large.tabs, PART_MIN_H);
        let folded = Heights::of(&view(0.5, true), TOTAL);
        assert_eq!(folded.notes, COLLAPSED_H);
        assert_eq!(folded.tabs, TOTAL - COLLAPSED_H - DIVIDER_H);
    }

    #[test]
    fn dragging_the_line_resizes_folds_and_opens_the_notes() {
        let mut open = view(0.5, false);
        let heights = Heights::of(&open, TOTAL);
        drag_line(&mut open, heights, -60.0);
        assert_eq!(open.notes_ratio, 0.6);
        drag_line(&mut open, heights, -1000.0);
        assert_eq!(open.notes_ratio, (TOTAL - 68.0) / TOTAL, "the tabs stay");
        drag_line(&mut open, heights, 270.0);
        assert!(open.notes_collapsed, "lower than it can be read");

        let folded = Heights::of(&open, TOTAL);
        drag_line(&mut open, folded, -5.0);
        assert!(open.notes_collapsed, "not far enough up");
        drag_line(&mut open, folded, -200.0);
        assert!(!open.notes_collapsed);
        assert_eq!(open.notes_ratio, (COLLAPSED_H + 200.0) / TOTAL);
    }
}
