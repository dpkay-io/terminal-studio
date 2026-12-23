use crate::ui_kit::TextEditFontHint as _;
use std::sync::Arc;

use super::super::content_zoom::{scale_text_styles, PaneZoom, ZoomRequest};
use super::super::editor_texts::{pane_text, EditorTexts};
use super::super::feedback;
use super::super::file_browser;
use super::super::markdown::render_markdown_zoomed;
use super::super::pane::{PaneContent, PaneEntry, SessionEntry, TermSelection};
use super::super::settings::{CursorStyle, InfoBarPosition};
use super::super::{App, CloseAllTarget};
use super::info_bar::InfoBarAction;
use crate::editor_group::{GroupId, GroupNode};
use crate::notes::NoteStore;
use crate::pane_tree::{split_rect, SplitDir};
use crate::renderer::terminal_pass::TerminalGeometry;
use crate::syntax;
use crate::theme;

fn text_fingerprint(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[derive(Clone)]
struct SyntaxGalleyCache {
    text_hash: u64,
    theme_id: crate::theme::ThemeId,
    /// The text's size when laid out: a zoom lays it out again.
    font_size: f32,
    galley: std::sync::Arc<egui::Galley>,
}

/// The digit the editor's line-number gutter is measured by.
const GUTTER_DIGIT: char = '0';
/// The gutter's room beyond its digits, in digit widths.
const GUTTER_PAD_CHARS: f32 = 1.5;

/// Actions emitted by the 3-dot context menu on split panes.
#[allow(dead_code)]
pub(in crate::app) enum PaneContextAction {
    MoveToTab(u32),
    Close(u32),
    SplitHorizontal(u32),
    SplitVertical(u32),
    ConflictResolve {
        pane_id: u32,
        action: super::conflict_resolver::ConflictAction,
    },
}

/// Mutable context threaded through the recursive pane renderer.
///
/// This struct exists so we can pass references to output accumulators and
/// read-only state without capturing `&mut self`.
#[allow(dead_code)]
pub(in crate::app) struct RenderCtx<'a> {
    pub sessions: &'a [SessionEntry],
    pub panes: &'a [PaneEntry],
    /// Each editor pane's text as its text box edits it this frame.
    pub editor_texts: &'a mut EditorTexts,
    /// Where note editor panes' text is read from.
    pub notes: &'a NoteStore,
    pub cursor_alpha: f32,
    pub focused_pane_id: Option<u32>,
    pub active_term_geo: &'a mut Option<TerminalGeometry>,
    /// This frame's geometry of the terminal holding the selection, if it
    /// is drawn in this window.
    pub selection_term_geo: &'a mut Option<TerminalGeometry>,
    pub active_term_ui_id: &'a mut Option<egui::Id>,
    pub clicked_pane_id: &'a mut Option<u32>,
    pub editor_saves: &'a mut Vec<u32>,
    pub editor_preview_toggles: &'a mut Vec<u32>,
    pub pane_rects_snap: &'a mut Vec<(u32, egui::Rect)>,
    pub split_ratio_changes: &'a mut Vec<(u32, f32)>,
    pub pane_context_actions: &'a mut Vec<PaneContextAction>,
    pub term_selection: &'a Option<TermSelection>,
    pub term_selection_sid: Option<u32>,
    /// A dialog or overlay owns the keyboard (`App::any_modal_open`): no
    /// pane takes focus or keys meanwhile.
    pub modal_open: bool,
    pub font_size: f32,
    pub cursor_style: CursorStyle,
    pub has_splits: bool,
    pub flash: &'a crate::app::feedback::FlashManager,
    pub text_search: &'a mut crate::search::TextSearchState,
    pub diff_mode_changes: &'a mut Vec<(u32, super::super::diff_parser::DiffViewMode)>,
    pub diff_hunk_navigations: &'a mut Vec<(u32, usize)>,
    pub diff_clear_scroll_to_first: &'a mut Vec<u32>,
    pub scrollbar_clear_restore: &'a mut Vec<u32>,
    pub scrollbar_dragging: &'a mut bool,
    /// (pane_id, new side_by_side value) toggled this frame by the conflict resolver toolbar.
    pub conflict_view_toggles: &'a mut Vec<(u32, bool)>,
    /// The header of the note drawn, when the pane is a note.
    pub note_header: Option<super::notes_header::NotesHeaderInfo>,
    /// Asked of a note header's link button this frame.
    pub note_link_actions: &'a mut Vec<super::notes_header::NoteLinkAction>,
    /// The preview toggles' hover text (with the shortcut).
    pub preview_tips: super::preview_header::PreviewTips,
    /// Each document pane's zoom.
    pub pane_zoom: &'a PaneZoom,
    /// Zoom asked for over a pane this frame, applied after it is drawn.
    pub zoom_requests: &'a mut Vec<(u32, ZoomRequest)>,
}

/// A document pane's zoom this frame. A zoom asked for with the pointer
/// over it (⌘ / Ctrl + scroll, a pinch) is queued for the next frame.
fn document_zoom(
    ui: &egui::Ui,
    pane_id: u32,
    pane_rect: egui::Rect,
    rctx: &mut RenderCtx<'_>,
) -> f32 {
    if let Some(request) = super::zoom_badge::zoom_input(ui, pane_rect) {
        rctx.zoom_requests.push((pane_id, request));
    }
    rctx.pane_zoom.get(pane_id)
}

/// The zoom badge over a document pane, drawn after its content; a click
/// on it queues going back to 100 %.
fn document_zoom_badge(
    ui: &mut egui::Ui,
    pane_id: u32,
    pane_rect: egui::Rect,
    zoom: f32,
    rctx: &mut RenderCtx<'_>,
) {
    if super::zoom_badge::zoom_badge(ui, pane_rect, zoom) {
        rctx.zoom_requests.push((pane_id, ZoomRequest::Reset));
    }
}

// ── Leaf renderers ──────────────────────────────────────────────────────────

/// Keys each file's text box by its pane. Without it every editor drawn in the
/// same spot shares one cursor and one undo history, so opening another file
/// put the caret where the last one left it and undo could bring back that
/// file's text.
const FILE_EDITOR_TEXT_ID: &str = "file_editor_text";

/// Frame memory slot holding the active pane's text box id, one per viewport.
const ACTIVE_TEXT_BOX_SLOT: &str = "active_text_box";

/// Where this viewport's active pane's text box id is kept for the frame.
/// Take it before `ctx.data` / `ctx.data_mut`: those hold the context's
/// lock while their closure runs, and `viewport_id()` takes it again (a
/// deadlock at once under `data_mut`, and under `data` whenever another
/// thread is waiting to write, as a PTY reader asking for a repaint does).
fn active_text_box_key(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique(ACTIVE_TEXT_BOX_SLOT).with(ctx.viewport_id())
}

/// The text box of the active pane (file or note editor) in this viewport,
/// as last drawn. Layout shortcuts typed into it belong to the layout.
pub(in crate::app) fn active_text_box_id(ctx: &egui::Context) -> Option<egui::Id> {
    let key = active_text_box_key(ctx);
    ctx.data(|d| d.get_temp(key))
}

/// Note `id` as this viewport's active pane's text box for the frame.
fn remember_active_text_box(ctx: &egui::Context, id: egui::Id) {
    let key = active_text_box_key(ctx);
    ctx.data_mut(|d| d.insert_temp(key, id));
}

/// Keyboard rule for a pane's text box. The active pane's box takes the
/// keyboard whenever nothing else holds it, like a terminal, so a new or
/// just-opened file is ready for typing. Any other pane's box gives it up:
/// a box in a split the user has left (by the session list, a drag or a
/// shortcut) must not keep taking their keys.
fn route_text_focus(ui: &egui::Ui, text_box: &egui::Response, is_active: bool, modal_open: bool) {
    if is_active {
        remember_active_text_box(ui.ctx(), text_box.id);
    }
    if !is_active {
        if text_box.has_focus() {
            text_box.surrender_focus();
        }
        return;
    }
    if !modal_open && ui.memory(|m| m.focused().is_none()) {
        text_box.request_focus();
    }
}

fn render_terminal_leaf(
    ui: &mut egui::Ui,
    sid: u32,
    _pane_id: u32,
    is_focused: bool,
    rctx: &mut RenderCtx<'_>,
) {
    if let Some(idx) = rctx.sessions.iter().position(|e| e.id == sid) {
        let session = Arc::clone(&rctx.sessions[idx].session);
        let selecting_here = rctx.term_selection_sid == Some(sid);
        let selection = rctx.term_selection.as_ref().filter(|_| selecting_here);
        let mut geo = crate::renderer::terminal_pass::TerminalView::new(
            Arc::clone(&session),
            &rctx.sessions[idx].render_snapshot,
        )
        .show(
            ui,
            is_focused,
            rctx.cursor_alpha,
            selection,
            rctx.font_size,
            rctx.cursor_style,
        );
        if let Some(target_offset) = geo.scrollbar_drag_offset {
            use alacritty_terminal::grid::Scroll;
            if let Some(mut s) = session.try_write() {
                let current = s.term.grid().display_offset();
                let delta = target_offset as i32 - current as i32;
                if delta != 0 {
                    s.term.scroll_display(Scroll::Delta(delta));
                }
            }
            rctx.scrollbar_clear_restore.push(sid);
        }
        if geo.scrollbar_drag_offset.is_some() {
            *rctx.scrollbar_dragging = true;
        }
        if geo.scrollbar_hovered || geo.scrollbar_drag_offset.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        }
        let pointer_in_rect = ui.input(|i| {
            i.pointer
                .latest_pos()
                .map(|p| geo.rect.contains(p))
                .unwrap_or(false)
        });
        geo.session_id = Some(sid);
        if selecting_here {
            // The selection follows the pointer past this terminal's
            // edges, where `active_term_geo` is another pane's or none.
            *rctx.selection_term_geo = Some(geo.clone());
        }
        if pointer_in_rect || (is_focused && rctx.active_term_geo.is_none()) {
            *rctx.active_term_geo = Some(geo);
        }
    }
    if is_focused {
        let this_id = ui.scope_id();
        *rctx.active_term_ui_id = Some(this_id);
        if !rctx.modal_open {
            let clicked = ui.input(|i| i.pointer.any_pressed())
                && ui.input(|i| {
                    i.pointer
                        .latest_pos()
                        .map(|p| ui.max_rect().contains(p))
                        .unwrap_or(false)
                });
            if clicked {
                ui.memory_mut(|m| m.request_focus(this_id));
            } else {
                let other_focused =
                    ui.memory(|m| m.focused().map(|id| id != this_id).unwrap_or(false));
                if !other_focused {
                    ui.memory_mut(|m| m.request_focus(this_id));
                }
            }
        }
    }
}

/// Whether this frame's pointer moves the keyboard to the split drawn in
/// `rect`, whose content (terminal, editor) is `content`.
///
/// A press in the content focuses it at once rather than on release, so a
/// selection dragged out in another split's terminal is in the focused one,
/// which ⌘C / Ctrl+C copy from. Anywhere else in the split (its tab bar or
/// info bar, where tab drags start, and the strip along the content's edges
/// that a divider's or side panel's resize grab reaches into) only a click
/// focuses it, so a drag started there never moves the keyboard. Nothing on
/// a dialog, menu or popup drawn over the split (Settings, a right-click
/// menu) focuses the split underneath.
fn split_takes_the_keyboard(ui: &egui::Ui, rect: egui::Rect, content: egui::Rect) -> bool {
    let ctx = ui.ctx();
    let Some(pos) = ctx.input(|inp| inp.pointer.interact_pos()) else {
        return false;
    };
    if !rect.contains(pos) || ctx.layer_id_at(pos) != Some(ui.layer_id()) {
        return false;
    }
    let grab = {
        let interaction = &ui.style().interaction;
        interaction
            .interact_radius
            .max(interaction.resize_grab_radius_side)
    };
    ctx.input(|inp| {
        let primary = egui::PointerButton::Primary;
        let pressed_in_content =
            inp.pointer.button_pressed(primary) && content.shrink(grab).contains(pos);
        pressed_in_content || inp.pointer.button_clicked(primary)
    })
}

fn paint_search_highlights(
    painter: &egui::Painter,
    text_origin: egui::Pos2,
    line_h: f32,
    char_w: f32,
    matches: &[(usize, usize, usize)],
    current_idx: Option<usize>,
    clip: egui::Rect,
) {
    for (i, &(line, col_start, col_end)) in matches.iter().enumerate() {
        let y = text_origin.y + line as f32 * line_h;
        if y + line_h < clip.min.y || y > clip.max.y {
            continue;
        }
        let x0 = text_origin.x + col_start as f32 * char_w;
        let x1 = text_origin.x + col_end as f32 * char_w;
        let color = if Some(i) == current_idx {
            crate::theme::rgba_unmultiplied(255, 165, 0, 100)
        } else {
            crate::theme::rgba_unmultiplied(255, 255, 0, 50)
        };
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(x0, y), egui::pos2(x1, y + line_h)),
            0.0,
            color,
        );
    }
}

#[allow(dead_code)]
struct TextSearchBarResult {
    navigated: bool,
    current_line: Option<usize>,
}

fn render_text_search_bar(
    ui: &mut egui::Ui,
    pane_rect: egui::Rect,
    content: &str,
    search: &mut crate::search::TextSearchState,
) -> TextSearchBarResult {
    let none = TextSearchBarResult {
        navigated: false,
        current_line: None,
    };
    if !search.active {
        return none;
    }
    let t = theme::active();
    let bar_w = 320.0_f32.min(pane_rect.width() - 24.0).max(120.0);
    if pane_rect.width() < 148.0 {
        return none;
    }
    let bar_h = 30.0_f32;
    let bar_rect = egui::Rect::from_min_size(
        egui::pos2(pane_rect.max.x - bar_w - 8.0, pane_rect.min.y + 8.0),
        egui::vec2(bar_w, bar_h),
    );
    ui.painter().rect_filled(bar_rect, theme::R_MD, t.surface0);
    ui.painter().rect_stroke(
        bar_rect,
        theme::R_MD,
        egui::Stroke::new(1.0_f32, t.overlay0),
        egui::StrokeKind::Middle,
    );

    let controls_w = 110.0_f32;
    let input_rect = egui::Rect::from_min_max(
        egui::pos2(bar_rect.min.x + 6.0, bar_rect.min.y + 4.0),
        egui::pos2(bar_rect.max.x - controls_w, bar_rect.max.y - 4.0),
    );
    let resp = ui.put(
        input_rect,
        egui::TextEdit::singleline(&mut search.query)
            .desired_width(input_rect.width())
            .font_with_hint(egui::FontId::monospace(theme::FONT_UI_MD), "Search\u{2026}"),
    );
    if resp.changed() {
        search.search(content);
    }
    resp.request_focus();

    let controls_x = bar_rect.max.x - controls_w;
    ui.painter().line_segment(
        [
            egui::pos2(controls_x, bar_rect.min.y + theme::SP_2),
            egui::pos2(controls_x, bar_rect.max.y - theme::SP_2),
        ],
        egui::Stroke::new(theme::STROKE_THIN, t.border_subtle),
    );

    let btn_size = 18.0_f32;
    let btn_y = bar_rect.center().y - btn_size / 2.0;
    let prev_rect = egui::Rect::from_min_size(
        egui::pos2(controls_x + 4.0, btn_y),
        egui::vec2(btn_size, btn_size),
    );
    let next_rect = egui::Rect::from_min_size(
        egui::pos2(prev_rect.max.x + 2.0, btn_y),
        egui::vec2(btn_size, btn_size),
    );
    let bar_id = ui.scope_id().with("text_search_bar");
    let prev_clicked = crate::ui_kit::icon_button(
        ui,
        bar_id.with("prev"),
        prev_rect,
        "\u{25B2}",
        theme::FONT_UI_SM,
        t.subtext0,
        crate::ui_kit::IconButtonStyle::Default,
    )
    .clicked();
    let next_clicked = crate::ui_kit::icon_button(
        ui,
        bar_id.with("next"),
        next_rect,
        "\u{25BC}",
        theme::FONT_UI_SM,
        t.subtext0,
        crate::ui_kit::IconButtonStyle::Default,
    )
    .clicked();

    let kb_prev = ui.input(|i| {
        (i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::F3)) && i.modifiers.shift
    });
    let kb_next = ui.input(|i| {
        (i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::F3)) && !i.modifiers.shift
    });

    let mut navigated = false;
    if prev_clicked || kb_prev {
        search.prev_match();
        navigated = true;
    } else if next_clicked || kb_next {
        search.next_match();
        navigated = true;
    }

    let count_text = if search.matches.is_empty() {
        if search.query.is_empty() {
            String::new()
        } else {
            "0/0".to_string()
        }
    } else {
        format!(
            "{}/{}",
            search.current_index.unwrap_or(0) + 1,
            search.matches.len()
        )
    };
    let count_center_x = next_rect.max.x + (bar_rect.max.x - next_rect.max.x) / 2.0;
    ui.painter().text(
        egui::pos2(count_center_x, bar_rect.center().y),
        egui::Align2::CENTER_CENTER,
        &count_text,
        egui::FontId::monospace(theme::FONT_UI_SM),
        t.subtext0,
    );

    TextSearchBarResult {
        navigated: navigated || resp.changed(),
        current_line: search.current_match().map(|m| m.line),
    }
}

fn render_file_editor_leaf(
    ui: &mut egui::Ui,
    ed: &super::super::pane::FileEditorState,
    pane_id: u32,
    rctx: &mut RenderCtx<'_>,
) {
    let pane_rect = ui.max_rect();
    ui.painter()
        .rect_filled(pane_rect, 0.0, theme::active().bg_term);
    if ed.loading {
        render_loading_indicator(ui, &ed.path);
        return;
    }
    if !file_browser::is_supported_text_file(&ed.path, &ed.content) {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new("Binary file — cannot display as text")
                    .size(theme::FONT_STATUS)
                    .color(theme::active().overlay0),
            );
        });
    } else {
        let is_md = ed.is_markdown();
        let previewing = is_md && ed.show_preview;
        if is_md {
            // The same title row as a note's: the name, 👁 beside it.
            let name = super::file_name(&ed.path);
            let header = super::preview_header::PreviewHeader {
                row: super::preview_header::TitleRow {
                    title: &name,
                    title_size: theme::FONT_UI_LG,
                    toggle: Some(super::preview_header::PreviewToggle {
                        on: previewing,
                        tips: &rctx.preview_tips,
                    }),
                },
            }
            .show(ui);
            if header.preview_toggled() {
                rctx.editor_preview_toggles.push(pane_id);
            }
            ui.separator();
        }
        let zoom = document_zoom(ui, pane_id, pane_rect, rctx);

        let is_focused = rctx.focused_pane_id == Some(pane_id);
        // While a dialog is up its keys are its own: an Enter that confirms
        // "Save changes?" must not also add a line to the file it saves.
        let modal_open = rctx.modal_open;
        let search_active = is_focused && rctx.text_search.active;
        let scroll_target = if is_focused {
            rctx.text_search.current_match().map(|m| m.line)
        } else {
            None
        };
        let search_highlights: Vec<(usize, usize, usize)> = if search_active {
            rctx.text_search
                .matches
                .iter()
                .map(|m| (m.line, m.col_start, m.col_end))
                .collect()
        } else {
            Vec::new()
        };
        let search_current_idx = rctx.text_search.current_index;

        if previewing {
            egui::ScrollArea::vertical()
                .id_salt(("editor_preview_scroll", pane_id))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    render_markdown_zoomed(ui, &ed.content, zoom);
                });
        } else if let Some(et) = rctx
            .editor_texts
            .get_or_load(pane_id, || Some(ed.content.as_str()))
        {
            let (text, edited) = (&mut et.text, &mut et.edited);
            let maybe_syntax = syntax::find_syntax_for_file(&ed.path);

            egui::ScrollArea::both()
                .id_salt(("editor_scroll", pane_id))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    scale_text_styles(ui.style_mut(), zoom);
                    let line_count = if text.ends_with('\n') {
                        text.lines().count() + 1
                    } else {
                        text.lines().count()
                    }
                    .max(1);
                    let digits = ((line_count as f64).log10().floor() as usize) + 1;
                    let mono_font = ui.style().text_styles[&egui::TextStyle::Monospace].clone();
                    // Measured, so the gutter grows with the zoom.
                    let char_w = ui.fonts_mut(|f| f.glyph_width(&mono_font, GUTTER_DIGIT));
                    let gutter_w = (digits as f32 + GUTTER_PAD_CHARS) * char_w;
                    // The editor's rows: the gutter, search highlights and
                    // scroll target follow the text's own line spacing.
                    let line_h = theme::code_line_height(
                        ui.style().text_styles[&egui::TextStyle::Monospace].size,
                    );

                    let gutter_total_h = theme::SP_1 + line_count as f32 * line_h;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        // Virtual line-number gutter: allocate full height,
                        // paint only visible numbers.
                        ui.vertical(|ui| {
                            ui.set_min_width(gutter_w);
                            let (gutter_rect, _) = ui.allocate_exact_size(
                                egui::vec2(gutter_w, gutter_total_h),
                                egui::Sense::hover(),
                            );
                            let clip = ui.clip_rect();
                            let base_y = gutter_rect.min.y + theme::SP_1;
                            let first = ((clip.min.y - base_y) / line_h).floor().max(0.0) as usize;
                            let last = ((clip.max.y - base_y) / line_h)
                                .ceil()
                                .min(line_count as f32)
                                as usize;
                            let gutter_font = egui::FontId::monospace(
                                ui.style().text_styles[&egui::TextStyle::Monospace].size,
                            );
                            let gutter_color = theme::active().overlay0;
                            for n in (first + 1)..=(last.min(line_count)) {
                                let y = base_y + (n - 1) as f32 * line_h + line_h / 2.0;
                                ui.painter().text(
                                    egui::pos2(gutter_rect.max.x - 4.0, y),
                                    egui::Align2::RIGHT_CENTER,
                                    format!("{:>width$}", n, width = digits),
                                    gutter_font.clone(),
                                    gutter_color,
                                );
                            }
                        });

                        let sep_rect = ui
                            .allocate_exact_size(
                                egui::vec2(1.0, gutter_total_h),
                                egui::Sense::hover(),
                            )
                            .0;
                        ui.painter()
                            .rect_filled(sep_rect, 0.0, theme::active().surface1);
                        ui.add_space(theme::SP_2);

                        let te_resp = if let Some(syn) = maybe_syntax {
                            let cache_id = egui::Id::unique(("syn_galley_cache", pane_id));
                            let mut layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                    let s = buf.as_str();
                                    let hash = text_fingerprint(s);
                                    let current_theme = theme::active().id;
                                    let font_size =
                                        ui.style().text_styles[&egui::TextStyle::Monospace].size;
                                    let cached: Option<SyntaxGalleyCache> =
                                        ui.ctx().data(|d| d.get_temp(cache_id));
                                    if let Some(c) = cached {
                                        if c.text_hash == hash
                                            && c.theme_id == current_theme
                                            && c.font_size == font_size
                                        {
                                            return c.galley;
                                        }
                                    }
                                    let job = syntax::highlight_layout_job(ui, s, syn, wrap_width);
                                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(
                                            cache_id,
                                            SyntaxGalleyCache {
                                                text_hash: hash,
                                                theme_id: current_theme,
                                                font_size,
                                                galley: galley.clone(),
                                            },
                                        )
                                    });
                                    galley
                                };
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .id_salt((FILE_EDITOR_TEXT_ID, pane_id))
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .frame(crate::theme::frameless_text_edit())
                                    .lock_focus(true)
                                    .interactive(!modal_open)
                                    .layouter(&mut layouter),
                            )
                        } else {
                            let mut layouter =
                                |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                                    let job =
                                        syntax::plain_layout_job(ui, buf.as_str(), wrap_width);
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .id_salt((FILE_EDITOR_TEXT_ID, pane_id))
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .frame(crate::theme::frameless_text_edit())
                                    .lock_focus(true)
                                    .interactive(!modal_open)
                                    .layouter(&mut layouter),
                            )
                        };
                        route_text_focus(ui, &te_resp, is_focused, modal_open);
                        *edited |= te_resp.changed();

                        if !search_highlights.is_empty() {
                            let mono_id =
                                ui.style().text_styles[&egui::TextStyle::Monospace].clone();
                            let cw = ui.fonts_mut(|f| {
                                f.layout_no_wrap("0".to_string(), mono_id, egui::Color32::WHITE)
                                    .rect
                                    .width()
                            });
                            paint_search_highlights(
                                ui.painter(),
                                te_resp.rect.min,
                                line_h,
                                cw,
                                &search_highlights,
                                search_current_idx,
                                ui.clip_rect(),
                            );
                        }

                        if let Some(target_line) = scroll_target {
                            let target_y = theme::SP_1 + target_line as f32 * line_h;
                            let scroll_rect = egui::Rect::from_min_size(
                                egui::pos2(0.0, target_y),
                                egui::vec2(1.0, line_h),
                            );
                            ui.scroll_to_rect(scroll_rect, Some(egui::Align::Center));
                        }
                    });
                });
        }

        if is_focused && rctx.text_search.active {
            let current_text = rctx
                .editor_texts
                .shown(pane_id, Some(&ed.content))
                .unwrap_or(&ed.content);
            render_text_search_bar(ui, pane_rect, current_text, rctx.text_search);
        }
        document_zoom_badge(ui, pane_id, pane_rect, zoom, rctx);

        // Match on the key event's own modifiers: a quick Cmd+S can be released
        // before the frame samples the live modifier state. Only the active
        // editor saves: with files side by side in splits, whichever drew
        // first would otherwise take the key.
        if is_focused
            && !modal_open
            && ui.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
        {
            rctx.editor_saves.push(pane_id);
        }
    }
}

/// A notes pane: its header ("Notes · <workspace>", the preview toggle,
/// the notes file button), then the text box or the Markdown preview.
fn render_note_editor_leaf(
    ui: &mut egui::Ui,
    pane_id: u32,
    show_preview: bool,
    rctx: &mut RenderCtx<'_>,
) {
    let pane_rect = ui.max_rect();
    let t = theme::active();
    ui.painter().rect_filled(pane_rect, 0.0, t.bg_term);

    // Find works on the text, so the text shows while it is open (the
    // preview has no search bar or highlights).
    let finding = rctx.focused_pane_id == Some(pane_id) && rctx.text_search.active;
    let mut previewing = false;
    if let Some(info) = rctx.note_header.as_ref() {
        previewing = show_preview && info.is_markdown() && !finding;
        let header = super::notes_header::NotesHeader {
            info,
            title: &info.title,
            title_size: theme::FONT_UI_LG,
            previewing: info.is_markdown().then_some(previewing),
            preview_tips: &rctx.preview_tips,
        }
        .show(ui, rctx.note_link_actions, |_| {});
        if header.preview_toggled() {
            rctx.editor_preview_toggles.push(pane_id);
        }
    }
    ui.separator();
    let zoom = document_zoom(ui, pane_id, pane_rect, rctx);

    if previewing {
        if let Some(text) = pane_text(rctx.panes, rctx.notes, pane_id) {
            egui::ScrollArea::vertical()
                .id_salt(("note_preview_scroll", pane_id))
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    super::note_preview::render_note_preview(ui, text, zoom)
                });
        }
        document_zoom_badge(ui, pane_id, pane_rect, zoom, rctx);
        return;
    }

    let is_focused = rctx.focused_pane_id == Some(pane_id);
    let search_active = is_focused && rctx.text_search.active;
    let scroll_target = if is_focused {
        rctx.text_search.current_match().map(|m| m.line)
    } else {
        None
    };
    let search_highlights: Vec<(usize, usize, usize)> = if search_active {
        rctx.text_search
            .matches
            .iter()
            .map(|m| (m.line, m.col_start, m.col_end))
            .collect()
    } else {
        Vec::new()
    };
    let search_current_idx = rctx.text_search.current_index;

    let (panes, notes) = (rctx.panes, rctx.notes);
    if let Some(et) = rctx
        .editor_texts
        .get_or_load(pane_id, || pane_text(panes, notes, pane_id))
    {
        let (text, edited) = (&mut et.text, &mut et.edited);
        let content_snapshot = if search_active {
            Some(text.clone())
        } else {
            None
        };

        egui::ScrollArea::both()
            .id_salt(("note_editor_scroll", pane_id))
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                scale_text_styles(ui.style_mut(), zoom);
                let line_h = ui.text_style_height(&egui::TextStyle::Monospace);
                let te_resp = ui.add(
                    egui::TextEdit::multiline(text)
                        .font_with_hint(
                            egui::TextStyle::Monospace,
                            super::note_preview::NOTES_PLACEHOLDER,
                        )
                        .desired_width(f32::INFINITY)
                        .frame(crate::theme::frameless_text_edit())
                        .lock_focus(true)
                        .interactive(!rctx.modal_open),
                );
                route_text_focus(ui, &te_resp, is_focused, rctx.modal_open);
                *edited |= te_resp.changed();
                if !search_highlights.is_empty() {
                    let mono_id = ui.style().text_styles[&egui::TextStyle::Monospace].clone();
                    let cw = ui.fonts_mut(|f| {
                        f.layout_no_wrap("0".to_string(), mono_id, egui::Color32::WHITE)
                            .rect
                            .width()
                    });
                    paint_search_highlights(
                        ui.painter(),
                        te_resp.rect.min,
                        line_h,
                        cw,
                        &search_highlights,
                        search_current_idx,
                        ui.clip_rect(),
                    );
                }
                if let Some(target_line) = scroll_target {
                    let target_y = target_line as f32 * line_h;
                    let scroll_rect = egui::Rect::from_min_size(
                        egui::pos2(0.0, target_y),
                        egui::vec2(1.0, line_h),
                    );
                    ui.scroll_to_rect(scroll_rect, Some(egui::Align::Center));
                }
            });

        if let Some(content) = content_snapshot {
            render_text_search_bar(ui, pane_rect, &content, rctx.text_search);
        }
    }
    document_zoom_badge(ui, pane_id, pane_rect, zoom, rctx);
}

#[derive(Default)]
struct DiffLeafResult {
    mode_change: Option<super::super::diff_parser::DiffViewMode>,
    hunk_navigation: Option<usize>,
    clear_scroll_to_first: bool,
}

fn render_file_diff_leaf(
    ui: &mut egui::Ui,
    d: &super::super::pane::FileDiffState,
    pane_id: u32,
    rctx: &mut RenderCtx<'_>,
) -> DiffLeafResult {
    let pane_rect = ui.max_rect();
    ui.painter()
        .rect_filled(pane_rect, 0.0, theme::active().bg_term);
    if d.loading {
        render_loading_indicator(ui, &d.path);
        return DiffLeafResult::default();
    }
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("\u{21c4} {}", d.path.display()))
                .strong()
                .size(theme::FONT_UI_LG)
                .color(theme::active().git_filename),
        );
    });
    ui.separator();

    let toolbar =
        super::super::git_diff::render_diff_toolbar(ui, d.diff_mode, d.hunks.len(), d.current_hunk);
    ui.separator();

    let is_focused = rctx.focused_pane_id == Some(pane_id);
    let zoom = document_zoom(ui, pane_id, pane_rect, rctx);

    let scroll_target = if d.scroll_to_first_hunk && !d.hunks.is_empty() {
        Some(0_usize)
    } else {
        toolbar.scroll_to_hunk
    };

    egui::ScrollArea::both()
        .id_salt(("diff_scroll", pane_id))
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            scale_text_styles(ui.style_mut(), zoom);
            let content = super::super::git_diff::DiffContent {
                old_content: &d.old_content,
                new_content: &d.new_content,
                hunks: &d.hunks,
                old_highlights: d.old_highlights.as_deref(),
                new_highlights: d.new_highlights.as_deref(),
            };
            match d.diff_mode {
                super::super::diff_parser::DiffViewMode::Inline => {
                    super::super::git_diff::render_inline_diff_full(
                        ui,
                        &content,
                        scroll_target,
                        zoom,
                    );
                }
                super::super::diff_parser::DiffViewMode::SideBySide => {
                    super::super::git_diff::render_side_by_side_diff(
                        ui,
                        &content,
                        scroll_target,
                        zoom,
                    );
                }
            }
            if is_focused {
                if let Some(m) = rctx.text_search.current_match() {
                    let line_h = ui.text_style_height(&egui::TextStyle::Monospace);
                    let spacing = ui.spacing().item_spacing.y;
                    let target_y = m.line as f32 * (line_h + spacing);
                    let scroll_rect = egui::Rect::from_min_size(
                        egui::pos2(0.0, target_y),
                        egui::vec2(1.0, line_h),
                    );
                    ui.scroll_to_rect(scroll_rect, Some(egui::Align::Center));
                }
            }
        });

    if is_focused && rctx.text_search.active {
        render_text_search_bar(ui, pane_rect, &d.new_content, rctx.text_search);
    }
    document_zoom_badge(ui, pane_id, pane_rect, zoom, rctx);

    DiffLeafResult {
        mode_change: toolbar.mode_change,
        hunk_navigation: toolbar.scroll_to_hunk,
        clear_scroll_to_first: d.scroll_to_first_hunk,
    }
}

fn render_loading_indicator(ui: &mut egui::Ui, path: &std::path::Path) {
    let t = theme::active();
    let filename = path
        .file_name()
        .map(|f| f.to_string_lossy())
        .unwrap_or_default();
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.35);
        let elapsed = ui.input(|i| i.time) as f32;
        let dots = match ((elapsed * 2.0) as usize) % 4 {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        };
        ui.label(
            egui::RichText::new(format!("Loading {filename}{dots}"))
                .size(theme::FONT_STATUS)
                .color(t.overlay0),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
    });
}

// ── Group-based rendering (new editor groups system) ──────────────────────

/// Render the content of a single pane leaf. Extracted so it can be reused
/// by both the old `render_node` Leaf case and the new group renderer.
fn render_leaf_content(
    ui: &mut egui::Ui,
    pane_id: u32,
    is_focused: bool,
    rect: egui::Rect,
    rctx: &mut RenderCtx<'_>,
) {
    let pane = rctx.panes.iter().find(|p| p.id == pane_id);
    let Some(pane) = pane else { return };

    // Track the exact content rect so the PTY grid is sized to match the drawn
    // area (same paddings), never wider/taller — otherwise content is hidden
    // past the right edge or under the info bar.
    rctx.pane_rects_snap.push((pane_id, rect));

    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.push_id(pane_id, |ui| match &pane.content {
            PaneContent::Terminal(sid) => {
                render_terminal_leaf(ui, *sid, pane_id, is_focused, rctx);
            }
            PaneContent::DeferredTerminal { .. } => {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, theme::active().bg_term);
            }
            PaneContent::FileEditor(ed) => {
                render_file_editor_leaf(ui, ed, pane_id, rctx);
            }
            PaneContent::FileDiff(d) => {
                let result = render_file_diff_leaf(ui, d, pane_id, rctx);
                if let Some(new_mode) = result.mode_change {
                    rctx.diff_mode_changes.push((pane_id, new_mode));
                }
                if let Some(hunk_idx) = result.hunk_navigation {
                    rctx.diff_hunk_navigations.push((pane_id, hunk_idx));
                }
                if result.clear_scroll_to_first {
                    rctx.diff_clear_scroll_to_first.push(pane_id);
                }
            }
            PaneContent::NoteEditor(ref ne) => {
                render_note_editor_leaf(ui, pane_id, ne.show_preview, rctx);
            }
            PaneContent::ConflictResolver(ref state) => {
                let pane_rect = ui.max_rect();
                let zoom = document_zoom(ui, pane_id, pane_rect, rctx);
                let result = super::conflict_resolver::render_conflict_resolver(ui, state, zoom);
                document_zoom_badge(ui, pane_id, pane_rect, zoom, rctx);
                if let Some(ca) = result.action {
                    rctx.pane_context_actions
                        .push(PaneContextAction::ConflictResolve {
                            pane_id,
                            action: ca,
                        });
                }
                if let Some(sbs) = result.view_toggle {
                    rctx.conflict_view_toggles.push((pane_id, sbs));
                }
            }
        });
    });

    // Flash feedback overlay
    rctx.flash.render_on_rect(
        ui.painter(),
        rect,
        crate::app::feedback::FlashTarget::Pane(pane_id),
    );
}

fn node_has_visible_panes(app: &App, node: &GroupNode) -> bool {
    if !app.has_active_tab_filter() {
        return true;
    }
    match node {
        GroupNode::Leaf { group_id } => {
            let Some(group) = app.pane_state.groups.get(group_id) else {
                return false;
            };
            group.pane_ids.iter().any(|&pid| {
                app.pane_state
                    .panes
                    .iter()
                    .find(|p| p.id == pid)
                    .map(|p| app.pane_passes_tab_filter(p))
                    .unwrap_or(false)
            })
        }
        GroupNode::Split { a, b, .. } => {
            node_has_visible_panes(app, a) || node_has_visible_panes(app, b)
        }
    }
}

/// The area a drop will land in: half of `rect` for a split-edge drop, all of
/// it for a plain join.
fn drop_preview_rect(rect: egui::Rect, edge: Option<(SplitDir, bool)>) -> egui::Rect {
    match edge {
        None => rect,
        Some((SplitDir::Horizontal, true)) => {
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() / 2.0, rect.height()))
        }
        Some((SplitDir::Horizontal, false)) => egui::Rect::from_min_size(
            egui::pos2(rect.center().x, rect.min.y),
            egui::vec2(rect.width() / 2.0, rect.height()),
        ),
        Some((SplitDir::Vertical, true)) => {
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), rect.height() / 2.0))
        }
        Some((SplitDir::Vertical, false)) => egui::Rect::from_min_size(
            egui::pos2(rect.min.x, rect.center().y),
            egui::vec2(rect.width(), rect.height() / 2.0),
        ),
    }
}

/// Translucent highlight over the area a drop will land in.
fn paint_drop_preview(ui: &egui::Ui, rect: egui::Rect, edge: Option<(SplitDir, bool)>) {
    let area = drop_preview_rect(rect, edge);
    let t = theme::active();
    ui.painter()
        .rect_filled(area, theme::R_MD, t.accent.gamma_multiply(0.25));
    ui.painter().rect_stroke(
        area,
        theme::R_MD,
        egui::Stroke::new(theme::STROKE_THIN, t.accent),
        egui::StrokeKind::Middle,
    );
}

/// Hit-test the active drag against one leaf and paint what a drop would do.
///
/// `hit_rect` is the leaf's whole area — info bar included, so the hint never
/// blinks out over a pane header — while `split_rect` is the content area the
/// edge zones are measured against. A pointer on the header therefore joins
/// the split, matching the left-nav section headers.
///
/// Called on every leaf path, degenerate ones included: gating this on a
/// separate hit test elsewhere is what made the hint intermittent.
fn hit_test_drop(
    app: &mut App,
    ui: &egui::Ui,
    hit_rect: egui::Rect,
    split_rect: egui::Rect,
    group_id: GroupId,
) {
    use crate::app::drag::{DragAction, DragPayload, DropTarget};

    // A workspace drag only ever opens a window, so it must not preview a drop.
    if !app.drag_state.is_active()
        || matches!(app.drag_state.payload, Some(DragPayload::Workspace(_)))
    {
        return;
    }
    let Some(pos) = ui.ctx().input(|i| i.pointer.hover_pos()) else {
        return;
    };
    if !hit_rect.contains(pos) {
        return;
    }
    // Cloned only once the pointer is known to be here — this runs for every
    // leaf on every frame of a drag.
    let Some(payload) = app.drag_state.payload.clone() else {
        return;
    };

    let edge = crate::app::drag::edge_zone(split_rect, pos);
    let target = match edge {
        Some((dir, before)) => DropTarget::SplitEdge {
            group_id,
            dir,
            before,
        },
        None => DropTarget::GroupArea(group_id),
    };

    // Ask the resolver what this drop would actually do, so a highlight is
    // never shown for one that does nothing — dragging a pane onto its own
    // split, or splitting off a group's only pane.
    if matches!(
        crate::app::drag::resolve_group(payload, target.clone(), &app.pane_state),
        DragAction::Noop
    ) {
        return;
    }

    paint_drop_preview(ui, if edge.is_some() { split_rect } else { hit_rect }, edge);
    app.drag_state.drop_target = Some(target);
}

/// Apply a deferred action produced by a split's info bar header.
fn apply_info_bar_action(app: &mut App, action: InfoBarAction, ctx: &egui::Context) {
    match action {
        InfoBarAction::None => {}
        InfoBarAction::SetPosition(gid, pos) => {
            // No save_session() here: the next natural save (pane changes,
            // quit) records the split's position; the default for new splits
            // is in settings and saved at once.
            app.choose_info_bar_position(gid, pos);
        }
        InfoBarAction::Split(gid, dir) => {
            // The split is performed against the focused group, so hand focus
            // over before requesting it — otherwise clicking the button on a
            // non-focused split would split the wrong one.
            app.pane_state.focused_group_id = gid;
            if let Some(pid) = app
                .pane_state
                .groups
                .get(&gid)
                .and_then(|g| g.active_pane_id)
            {
                // Go through activate_pane so the session active flags, the
                // recency stamp and the group's own active pane all agree —
                // setting active_pane_id alone leaves them stale.
                app.activate_pane(pid);
            }
            app.deferred_split = Some(dir);
            // deferred_split is consumed at the top of the *next* update(), so
            // guarantee that frame happens instead of relying on the cursor
            // blink or a stray mouse move to schedule it.
            ctx.request_repaint();
        }
        InfoBarAction::Unsplit(request) => app.request_unsplit(request, ctx),
        InfoBarAction::CloseTab(pane_id) => {
            app.request_close_tab(pane_id, crate::app::close_guard::TabClose::Pane)
        }
        InfoBarAction::CloseAllInGroup(gid) => {
            app.request_close_all(CloseAllTarget::EditorGroup(gid));
        }
    }
}

/// Recursively render the group layout tree.
#[allow(clippy::too_many_arguments)]
fn render_group_node(
    app: &mut App,
    ui: &mut egui::Ui,
    node: &GroupNode,
    rect: egui::Rect,
    editor_texts: &mut EditorTexts,
    clicked_pane_id: &mut Option<u32>,
    clicked_group_id: &mut Option<GroupId>,
    editor_saves: &mut Vec<u32>,
    editor_preview_toggles: &mut Vec<u32>,
    pane_rects_snap: &mut Vec<(u32, egui::Rect)>,
    split_ratio_changes: &mut Vec<(u32, f32)>,
    pane_context_actions: &mut Vec<PaneContextAction>,
) {
    match node {
        GroupNode::Leaf { group_id } => {
            let group_id = *group_id;
            let is_focused = app.pane_state.focused_group_id == group_id;
            let group = app.pane_state.groups.get(&group_id).cloned();

            // Scope all leaf rendering under a group_id-keyed child UI so that
            // auto-generated widget IDs are unique across sibling groups in a
            // split.  Without this, two leaves share the parent `ui` and
            // `scope_builder` children get the same base `id`, leading to
            // egui "duplicate widget ID" warnings for interactive widgets.
            let mut leaf_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(*ui.layout())
                    .id_salt(group_id),
            );

            let Some(group) = group else {
                leaf_ui
                    .painter()
                    .rect_filled(rect, 0.0, theme::active().bg_term);
                leaf_ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new("Empty group")
                                .color(theme::active().overlay0)
                                .size(theme::FONT_TERM),
                        );
                    });
                });
                // No drop target: this leaf names a group that is not in the
                // map, so a move would detach the pane and have nowhere to put
                // it. `sync_groups_with_panes` prunes the leaf shortly after.
                return;
            };

            let has_live_panes = !group.is_empty()
                && group
                    .pane_ids
                    .iter()
                    .any(|pid| app.pane_state.panes.iter().any(|p| p.id == *pid));
            if !has_live_panes {
                leaf_ui
                    .painter()
                    .rect_filled(rect, 0.0, theme::active().bg_term);
                hit_test_drop(app, &leaf_ui, rect, rect, group_id);
                return;
            }

            // The tab bar, when on, runs along the top of the split; the info
            // bar and the content share what is below it.
            let (tab_bar_rect, body) = if app.settings.show_tab_bar {
                let bar = egui::Rect::from_min_size(
                    rect.min,
                    egui::vec2(rect.width(), theme::HEADER_H.min(rect.height())),
                );
                (
                    Some(bar),
                    egui::Rect::from_min_max(bar.left_bottom(), rect.max),
                )
            } else {
                (None, rect)
            };
            if let Some(bar) = tab_bar_rect {
                app.render_tab_bar(&mut leaf_ui, &group, group_id, is_focused, bar);
            }

            // Split the rest into optional info bar and content
            let info_bar_pos = app.info_bar_position(group_id);
            let info_h = if info_bar_pos != InfoBarPosition::Hidden {
                theme::INFO_BAR_H
            } else {
                0.0
            };

            let (info_bar_rect, content_rect) = match info_bar_pos {
                InfoBarPosition::Top => {
                    let ib = egui::Rect::from_min_size(body.min, egui::vec2(body.width(), info_h));
                    let cr = egui::Rect::from_min_size(
                        egui::pos2(body.min.x, body.min.y + info_h),
                        egui::vec2(body.width(), (body.height() - info_h).max(0.0)),
                    );
                    (Some(ib), cr)
                }
                InfoBarPosition::Bottom => {
                    let cr = egui::Rect::from_min_size(
                        body.min,
                        egui::vec2(body.width(), (body.height() - info_h).max(0.0)),
                    );
                    let ib = egui::Rect::from_min_size(
                        egui::pos2(body.min.x, cr.max.y),
                        egui::vec2(body.width(), info_h),
                    );
                    (Some(ib), cr)
                }
                InfoBarPosition::Hidden => (None, body),
            };

            // Render info bar (or show toggle when hidden)
            let mut info_bar_action = InfoBarAction::None;
            if let Some(ib_rect) = info_bar_rect {
                info_bar_action = app.render_info_bar(
                    &mut leaf_ui,
                    ib_rect,
                    group.active_pane_id,
                    group_id,
                    is_focused,
                );
            }

            // If active pane is filtered out, show empty state
            let active_filtered_out = if let Some(pid) = group.active_pane_id {
                !app.pane_state
                    .panes
                    .iter()
                    .find(|p| p.id == pid)
                    .map(|p| app.pane_passes_tab_filter(p))
                    .unwrap_or(true)
            } else {
                false
            };

            if active_filtered_out {
                let ctx = leaf_ui.ctx().clone();
                apply_info_bar_action(app, info_bar_action, &ctx);
                let t = theme::active();
                leaf_ui.painter().rect_filled(content_rect, 0.0, t.bg_term);
                leaf_ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new("No sessions match the current filter")
                                .color(t.overlay0)
                                .size(theme::FONT_UI_MD),
                        );
                    });
                });
                hit_test_drop(app, &leaf_ui, body, content_rect, group_id);
                return;
            }

            // Render the active pane's content
            let active_pid = group.active_pane_id;
            if let Some(pid) = active_pid {
                let has_splits = app.pane_state.groups.len() > 1;
                let mut diff_mode_changes = Vec::new();
                let mut diff_hunk_navigations: Vec<(u32, usize)> = Vec::new();
                let mut diff_clear_scroll_to_first: Vec<u32> = Vec::new();
                let mut scrollbar_clear_restore = Vec::new();
                let mut scrollbar_dragging = false;
                let mut conflict_view_toggles: Vec<(u32, bool)> = Vec::new();
                let mut zoom_requests: Vec<(u32, ZoomRequest)> = Vec::new();
                let mut note_link_actions = Vec::new();
                let note_header = app.pane_state.find(pid).and_then(|p| match &p.content {
                    PaneContent::NoteEditor(ne) => Some(app.notes_header_info(ne.workspace_id)),
                    _ => None,
                });
                let focused_pane_id = if is_focused { Some(pid) } else { None };
                let modal_open = app.any_modal_open();
                let preview_tips = app.preview_tips();

                {
                    let mut rctx = RenderCtx {
                        sessions: &app.session_state.sessions,
                        panes: &app.pane_state.panes,
                        editor_texts,
                        notes: &app.note_store,
                        cursor_alpha: app.cursor_alpha,
                        focused_pane_id,
                        active_term_geo: &mut app.active_term_geo,
                        selection_term_geo: &mut app.selection_term_geo,
                        active_term_ui_id: &mut app.active_term_ui_id,
                        clicked_pane_id,
                        editor_saves,
                        editor_preview_toggles,
                        pane_rects_snap,
                        split_ratio_changes,
                        pane_context_actions,
                        term_selection: &app.term_selection,
                        term_selection_sid: app.term_selection_sid,
                        modal_open,
                        font_size: app.settings.font_size,
                        cursor_style: app.settings.cursor_style,
                        has_splits,
                        flash: &app.flash,
                        text_search: &mut app.text_search,
                        diff_mode_changes: &mut diff_mode_changes,
                        diff_hunk_navigations: &mut diff_hunk_navigations,
                        diff_clear_scroll_to_first: &mut diff_clear_scroll_to_first,
                        scrollbar_clear_restore: &mut scrollbar_clear_restore,
                        scrollbar_dragging: &mut scrollbar_dragging,
                        conflict_view_toggles: &mut conflict_view_toggles,
                        note_header,
                        note_link_actions: &mut note_link_actions,
                        preview_tips,
                        pane_zoom: &app.pane_state.zoom,
                        zoom_requests: &mut zoom_requests,
                    };
                    render_leaf_content(&mut leaf_ui, pid, is_focused, content_rect, &mut rctx);
                }
                if !zoom_requests.is_empty() {
                    for (pane_id, request) in zoom_requests {
                        app.pane_state.zoom.apply(pane_id, request);
                    }
                    // Drawn at the new size next frame, without waiting for
                    // the pointer to move.
                    leaf_ui.ctx().request_repaint();
                }
                {
                    let super::super::pane_state::PaneState { panes, zoom, .. } =
                        &mut app.pane_state;
                    zoom.retain_open(|id| panes.iter().any(|p| p.id == id));
                }
                let ctx = leaf_ui.ctx().clone();
                app.run_note_link_actions(note_link_actions, &ctx);

                // Apply diff mode changes
                for (pane_id, new_mode) in diff_mode_changes {
                    if let Some(pane) = app.pane_state.panes.iter_mut().find(|p| p.id == pane_id) {
                        if let PaneContent::FileDiff(ref mut d) = pane.content {
                            d.diff_mode = new_mode;
                        }
                    }
                    app.settings.diff_view_mode = new_mode;
                    app.settings.save();
                }
                for (pane_id, hunk_idx) in diff_hunk_navigations {
                    if let Some(pane) = app.pane_state.panes.iter_mut().find(|p| p.id == pane_id) {
                        if let PaneContent::FileDiff(ref mut d) = pane.content {
                            d.current_hunk = hunk_idx;
                        }
                    }
                }
                for pane_id in diff_clear_scroll_to_first {
                    if let Some(pane) = app.pane_state.panes.iter_mut().find(|p| p.id == pane_id) {
                        if let PaneContent::FileDiff(ref mut d) = pane.content {
                            d.scroll_to_first_hunk = false;
                        }
                    }
                }
                for sid in scrollbar_clear_restore {
                    if let Some(entry) = app.session_state.sessions.iter_mut().find(|e| e.id == sid)
                    {
                        entry.restore_scroll_ready = false;
                        entry.restore_scroll_lines = None;
                    }
                }
                for (pane_id, sbs) in conflict_view_toggles {
                    if let Some(pane) = app.pane_state.panes.iter_mut().find(|p| p.id == pane_id) {
                        if let PaneContent::ConflictResolver(ref mut s) = pane.content {
                            s.side_by_side = sbs;
                        }
                    }
                }
            }

            // Show toggle when info bar is hidden (rendered after content to overlay)
            if info_bar_pos == InfoBarPosition::Hidden
                && app.render_info_bar_show_toggle(&mut leaf_ui, content_rect)
            {
                info_bar_action =
                    InfoBarAction::SetPosition(group_id, app.revealed_info_bar_position());
            }

            let ctx = leaf_ui.ctx().clone();
            apply_info_bar_action(app, info_bar_action, &ctx);

            // Route this leaf's drop target: near a content edge the drop
            // splits the group, anywhere else in the leaf it joins the group.
            hit_test_drop(app, &leaf_ui, body, content_rect, group_id);

            if split_takes_the_keyboard(&leaf_ui, rect, content_rect) {
                *clicked_group_id = Some(group_id);
            }
        }
        GroupNode::Split {
            split_id,
            dir,
            ratio,
            a,
            b,
        } => {
            // Collapse filtered-out sides
            let a_visible = node_has_visible_panes(app, a);
            let b_visible = node_has_visible_panes(app, b);

            if !a_visible && !b_visible {
                ui.painter().rect_filled(rect, 0.0, theme::active().bg_term);
                return;
            }

            if !a_visible {
                render_group_node(
                    app,
                    ui,
                    b,
                    rect,
                    editor_texts,
                    clicked_pane_id,
                    clicked_group_id,
                    editor_saves,
                    editor_preview_toggles,
                    pane_rects_snap,
                    split_ratio_changes,
                    pane_context_actions,
                );
                return;
            }

            if !b_visible {
                render_group_node(
                    app,
                    ui,
                    a,
                    rect,
                    editor_texts,
                    clicked_pane_id,
                    clicked_group_id,
                    editor_saves,
                    editor_preview_toggles,
                    pane_rects_snap,
                    split_ratio_changes,
                    pane_context_actions,
                );
                return;
            }

            // Both visible — normal split rendering
            let (rect_a, div_rect, rect_b) = split_rect(rect, *dir, *ratio);
            render_group_node(
                app,
                ui,
                a,
                rect_a,
                editor_texts,
                clicked_pane_id,
                clicked_group_id,
                editor_saves,
                editor_preview_toggles,
                pane_rects_snap,
                split_ratio_changes,
                pane_context_actions,
            );
            render_group_node(
                app,
                ui,
                b,
                rect_b,
                editor_texts,
                clicked_pane_id,
                clicked_group_id,
                editor_saves,
                editor_preview_toggles,
                pane_rects_snap,
                split_ratio_changes,
                pane_context_actions,
            );

            // Draw divider — reuse existing divider rendering
            let div_id = egui::Id::unique(("group_split_div", *split_id));
            let div_resp = ui.interact(div_rect, div_id, egui::Sense::drag());
            let is_active = div_resp.dragged() || div_resp.hovered();
            let anim_t =
                ui.ctx()
                    .animate_bool_with_time(div_id.with("anim"), is_active, theme::ANIM_FAST);
            let t = theme::active();
            let drag_t = ui.ctx().animate_bool_with_time(
                div_id.with("drag"),
                div_resp.dragged(),
                theme::ANIM_FAST,
            );
            let line_width =
                theme::STROKE_THIN + (theme::STROKE_MEDIUM - theme::STROKE_THIN) * drag_t;
            let line_color = theme::lerp_color(t.border_subtle, t.border_focus, anim_t);
            match dir {
                SplitDir::Horizontal => {
                    let cx = div_rect.center().x;
                    ui.painter().line_segment(
                        [
                            egui::pos2(cx, div_rect.min.y),
                            egui::pos2(cx, div_rect.max.y),
                        ],
                        egui::Stroke::new(line_width, line_color),
                    );
                }
                SplitDir::Vertical => {
                    let cy = div_rect.center().y;
                    ui.painter().line_segment(
                        [
                            egui::pos2(div_rect.min.x, cy),
                            egui::pos2(div_rect.max.x, cy),
                        ],
                        egui::Stroke::new(line_width, line_color),
                    );
                }
            }
            // Grab handle dots
            if anim_t > 0.01 {
                let dot_color = theme::lerp_color(
                    egui::Color32::TRANSPARENT,
                    theme::lerp_color(t.overlay0, t.fg_secondary, anim_t),
                    anim_t,
                );
                let center = div_rect.center();
                match dir {
                    SplitDir::Horizontal => {
                        for i in [-1.0_f32, 0.0, 1.0] {
                            ui.painter().circle_filled(
                                egui::pos2(center.x, center.y + i * theme::DOT_GAP),
                                theme::DOT_R,
                                dot_color,
                            );
                        }
                    }
                    SplitDir::Vertical => {
                        for i in [-1.0_f32, 0.0, 1.0] {
                            ui.painter().circle_filled(
                                egui::pos2(center.x + i * theme::DOT_GAP, center.y),
                                theme::DOT_R,
                                dot_color,
                            );
                        }
                    }
                }
            }

            // Handle drag to resize
            if div_resp.dragged() {
                let delta = div_resp.drag_delta();
                let (extent, movement, min_pane) = match dir {
                    SplitDir::Horizontal => {
                        (rect.width(), delta.x / rect.width(), theme::MIN_PANE_W)
                    }
                    SplitDir::Vertical => {
                        (rect.height(), delta.y / rect.height(), theme::MIN_PANE_H)
                    }
                };
                let min_ratio = if extent > 0.0 {
                    (min_pane / extent).clamp(0.1, 0.4)
                } else {
                    0.1
                };
                let new_ratio = (*ratio + movement).clamp(min_ratio, 1.0 - min_ratio);
                split_ratio_changes.push((*split_id, new_ratio));
            }

            // Cursor feedback
            let cursor = match dir {
                SplitDir::Horizontal => egui::CursorIcon::ResizeHorizontal,
                SplitDir::Vertical => egui::CursorIcon::ResizeVertical,
            };
            if div_resp.hovered() || div_resp.dragged() {
                ui.ctx().set_cursor_icon(cursor);
            }
        }
    }
}

impl App {
    /// New entry point: renders the entire group layout.
    ///
    /// Walks the GroupNode tree, rendering per-group tab bars and content.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn render_group_content(
        &mut self,
        ui: &mut egui::Ui,
        content_rect: egui::Rect,
        editor_texts: &mut EditorTexts,
        clicked_pane_id: &mut Option<u32>,
        clicked_group_id: &mut Option<GroupId>,
        editor_saves: &mut Vec<u32>,
        editor_preview_toggles: &mut Vec<u32>,
        pane_rects_snap: &mut Vec<(u32, egui::Rect)>,
        split_ratio_changes: &mut Vec<(u32, f32)>,
        pane_context_actions: &mut Vec<PaneContextAction>,
    ) {
        // Clear stale terminal geometry
        self.active_term_geo = None;
        self.selection_term_geo = None;

        let layout = self.pane_state.group_layout.clone();
        render_group_node(
            self,
            ui,
            &layout,
            content_rect,
            editor_texts,
            clicked_pane_id,
            clicked_group_id,
            editor_saves,
            editor_preview_toggles,
            pane_rects_snap,
            split_ratio_changes,
            pane_context_actions,
        );

        // Global flash overlay (rare — PTY spawn errors)
        self.flash
            .render_on_rect(ui.painter(), content_rect, feedback::FlashTarget::Global);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    /// Longer than any of these calls takes; still running then means the
    /// call deadlocked on egui's context lock.
    const DEADLOCK_LIMIT: Duration = Duration::from_secs(5);
    /// How long the context-lock race below runs.
    const RACE_FOR: Duration = Duration::from_millis(500);

    /// Runs `f` on its own thread; false if it hasn't returned within
    /// `DEADLOCK_LIMIT`.
    fn returns(f: impl FnOnce() + Send + 'static) -> bool {
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            f();
            let _ = done_tx.send(());
        });
        done_rx.recv_timeout(DEADLOCK_LIMIT).is_ok()
    }

    const SPLIT: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(400.0, 300.0));
    /// The split's content: below a 24 px bar at its top (an info bar or a
    /// tab bar, where drags start).
    const CONTENT: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(100.0, 124.0), egui::pos2(400.0, 300.0));
    const ON_THE_BAR: egui::Pos2 = egui::pos2(250.0, 112.0);

    fn button(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Runs one frame per entry of `frames` (after one that moves the
    /// pointer to `at`), optionally under a foreground area covering the
    /// split; whether any of them focused the split.
    fn split_takes_focus(at: egui::Pos2, frames: Vec<Vec<egui::Event>>, popup_over: bool) -> bool {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut time = 0.0;
        let mut input = |events| {
            time += 1.0 / 60.0;
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events,
                ..Default::default()
            }
        };
        let draw = |ui: &mut egui::Ui, focuses: &mut bool| {
            if popup_over {
                egui::Area::new(egui::Id::unique("popup"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(SPLIT.min)
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(SPLIT.size(), egui::Sense::click());
                    });
            }
            *focuses |= split_takes_the_keyboard(ui, SPLIT, CONTENT);
        };
        let mut focuses = false;
        // The area must exist for a frame before it covers the split.
        let first = input(vec![egui::Event::PointerMoved(at)]);
        crate::egui_test_frames::run_ui(&ctx, first, |ui| draw(ui, &mut focuses));
        for events in frames {
            let frame = input(events);
            crate::egui_test_frames::run_ui(&ctx, frame, |ui| draw(ui, &mut focuses));
        }
        focuses
    }

    /// One frame with the primary button pressed (not released) at `at`.
    fn press_focuses_split_at(at: egui::Pos2, popup_over: bool) -> bool {
        split_takes_focus(at, vec![vec![button(at, true)]], popup_over)
    }

    /// A press, then its release, at `at`.
    fn click_focuses_split_at(at: egui::Pos2) -> bool {
        split_takes_focus(
            at,
            vec![vec![button(at, true)], vec![button(at, false)]],
            false,
        )
    }

    #[test]
    fn a_press_in_another_split_focuses_it() {
        assert!(press_focuses_split_at(CONTENT.center(), false));
    }

    #[test]
    fn a_press_outside_the_split_leaves_it() {
        assert!(!press_focuses_split_at(egui::pos2(50.0, 50.0), false));
    }

    #[test]
    fn a_press_on_a_popup_over_a_split_keeps_the_focus() {
        assert!(!press_focuses_split_at(CONTENT.center(), true));
    }

    /// A tab dragged from a split's tab bar or info bar must not move the
    /// keyboard there when the press starts: only a click on the bar does.
    #[test]
    fn a_press_on_a_splits_bar_waits_for_the_click() {
        assert!(!press_focuses_split_at(ON_THE_BAR, false));
        assert!(click_focuses_split_at(ON_THE_BAR));
    }

    #[test]
    fn a_drag_from_a_splits_bar_never_focuses_it() {
        let away = ON_THE_BAR + egui::vec2(200.0, 150.0);
        let frames = vec![
            vec![button(ON_THE_BAR, true)],
            vec![egui::Event::PointerMoved(
                ON_THE_BAR + egui::vec2(40.0, 0.0),
            )],
            vec![egui::Event::PointerMoved(away)],
            vec![button(away, false)],
        ];
        assert!(!split_takes_focus(ON_THE_BAR, frames, false));
    }

    /// The grab strip of a divider or a side panel's edge reaches a few
    /// points into the split: a press there starts a resize, not a focus.
    #[test]
    fn a_press_on_the_edge_grab_strip_waits_for_the_click() {
        let near_edge = egui::pos2(CONTENT.min.x + 1.0, CONTENT.center().y);
        assert!(!press_focuses_split_at(near_edge, false));
        assert!(click_focuses_split_at(near_edge));
    }

    #[test]
    fn active_text_box_round_trip_never_locks_the_context_twice() {
        assert!(returns(|| {
            let ctx = egui::Context::default();
            let id = egui::Id::unique("text box");
            remember_active_text_box(&ctx, id);
            assert_eq!(active_text_box_id(&ctx), Some(id));
        }));
    }

    #[test]
    fn reading_the_active_text_box_survives_a_thread_asking_for_repaints() {
        // A PTY reader asks for a repaint (the context's write lock) after
        // every read of shell output, while the UI reads the text box id.
        assert!(returns(|| {
            let ctx = egui::Context::default();
            let stop = Arc::new(AtomicBool::new(false));
            let repainter = {
                let (ctx, stop) = (ctx.clone(), Arc::clone(&stop));
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        ctx.request_repaint();
                    }
                })
            };
            let end = Instant::now() + RACE_FOR;
            while Instant::now() < end {
                let _ = active_text_box_id(&ctx);
            }
            stop.store(true, Ordering::Relaxed);
            repainter.join().unwrap();
        }));
    }

    fn r() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(200.0, 100.0))
    }

    #[test]
    fn join_preview_covers_whole_rect() {
        assert_eq!(drop_preview_rect(r(), None), r());
    }

    #[test]
    fn edge_previews_cover_the_matching_half() {
        let rect = r();
        for (edge, expect_min, expect_max) in [
            (
                (SplitDir::Horizontal, true),
                egui::pos2(10.0, 20.0),
                egui::pos2(110.0, 120.0),
            ),
            (
                (SplitDir::Horizontal, false),
                egui::pos2(110.0, 20.0),
                egui::pos2(210.0, 120.0),
            ),
            (
                (SplitDir::Vertical, true),
                egui::pos2(10.0, 20.0),
                egui::pos2(210.0, 70.0),
            ),
            (
                (SplitDir::Vertical, false),
                egui::pos2(10.0, 70.0),
                egui::pos2(210.0, 120.0),
            ),
        ] {
            let got = drop_preview_rect(rect, Some(edge));
            assert_eq!(got.min, expect_min, "min for {edge:?}");
            assert_eq!(got.max, expect_max, "max for {edge:?}");
        }
    }

    #[test]
    fn every_edge_preview_is_half_the_area() {
        let rect = r();
        let full = rect.width() * rect.height();
        for dir in [SplitDir::Horizontal, SplitDir::Vertical] {
            for before in [true, false] {
                let half = drop_preview_rect(rect, Some((dir, before)));
                assert!((half.width() * half.height() - full / 2.0).abs() < 0.01);
                assert!(rect.contains_rect(half));
            }
        }
    }
}
