use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
    term::{cell::Flags, TermMode},
    vte::ansi::{Color, NamedColor, Rgb},
};
use egui::{vec2, FontId, Pos2, Rect, Sense};
use parking_lot::{Mutex, RwLock};

use crate::app::settings::CursorStyle;
use crate::terminal::cell_text::{marks, push_cell_text};
use crate::terminal::selection::{ScreenSpan, TermSelection};
use crate::terminal::Session;
use crate::theme::{self, Theme};

use super::term_mesh::{self, AtlasGrowthFix, AtlasStamp, ContentKey, PaintKey};

#[derive(Clone, Debug)]
pub struct TerminalGeometry {
    pub rect: Rect,
    pub cell_w: f32,
    pub cell_h: f32,
    /// When the user drags the terminal scrollbar, this is set to the target
    /// `display_offset` that the caller should apply to the terminal.
    pub scrollbar_drag_offset: Option<usize>,
    /// True while the pointer hovers over the scrollbar hit region.
    pub scrollbar_hovered: bool,
    /// Session ID this geometry belongs to — used to route mouse/scroll events
    /// to the correct terminal in split pane views.
    pub session_id: Option<u32>,
    /// The cell the terminal's cursor is on (column, row), shown or not;
    /// None while the view is scrolled away from it.
    pub caret: Option<(usize, usize)>,
}

impl TerminalGeometry {
    pub fn to_cell(&self, pos: Pos2) -> Option<(u16, u16)> {
        if !self.rect.contains(pos) {
            return None;
        }
        let col = ((pos.x - self.rect.min.x) / self.cell_w) as u16;
        let row = ((pos.y - self.rect.min.y) / self.cell_h) as u16;
        Some((col, row))
    }

    /// Where the cursor's cell is drawn.
    pub fn caret_rect(&self) -> Option<Rect> {
        let (col, row) = self.caret?;
        let offset = vec2(col as f32 * self.cell_w, row as f32 * self.cell_h);
        Some(Rect::from_min_size(
            self.rect.min + offset,
            vec2(self.cell_w, self.cell_h),
        ))
    }

    /// The cell nearest `pos`: a point past the text area's edges counts as
    /// the edge cell beside it (a selection dragged out of the terminal).
    pub fn nearest_cell(&self, pos: Pos2) -> Option<(u16, u16)> {
        if !(pos.x.is_finite() && pos.y.is_finite()) {
            return None;
        }
        // The last pixel inside, never left of / above the first one.
        let max_x = (self.rect.max.x - 1.0).max(self.rect.min.x);
        let max_y = (self.rect.max.y - 1.0).max(self.rect.min.y);
        self.to_cell(egui::pos2(
            pos.x.clamp(self.rect.min.x, max_x),
            pos.y.clamp(self.rect.min.y, max_y),
        ))
    }
}

/// Terminal grid dimensions `(cols, rows)` that fit inside `outer_rect` (the
/// pane content area) for the given cell size.
///
/// Single source of truth shared by the renderer and the PTY resizer: the grid
/// must never be larger than the drawn area, otherwise alacritty wraps at more
/// columns/rows than are painted and content is hidden past the right edge /
/// under the info bar. Subtracts the same paddings the renderer applies.
pub fn grid_size_for_rect(outer_rect: Rect, cell_w: f32, cell_h: f32) -> (usize, usize) {
    let w = (outer_rect.width() - theme::TERM_PAD_LEFT - theme::TERM_PAD_RIGHT).max(0.0);
    let h = (outer_rect.height() - theme::TERM_PAD_TOP - theme::TERM_PAD_BOTTOM).max(0.0);
    let cols = if cell_w > 0.0 {
        (w / cell_w) as usize
    } else {
        0
    };
    let rows = if cell_h > 0.0 {
        (h / cell_h) as usize
    } else {
        0
    };
    (cols, rows)
}

/// Pre-resolved per-cell render data. Filled while holding the session
/// read-lock briefly, then read without the lock during paint so the PTY
/// reader thread isn't blocked by the (much slower) text-shaping pass.
#[derive(Clone, Copy)]
pub(super) struct CellInfo {
    pub(super) ch: char,
    pub(super) fg: egui::Color32,
    pub(super) bg: egui::Color32,
    pub(super) bold: bool,
    pub(super) underline: bool,
    pub(super) strike: bool,
    pub(super) wide: bool,
}

impl CellInfo {
    pub(super) const EMPTY: CellInfo = CellInfo {
        ch: ' ',
        fg: egui::Color32::TRANSPARENT,
        bg: egui::Color32::TRANSPARENT,
        bold: false,
        underline: false,
        strike: false,
        wide: false,
    };
}

/// Longest a frame waits for the session lock before painting the last
/// snapshot instead. The PTY reader holds it ≈0.6 ms per chunk and hands it
/// over fairly, so this is rarely reached.
const LOCK_WAIT_BUDGET: Duration = Duration::from_millis(2);

/// How soon to try again after painting a snapshot the lock kept from
/// being refreshed.
const BUSY_REPAINT_AFTER: Duration = Duration::from_millis(8);

/// What a terminal showed when it was last drawn: its cells, resolved for
/// painting, plus scroll and cursor state, and the mesh built from them
/// (see `term_mesh`). Each session keeps its own, so a frame that can't get
/// the lock paints this instead of a blank terminal, and a frame where
/// nothing changed copies nothing and paints the kept mesh.
#[derive(Default)]
pub struct TerminalSnapshot {
    cells: Vec<CellInfo>,
    /// The cells whose character has marks combining with it (accents), by
    /// their place in `cells`, in order, with the whole text to draw.
    marked: Vec<(usize, String)>,
    cols: usize,
    display_offset: usize,
    history: usize,
    /// Where the cursor is, shown or not; None while it is out of view.
    caret: Option<(usize, usize)>,
    /// Whether the program shows the cursor.
    cursor_shown: bool,
    /// False until the first successful read.
    drawn: bool,
    /// What `cells` were copied for; None before the first copy.
    content: Option<ContentKey>,
    /// Bumped on every copy of `cells`, so the mesh knows it is stale.
    copies: u64,
    /// The cells as one mesh, and what it was built for.
    mesh: Option<(PaintKey, Arc<egui::Mesh>)>,
}

pub struct TerminalView<'a> {
    session: Arc<RwLock<Session>>,
    snapshot: &'a Mutex<TerminalSnapshot>,
}

impl<'a> TerminalView<'a> {
    pub fn new(session: Arc<RwLock<Session>>, snapshot: &'a Mutex<TerminalSnapshot>) -> Self {
        Self { session, snapshot }
    }

    /// Render the terminal. `cursor_alpha` controls blink fade (0.0–1.0).
    /// Scroll position is read from the term's internal `display_offset`.
    pub fn show(
        &self,
        ui: &mut egui::Ui,
        is_focused: bool,
        cursor_alpha: f32,
        selection: Option<&TermSelection>,
        font_size: f32,
        cursor_style: CursorStyle,
    ) -> TerminalGeometry {
        let outer_rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(outer_rect);
        let t = theme::active();
        painter.rect_filled(outer_rect, 0.0, t.bg_term);

        let font_id = FontId::monospace(font_size);
        let cell_height = ui.fonts_mut(|f| f.row_height(&font_id));
        let cell_width = ui.fonts_mut(|f| f.glyph_width(&font_id, 'M'));

        let rect = Rect::from_min_max(
            egui::pos2(
                outer_rect.min.x + theme::TERM_PAD_LEFT,
                outer_rect.min.y + theme::TERM_PAD_TOP,
            ),
            egui::pos2(
                (outer_rect.max.x - theme::TERM_PAD_RIGHT)
                    .max(outer_rect.min.x + theme::TERM_PAD_LEFT),
                (outer_rect.max.y - theme::TERM_PAD_BOTTOM)
                    .max(outer_rect.min.y + theme::TERM_PAD_TOP),
            ),
        );

        let (visible_cols, visible_rows) = grid_size_for_rect(outer_rect, cell_width, cell_height);

        if visible_rows == 0 || visible_cols == 0 {
            ui.allocate_rect(outer_rect, Sense::hover());
            return TerminalGeometry {
                rect,
                cell_w: cell_width,
                cell_h: cell_height,
                scrollbar_drag_offset: None,
                scrollbar_hovered: false,
                session_id: None,
                caret: None,
            };
        }

        // ── Snapshot phase: copy out everything we need from the Term under
        //    the read lock, then drop the lock before painting. This keeps
        //    the PTY reader thread (which takes the write lock) from being
        //    blocked for the full paint duration. If the lock stays busy
        //    past `LOCK_WAIT_BUDGET`, the last snapshot is painted instead.
        let mut snap = self.snapshot.lock();
        match self.session.try_read_for(LOCK_WAIT_BUDGET) {
            Some(session) => {
                let term = &session.term;
                let grid = term.grid();
                let term_cols = term.columns();
                let term_rows = term.screen_lines();
                let cols = term_cols.min(visible_cols);
                let display_offset = grid.display_offset();
                let history = grid.history_size();
                let show_cursor = term.mode().contains(TermMode::SHOW_CURSOR);
                let content = ContentKey {
                    generation: session.content_generation().load(Ordering::Acquire),
                    display_offset,
                    rows: visible_rows,
                    cols,
                    theme: t.id,
                };
                if snap.content == Some(content) {
                    // Nothing it shows changed: cells, scroll and cursor
                    // are as copied last time.
                    drop(session);
                } else {
                    snap.cells.clear();
                    snap.marked.clear();
                    snap.cells.reserve(visible_rows.saturating_mul(cols));

                    let min_line = -(history as i32);
                    let max_line = term_rows as i32 - 1;
                    for screen_row in 0..visible_rows {
                        let grid_line = screen_row as i32 - display_offset as i32;
                        if grid_line < min_line || grid_line > max_line {
                            for _ in 0..cols {
                                snap.cells.push(CellInfo::EMPTY);
                            }
                            continue;
                        }
                        for col in 0..cols {
                            let cell = &grid[Line(grid_line)][Column(col)];
                            let inv = cell.flags.contains(Flags::INVERSE);
                            let eff_fg = if inv { cell.bg } else { cell.fg };
                            let eff_bg = if inv { cell.fg } else { cell.bg };
                            let hidden = cell.flags.contains(Flags::HIDDEN);
                            let spacer = cell.flags.contains(Flags::WIDE_CHAR_SPACER);
                            let ch = if hidden || spacer { ' ' } else { cell.c };

                            let resolved_bg = resolve_color(eff_bg, false, t);
                            let visible_bg = if resolved_bg == egui::Color32::TRANSPARENT {
                                t.bg_term
                            } else {
                                resolved_bg
                            };

                            let mut fg = resolve_color(eff_fg, true, t);
                            if cell.flags.contains(Flags::BOLD) {
                                fg = match eff_fg {
                                    Color::Named(NamedColor::Black) => t.ansi[8],
                                    Color::Named(NamedColor::Red) => t.ansi[9],
                                    Color::Named(NamedColor::Green) => t.ansi[10],
                                    Color::Named(NamedColor::Yellow) => t.ansi[11],
                                    Color::Named(NamedColor::Blue) => t.ansi[12],
                                    Color::Named(NamedColor::Magenta) => t.ansi[13],
                                    Color::Named(NamedColor::Cyan) => t.ansi[14],
                                    Color::Named(NamedColor::White) => t.ansi[15],
                                    _ => fg,
                                };
                            }
                            if cell.flags.contains(Flags::DIM) {
                                let [fr, fgc, fb, _] = fg.to_array();
                                let [br, bgc, bb, _] = visible_bg.to_array();
                                fg = egui::Color32::from_rgb(
                                    ((fr as u16 + br as u16) / 2) as u8,
                                    ((fgc as u16 + bgc as u16) / 2) as u8,
                                    ((fb as u16 + bb as u16) / 2) as u8,
                                );
                            }
                            fg = theme::ensure_term_contrast(fg, visible_bg);

                            if ch != ' ' && !marks(cell).is_empty() {
                                let mut text = String::new();
                                push_cell_text(&mut text, cell);
                                let place = snap.cells.len();
                                snap.marked.push((place, text));
                            }
                            snap.cells.push(CellInfo {
                                ch,
                                fg,
                                bg: resolved_bg,
                                bold: cell.flags.contains(Flags::BOLD),
                                underline: cell.flags.contains(Flags::UNDERLINE),
                                strike: cell.flags.contains(Flags::STRIKEOUT),
                                wide: cell.flags.contains(Flags::WIDE_CHAR),
                            });
                        }
                    }

                    let caret = if display_offset == 0 {
                        let pt = grid.cursor.point;
                        let cx = pt.column.0;
                        let cy = pt.line.0;
                        if cy >= 0 && cx < cols && (cy as usize) < term_rows {
                            Some((cx, cy as usize))
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    drop(session);
                    snap.cols = cols;
                    snap.display_offset = display_offset;
                    snap.history = history;
                    snap.caret = caret;
                    snap.cursor_shown = show_cursor;
                    snap.drawn = true;
                    snap.content = Some(content);
                    snap.copies += 1;
                }
            }
            None if snap.drawn => {
                ui.ctx().request_repaint_after(BUSY_REPAINT_AFTER);
            }
            None => {
                ui.ctx().request_repaint_after(BUSY_REPAINT_AFTER);
                ui.allocate_rect(outer_rect, Sense::hover());
                return TerminalGeometry {
                    rect,
                    cell_w: cell_width,
                    cell_h: cell_height,
                    scrollbar_drag_offset: None,
                    scrollbar_hovered: false,
                    session_id: None,
                    caret: None,
                };
            }
        }
        let (cols, display_offset, history, caret) =
            (snap.cols, snap.display_offset, snap.history, snap.caret);
        let cursor = caret.filter(|_| snap.cursor_shown);

        // ── Paint phase: no lock held. The cells as one kept mesh, rebuilt
        //    only when they or where and how they are drawn changed. ───────
        let pixels_per_point = ui.ctx().pixels_per_point();
        let paint_key = PaintKey {
            copies: snap.copies,
            origin: rect.min,
            cell: vec2(cell_width, cell_height),
            font_size,
            pixels_per_point,
            atlas: AtlasStamp::now(ui),
        };
        let mesh = match &snap.mesh {
            Some((key, mesh)) if key.same(&paint_key) => Arc::clone(mesh),
            _ => {
                let shapes = term_mesh::cell_shapes(
                    ui,
                    &term_mesh::Cells {
                        cells: &snap.cells,
                        marked: &snap.marked,
                        cols,
                    },
                    visible_rows,
                    rect.min,
                    paint_key.cell,
                    &font_id,
                );
                let (mesh, atlas_size) = term_mesh::tessellate(ui.ctx(), shapes, pixels_per_point);
                let mesh = Arc::new(mesh);
                let paint_key = PaintKey {
                    atlas: paint_key.atlas.tessellated_at(atlas_size),
                    ..paint_key
                };
                snap.mesh = Some((paint_key, Arc::clone(&mesh)));
                mesh
            }
        };
        if !mesh.is_empty() {
            if let Some((key, _)) = &snap.mesh {
                AtlasGrowthFix::track(ui.ctx(), &mesh, key.atlas.image_size());
            }
            painter.add(egui::Shape::Mesh(mesh));
        }
        let snap = &*snap;

        // ── Cursor ─────────────────────────────────────────────────────────────
        // Only draw cursor in live view (display_offset == 0) and when cursor
        // should be visible per hardware (SHOW_CURSOR mode) and blink phase.
        // The snapshot phase already filtered for SHOW_CURSOR + live-view +
        // bounds, so `cursor` is Some only when we should consider drawing.
        if let Some((cx, cy)) = cursor {
            if cursor_alpha > 0.01 || !is_focused {
                let cursor_origin =
                    rect.min + vec2(cx as f32 * cell_width, cy as f32 * cell_height);
                if is_focused {
                    let color = crate::theme::with_alpha(
                        t.cursor_color,
                        (t.cursor_color.a() as f32 * cursor_alpha) as u8,
                    );
                    match cursor_style {
                        CursorStyle::Block => {
                            let cursor_rect =
                                Rect::from_min_size(cursor_origin, vec2(cell_width, cell_height));
                            painter.rect_filled(cursor_rect, 0.0, color);
                        }
                        CursorStyle::Underline => {
                            let cursor_rect = Rect::from_min_size(
                                egui::pos2(cursor_origin.x, cursor_origin.y + cell_height - 2.0),
                                vec2(cell_width, 2.0),
                            );
                            painter.rect_filled(cursor_rect, 0.0, color);
                        }
                        CursorStyle::Beam => {
                            let cursor_rect =
                                Rect::from_min_size(cursor_origin, vec2(2.0, cell_height));
                            painter.rect_filled(cursor_rect, 0.0, color);
                        }
                    }
                } else {
                    let cursor_rect =
                        Rect::from_min_size(cursor_origin, vec2(cell_width, cell_height));
                    painter.rect_stroke(
                        cursor_rect,
                        0.0,
                        egui::Stroke::new(1.5_f32, t.cursor_dim_color),
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }

        // ── Selection highlight ────────────────────────────────────────────────
        let span =
            selection.and_then(|sel| sel.on_screen(display_offset, visible_rows, cols as u16));
        if let Some(ScreenSpan {
            start_row: sr,
            start_col: sc,
            end_row: er,
            end_col: ec,
        }) = span
        {
            let sel_color = t.selection_bg;
            let (sc, ec) = {
                let buf = &snap.cells;
                let snap_start = |col: u16, row: u16| -> u16 {
                    if col > 0 && (row as usize) < visible_rows {
                        let prev_idx = row as usize * cols + (col as usize - 1);
                        if prev_idx < buf.len() && buf[prev_idx].wide {
                            return col - 1;
                        }
                    }
                    col
                };
                let snap_end = |col: u16, row: u16| -> u16 {
                    if (row as usize) < visible_rows {
                        let idx = row as usize * cols + col as usize;
                        if idx < buf.len() && buf[idx].wide {
                            return col + 1;
                        }
                    }
                    col
                };
                (snap_start(sc, sr), snap_end(ec, er))
            };
            for screen_row in sr..=er {
                let y = rect.min.y + screen_row as f32 * cell_height;
                let start_col = if screen_row == sr { sc } else { 0 };
                let end_col = if screen_row == er {
                    (ec + 1).min(cols as u16)
                } else {
                    cols as u16
                };
                let x0 = rect.min.x + start_col as f32 * cell_width;
                let x1 = rect.min.x + end_col as f32 * cell_width;
                painter.rect_filled(
                    Rect::from_min_max(egui::pos2(x0, y), egui::pos2(x1, y + cell_height)),
                    0.0,
                    sel_color,
                );
            }
        }

        // ── Interactive scrollbar ───────────────────────────────────────────────
        let mut scrollbar_drag_offset = None;
        let mut scrollbar_hovered = false;

        if history > 0 {
            let total_lines = history + visible_rows;

            let bar_w_thin = theme::SCROLLBAR_W_IDLE;
            let bar_w_wide = theme::SCROLLBAR_W_ACTIVE;
            let hit_w = theme::SCROLLBAR_HIT_W;

            let sb_right = outer_rect.max.x;
            let hit_rect = egui::Rect::from_min_max(
                egui::pos2(sb_right - hit_w, outer_rect.min.y),
                egui::pos2(sb_right, outer_rect.max.y),
            );

            // Register with egui so the divider's interact_radius (5px)
            // doesn't steal drags that belong to the scrollbar.
            let sb_widget_id = ui.scope_id().with("term_sb_widget");
            ui.interact(hit_rect, sb_widget_id, Sense::drag());

            let (pointer_pos, primary_pressed, any_down) = ui.input(|i| {
                (
                    i.pointer.latest_pos(),
                    i.pointer.primary_pressed(),
                    i.pointer.any_down(),
                )
            });

            let pointer_in_hit = pointer_pos.map(|p| hit_rect.contains(p)).unwrap_or(false);

            let sb_mem_id = ui.scope_id().with("term_sb_dragging");
            let was_dragging = ui.data_mut(|d| *d.get_temp_mut_or_default::<bool>(sb_mem_id));
            let other_widget_dragging = ui.ctx().dragged_id().is_some_and(|id| id != sb_widget_id);
            let is_dragging = (was_dragging && any_down)
                || (!other_widget_dragging && pointer_in_hit && primary_pressed);
            ui.data_mut(|d| d.insert_temp(sb_mem_id, is_dragging));

            scrollbar_hovered = pointer_in_hit || is_dragging;

            let bar_w = if scrollbar_hovered {
                bar_w_wide
            } else {
                bar_w_thin
            };
            let thumb_frac = (visible_rows as f32 / total_lines as f32).min(1.0);
            let thumb_h = (outer_rect.height() * thumb_frac)
                .max(theme::SCROLLBAR_MIN_THUMB)
                .min(outer_rect.height());
            let track_h = (outer_rect.height() - thumb_h).max(0.0);

            let lines_above = history.saturating_sub(display_offset);
            let top_frac = lines_above as f32 / (total_lines - visible_rows).max(1) as f32;
            let thumb_y = outer_rect.min.y + track_h * top_frac;

            if is_dragging {
                if let Some(pos) = pointer_pos {
                    let click_y = (pos.y - outer_rect.min.y - thumb_h * 0.5).clamp(0.0, track_h);
                    let frac = if track_h > 0.0 {
                        click_y / track_h
                    } else {
                        0.0
                    };
                    let target_lines_above =
                        (frac * (total_lines - visible_rows) as f32).round() as usize;
                    let target_offset = history.saturating_sub(target_lines_above);
                    scrollbar_drag_offset = Some(target_offset);
                }
            }

            let bar_color = if is_dragging {
                crate::theme::with_alpha(t.scrollbar_color, theme::ALPHA_SCROLLBAR_DRAG)
            } else if pointer_in_hit {
                crate::theme::with_alpha(t.scrollbar_color, theme::ALPHA_SCROLLBAR_HOVER)
            } else {
                crate::theme::with_alpha(t.scrollbar_color, theme::ALPHA_SCROLLBAR_IDLE)
            };

            if scrollbar_hovered {
                let track_rect = egui::Rect::from_min_max(
                    egui::pos2(sb_right - bar_w_wide, outer_rect.min.y),
                    egui::pos2(sb_right, outer_rect.max.y),
                );
                let track_color = crate::theme::with_alpha(t.scrollbar_color, 30);
                painter.rect_filled(track_rect, bar_w_wide * 0.5, track_color);
            }

            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(sb_right - bar_w, thumb_y),
                egui::vec2(bar_w, thumb_h),
            );
            painter.rect_filled(bar_rect, bar_w * 0.5, bar_color);
        }

        ui.allocate_rect(outer_rect, Sense::hover());

        TerminalGeometry {
            rect,
            cell_w: cell_width,
            cell_h: cell_height,
            scrollbar_drag_offset,
            scrollbar_hovered,
            session_id: None,
            caret,
        }
    }
}

fn resolve_color(color: Color, is_fg: bool, t: &Theme) -> egui::Color32 {
    match color {
        Color::Named(named) => resolve_named(named, is_fg, t),
        Color::Spec(Rgb { r, g, b }) => egui::Color32::from_rgb(r, g, b),
        Color::Indexed(i) => {
            let (r, g, b) = ansi_indexed(i, t);
            egui::Color32::from_rgb(r, g, b)
        }
    }
}

fn resolve_named(named: NamedColor, is_fg: bool, t: &Theme) -> egui::Color32 {
    match named {
        NamedColor::Foreground => t.text,
        // As a cell background, the default shows the terminal's own (painted
        // once, behind every cell). As a text colour (reverse video swaps it
        // in) it must be that colour itself, or the text is invisible.
        NamedColor::Background => {
            if is_fg {
                t.bg_term
            } else {
                egui::Color32::TRANSPARENT
            }
        }
        NamedColor::Black => t.ansi[0],
        NamedColor::Red => t.ansi[1],
        NamedColor::Green => t.ansi[2],
        NamedColor::Yellow => t.ansi[3],
        NamedColor::Blue => t.ansi[4],
        NamedColor::Magenta => t.ansi[5],
        NamedColor::Cyan => t.ansi[6],
        NamedColor::White => t.ansi[7],
        NamedColor::BrightBlack => t.ansi[8],
        NamedColor::BrightRed => t.ansi[9],
        NamedColor::BrightGreen => t.ansi[10],
        NamedColor::BrightYellow => t.ansi[11],
        NamedColor::BrightBlue => t.ansi[12],
        NamedColor::BrightMagenta => t.ansi[13],
        NamedColor::BrightCyan => t.ansi[14],
        NamedColor::BrightWhite => t.ansi[15],
        _ => {
            if is_fg {
                t.text
            } else {
                egui::Color32::TRANSPARENT
            }
        }
    }
}

fn ansi_indexed(index: u8, t: &Theme) -> (u8, u8, u8) {
    match index {
        0..=15 => {
            let c = t.ansi[index as usize];
            let [r, g, b, _] = c.to_array();
            (r, g, b)
        }
        16..=231 => {
            const CUBE_STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let n = (index - 16) as usize;
            let r = CUBE_STEPS[n / 36];
            let g = CUBE_STEPS[(n / 6) % 6];
            let b = CUBE_STEPS[n % 6];
            (r, g, b)
        }
        232..=255 => {
            let v = 8 + (index - 232) * 10;
            (v, v, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    // ── Drawing, kept meshes and a busy session lock ──────────────────────

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
    const PANE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));

    /// One frame drawing the terminal in `pane`; the meshes it painted (the
    /// terminal's cells: one mesh, or none before anything was read).
    fn frame_and_place(
        ctx: &egui::Context,
        session: &Arc<RwLock<Session>>,
        snapshot: &Mutex<TerminalSnapshot>,
        pane: Rect,
    ) -> (Vec<Arc<egui::Mesh>>, TerminalGeometry) {
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        };
        let mut place = None;
        let output = crate::egui_test_frames::run_ui(ctx, input, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(pane), |ui| {
                place = Some(TerminalView::new(Arc::clone(session), snapshot).show(
                    ui,
                    true,
                    1.0,
                    None,
                    theme::FONT_TERM,
                    CursorStyle::Block,
                ));
            });
        });
        let meshes = output
            .shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect();
        (meshes, place.expect("it was drawn"))
    }

    fn frame(
        ctx: &egui::Context,
        session: &Arc<RwLock<Session>>,
        snapshot: &Mutex<TerminalSnapshot>,
        pane: Rect,
    ) -> Vec<Arc<egui::Mesh>> {
        frame_and_place(ctx, session, snapshot, pane).0
    }

    /// One frame with `events`, in a pane `height` high: what it says of the
    /// scrollbar's drag.
    fn drag_frame(
        ctx: &egui::Context,
        session: &Arc<RwLock<Session>>,
        height: f32,
        events: Vec<egui::Event>,
    ) -> Option<usize> {
        let pane = Rect::from_min_size(PANE.min, vec2(PANE.width(), height));
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let mut dragged_to = None;
        let _ = crate::egui_test_frames::run_ui(ctx, input, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(pane), |ui| {
                let shown = TerminalView::new(Arc::clone(session), &snapshot).show(
                    ui,
                    true,
                    1.0,
                    None,
                    theme::FONT_TERM,
                    CursorStyle::Block,
                );
                dragged_to = shown.scrollbar_drag_offset;
            });
        });
        dragged_to
    }

    fn press_on_the_scrollbar(height: f32) -> Vec<egui::Event> {
        let pos = pos2(PANE.max.x - 2.0, height / 2.0);
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    /// Too low for the thumb to move: a drag goes to the oldest line.
    #[test]
    fn a_scrollbar_with_no_room_drags_to_the_top() {
        let session = session_showing(&"line\r\n".repeat(100));
        let history = session.read().term.grid().history_size();
        let ctx = egui::Context::default();
        // A row of text fits, and the smallest thumb does not.
        let low = theme::SCROLLBAR_MIN_THUMB - 2.0;
        drag_frame(&ctx, &session, low, Vec::new());
        let to = drag_frame(&ctx, &session, low, press_on_the_scrollbar(low));
        assert_eq!(to, Some(history));
    }

    #[test]
    fn a_scrollbar_drag_with_the_pointer_gone_scrolls_nothing() {
        let session = session_showing(&"line\r\n".repeat(100));
        let ctx = egui::Context::default();
        drag_frame(&ctx, &session, PANE.height(), Vec::new());
        let at = press_on_the_scrollbar(PANE.height());
        assert!(drag_frame(&ctx, &session, PANE.height(), at).is_some());
        let gone = vec![egui::Event::PointerGone];
        assert_eq!(drag_frame(&ctx, &session, PANE.height(), gone), None);
    }

    fn draw(
        session: &Arc<RwLock<Session>>,
        snapshot: &Mutex<TerminalSnapshot>,
    ) -> Vec<Arc<egui::Mesh>> {
        frame(&egui::Context::default(), session, snapshot, PANE)
    }

    fn only(meshes: Vec<Arc<egui::Mesh>>) -> Arc<egui::Mesh> {
        assert_eq!(meshes.len(), 1, "one mesh per terminal");
        meshes.into_iter().next().unwrap()
    }

    fn feed(session: &Arc<RwLock<Session>>, text: &str) {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut s = session.write();
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut s.term, text.as_bytes());
        s.mark_content_changed();
    }

    fn session_showing(text: &str) -> Arc<RwLock<Session>> {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut session = Session::new_for_test(1, 80, 24);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, text.as_bytes());
        Arc::new(RwLock::new(session))
    }

    fn shown_text(snapshot: &Mutex<TerminalSnapshot>) -> String {
        snapshot.lock().cells.iter().map(|c| c.ch).collect()
    }

    /// Reverse video swaps the default background into the text colour: the
    /// text must still be drawn opaque, in a colour unlike its background.
    #[test]
    fn reverse_video_text_on_default_colours_is_visible() {
        let session = session_showing("\x1b[7mINV\x1b[0m");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let _ = draw(&session, &snapshot);
        let snap = snapshot.lock();
        let cell = snap.cells[0];
        assert_eq!(cell.ch, 'I');
        assert_eq!(cell.fg.a(), u8::MAX, "text colour is opaque");
        assert_eq!(
            cell.bg,
            theme::active().text,
            "background is the text colour"
        );
        assert_ne!(cell.fg, cell.bg, "text differs from its background");
    }

    #[test]
    fn background_as_text_colour_is_the_terminal_background() {
        let t = theme::active();
        assert_eq!(resolve_named(NamedColor::Background, true, t), t.bg_term);
        assert_eq!(
            resolve_named(NamedColor::Background, false, t),
            egui::Color32::TRANSPARENT
        );
    }

    #[test]
    fn a_colour_with_no_slot_of_its_own_is_the_text_or_nothing() {
        let t = theme::active();
        assert_eq!(resolve_named(NamedColor::DimForeground, true, t), t.text);
        assert_eq!(
            resolve_named(NamedColor::DimForeground, false, t),
            egui::Color32::TRANSPARENT
        );
    }

    #[test]
    fn unchanged_terminal_reuses_its_mesh() {
        let ctx = egui::Context::default();
        let session = session_showing("hello");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        let copies = snapshot.lock().copies;
        let second = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(
            Arc::ptr_eq(&first, &second),
            "the kept mesh is painted again"
        );
        assert_eq!(snapshot.lock().copies, copies, "cells not copied again");
    }

    #[test]
    fn new_output_rebuilds_the_mesh() {
        let ctx = egui::Context::default();
        let session = session_showing("hello");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        feed(&session, " world");
        let second = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(shown_text(&snapshot).contains("hello world"));
    }

    #[test]
    fn scrolling_recopies_the_cells() {
        let ctx = egui::Context::default();
        let lines: String = (0..100).map(|i| format!("line {i}\r\n")).collect();
        let session = session_showing(&lines);
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        let copies = snapshot.lock().copies;
        // Scrolling the history bumps no generation: nothing new was output.
        session
            .write()
            .term
            .scroll_display(alacritty_terminal::grid::Scroll::Delta(5));
        let second = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(!Arc::ptr_eq(&first, &second));
        let snap = snapshot.lock();
        assert_eq!(snap.copies, copies + 1);
        assert_eq!(snap.display_offset, 5);
    }

    /// The theme is process-wide (`theme::set_theme`) and tests run in
    /// parallel, so this checks the key rather than switching themes.
    #[test]
    fn a_theme_change_recopies_the_cells() {
        let key = |theme| super::super::term_mesh::ContentKey {
            generation: 7,
            display_offset: 0,
            rows: 24,
            cols: 80,
            theme,
        };
        assert_ne!(
            key(theme::ThemeId::CatppuccinMocha),
            key(theme::ThemeId::Dracula)
        );
        assert_eq!(key(theme::ThemeId::Nord), key(theme::ThemeId::Nord));
    }

    #[test]
    fn a_moved_terminal_rebuilds_the_mesh() {
        let ctx = egui::Context::default();
        let session = session_showing("hello");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        let copies = snapshot.lock().copies;
        let moved = PANE.translate(vec2(30.0, 0.0));
        let second = only(frame(&ctx, &session, &snapshot, moved));
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(snapshot.lock().copies, copies, "same cells, new places");
        assert!(second.vertices[0].pos.x > first.vertices[0].pos.x);
    }

    /// Changing pixels per point (another monitor) moves every glyph.
    #[test]
    fn a_scale_change_rebuilds_the_mesh() {
        let ctx = egui::Context::default();
        let session = session_showing("hello");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        ctx.set_pixels_per_point(2.0);
        let second = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(!Arc::ptr_eq(&first, &second));
    }

    /// egui clears its font atlas once it is 80 % full: the kept mesh would
    /// point at glyphs that are gone. Fill it with large text, drawing the
    /// terminal each frame, until the terminal's mesh is rebuilt.
    #[test]
    fn an_atlas_reset_rebuilds_the_mesh() {
        const MAX_FRAMES: usize = 200;
        const BIG_TEXT: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
        let ctx = egui::Context::default();
        let session = session_showing("hello");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        let copies = snapshot.lock().copies;
        let ppp = ctx.pixels_per_point();
        let rebuilt = (0..MAX_FRAMES).any(|i| {
            let input = egui::RawInput {
                screen_rect: Some(SCREEN),
                ..Default::default()
            };
            let _ = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                let size = 100.0 + i as f32;
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        BIG_TEXT.into(),
                        FontId::proportional(size),
                        egui::Color32::WHITE,
                    )
                });
            });
            let mesh = only(frame(&ctx, &session, &snapshot, PANE));
            !Arc::ptr_eq(&first, &mesh)
        });
        assert!(rebuilt, "no rebuild after the atlas filled up");
        assert_eq!(ctx.pixels_per_point(), ppp, "only the atlas changed");
        assert_eq!(snapshot.lock().copies, copies, "same cells");
    }

    /// Text laid out after a terminal drew can make egui's font atlas
    /// taller later in the same frame. The terminal's mesh was built for the
    /// old height, so its glyphs would sample the wrong rows that frame: it
    /// must come out as a mesh built for the final height would.
    #[test]
    fn atlas_growth_later_in_the_frame_keeps_the_glyphs_right() {
        const MAX_SIZES: usize = 400;
        const GROW_TEXT: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let ctx = egui::Context::default();
        let session = session_showing("hello \x1b[1mbold\x1b[0m");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let _ = frame(&ctx, &session, &snapshot, PANE);
        let atlas_size = || ctx.fonts(|f| f.font_image_size());
        let mut grew = false;
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        };
        let output = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(PANE), |ui| {
                TerminalView::new(Arc::clone(&session), &snapshot).show(
                    ui,
                    true,
                    1.0,
                    None,
                    theme::FONT_TERM,
                    CursorStyle::Block,
                );
            });
            let before = atlas_size();
            for i in 0..MAX_SIZES {
                let font = FontId::proportional(40.0 + i as f32);
                ui.fonts_mut(|f| f.layout_no_wrap(GROW_TEXT.into(), font, egui::Color32::WHITE));
                if atlas_size() != before {
                    grew = true;
                    break;
                }
            }
        });
        assert!(grew, "the atlas grew after the terminal drew");
        let painted: Vec<Arc<egui::Mesh>> = output
            .shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect();
        let painted = only(painted);
        // Next frame nothing grows: the mesh is rebuilt for the final size.
        let rebuilt = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(!Arc::ptr_eq(&painted, &rebuilt));
        assert_eq!(painted.vertices.len(), rebuilt.vertices.len());
        for (a, b) in painted.vertices.iter().zip(&rebuilt.vertices) {
            assert_eq!(a.pos, b.pos);
            assert!((a.uv - b.uv).length() < 1e-6, "{:?} vs {:?}", a.uv, b.uv);
        }
    }

    #[test]
    fn busy_lock_paints_the_kept_mesh() {
        let ctx = egui::Context::default();
        let session = session_showing("Q");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let first = only(frame(&ctx, &session, &snapshot, PANE));
        let _writer = session.write();
        let second = only(frame(&ctx, &session, &snapshot, PANE));
        assert!(Arc::ptr_eq(&first, &second), "painted from the snapshot");
    }

    #[test]
    fn busy_lock_before_first_draw_paints_background_only() {
        let session = session_showing("Q");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let _writer = session.write();
        assert!(draw(&session, &snapshot).is_empty());
    }

    #[test]
    fn cell_shapes_draw_every_glyph() {
        let red = egui::Color32::from_rgb(200, 0, 0);
        let cell = |ch, bg, bold| CellInfo {
            ch,
            fg: egui::Color32::WHITE,
            bg,
            bold,
            ..CellInfo::EMPTY
        };
        let cells = [
            cell('Q', red, false),
            cell('B', egui::Color32::TRANSPARENT, true),
            cell('e', egui::Color32::TRANSPARENT, false),
        ];
        // A variation selector, which no font here has a glyph for.
        let no_glyph = char::from_u32(0xE0100).expect("a character");
        let marked = [(2, ["e\u{301}", &no_glyph.to_string()].concat())];
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        let _ = crate::egui_test_frames::run_ui(&ctx, egui::RawInput::default(), |ui| {
            shapes = super::super::term_mesh::cell_shapes(
                ui,
                &super::super::term_mesh::Cells {
                    cells: &cells,
                    marked: &marked,
                    cols: 3,
                },
                1,
                pos2(0.0, 0.0),
                vec2(8.0, 16.0),
                &FontId::monospace(theme::FONT_TERM),
            );
        });
        let texts: Vec<String> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            ["Q", "B", "B", "e\u{301}"],
            "bold is drawn twice, an accent with its letter"
        );
        let rects = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(_)))
            .count();
        assert_eq!(rects, 1, "one background run, for the coloured cell");
    }

    #[test]
    fn a_letter_keeps_its_accent_and_the_caret_is_known_when_hidden() {
        let session = session_showing("e\u{301}x\x1b[?25l");
        let snapshot = Mutex::new(TerminalSnapshot::default());
        draw(&session, &snapshot);
        let snap = snapshot.lock();
        assert_eq!(snap.marked, [(0, "e\u{301}".to_owned())]);
        assert_eq!(snap.cells[1].ch, 'x');
        assert!(!snap.cursor_shown);
        assert_eq!(snap.caret, Some((2, 0)));
    }

    #[test]
    fn the_caret_is_where_its_cell_is() {
        let mut geo = make_geo();
        assert_eq!(geo.caret_rect(), None);
        geo.caret = Some((3, 2));
        let caret = geo.caret_rect().expect("in view");
        assert_eq!(caret.min, pos2(130.0, 90.0));
        assert_eq!(caret.size(), vec2(10.0, 20.0));
    }

    #[test]
    fn a_drawn_terminal_says_where_its_cursor_is() {
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let session = session_showing("write: ");
        let (_, place) = frame_and_place(&egui::Context::default(), &session, &snapshot, PANE);
        assert_eq!(place.caret, Some((7, 0)));
    }

    // ── TerminalGeometry::to_cell ──────────────────────────────────────────

    fn make_geo() -> TerminalGeometry {
        TerminalGeometry {
            rect: Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 480.0)),
            cell_w: 10.0,
            cell_h: 20.0,
            scrollbar_drag_offset: None,
            scrollbar_hovered: false,
            session_id: None,
            caret: None,
        }
    }

    #[test]
    fn test_grid_size_excludes_all_paddings() {
        // 800 wide, 480 tall, 10x20 cells. The grid must subtract left+right and
        // top+bottom pads so it never exceeds the drawn area (the reported bug
        // was the resizer omitting right/bottom pads → clipped content).
        let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 480.0));
        let (cols, rows) = grid_size_for_rect(outer, 10.0, 20.0);
        // (800 - 4 - 8)/10 = 78.8 → 78 ; (480 - 2 - 2)/20 = 23.8 → 23
        assert_eq!(cols, 78);
        assert_eq!(rows, 23);
    }

    #[test]
    fn test_grid_size_matches_renderer_rect() {
        // The helper on the outer rect must equal what the renderer computes
        // from its padded inner rect — same source of truth, no drift.
        let outer = Rect::from_min_size(pos2(37.0, 91.0), vec2(1000.0, 600.0));
        let (cell_w, cell_h) = (8.5_f32, 17.0_f32);
        let (cols, rows) = grid_size_for_rect(outer, cell_w, cell_h);
        let inner_w = outer.width() - theme::TERM_PAD_LEFT - theme::TERM_PAD_RIGHT;
        let inner_h = outer.height() - theme::TERM_PAD_TOP - theme::TERM_PAD_BOTTOM;
        assert_eq!(cols, (inner_w / cell_w) as usize);
        assert_eq!(rows, (inner_h / cell_h) as usize);
    }

    #[test]
    fn test_grid_size_degenerate_rect() {
        // Rect smaller than the paddings → zero grid, no underflow/panic.
        let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(3.0, 1.0));
        assert_eq!(grid_size_for_rect(outer, 10.0, 20.0), (0, 0));
        // Zero cell size must not divide-by-zero.
        let outer = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 480.0));
        assert_eq!(grid_size_for_rect(outer, 0.0, 0.0), (0, 0));
    }

    #[test]
    fn test_to_cell_center() {
        let geo = make_geo();
        // Point at (150, 90) → col = (150-100)/10 = 5, row = (90-50)/20 = 2
        let result = geo.to_cell(pos2(150.0, 90.0));
        assert_eq!(result, Some((5, 2)));
    }

    #[test]
    fn test_to_cell_top_left_corner() {
        let geo = make_geo();
        // Exact top-left of the rect → col 0, row 0
        let result = geo.to_cell(pos2(100.0, 50.0));
        assert_eq!(result, Some((0, 0)));
    }

    #[test]
    fn test_to_cell_outside_returns_none() {
        let geo = make_geo();
        // Point before the rect
        assert_eq!(geo.to_cell(pos2(99.0, 50.0)), None);
        // Point below the rect
        assert_eq!(geo.to_cell(pos2(100.0, 531.0)), None);
        // Point to the right of the rect
        assert_eq!(geo.to_cell(pos2(901.0, 50.0)), None);
    }

    #[test]
    fn nearest_cell_takes_the_edge_cell_past_each_edge() {
        let geo = make_geo();
        // Rect 100..900 × 50..530, cells 10 × 20: 80 columns, 24 rows.
        assert_eq!(geo.nearest_cell(pos2(150.0, 90.0)), Some((5, 2)), "inside");
        assert_eq!(geo.nearest_cell(pos2(150.0, -400.0)), Some((5, 0)), "above");
        assert_eq!(
            geo.nearest_cell(pos2(150.0, 9000.0)),
            Some((5, 23)),
            "below"
        );
        assert_eq!(geo.nearest_cell(pos2(0.0, 90.0)), Some((0, 2)), "left");
        assert_eq!(geo.nearest_cell(pos2(5000.0, 90.0)), Some((79, 2)), "right");
        assert_eq!(geo.nearest_cell(pos2(f32::NAN, 90.0)), None);
    }

    #[test]
    fn nearest_cell_never_panics_on_a_tiny_rect() {
        let geo = TerminalGeometry {
            rect: Rect::from_min_size(pos2(10.0, 10.0), vec2(0.5, 0.5)),
            ..make_geo()
        };
        assert_eq!(geo.nearest_cell(pos2(500.0, 500.0)), Some((0, 0)));
    }

    // ── ansi_indexed ───────────────────────────────────────────────────────

    #[test]
    fn test_ansi_indexed_standard_colors() {
        let t = theme::active();
        for i in 0..=15u8 {
            let (r, g, b) = ansi_indexed(i, t);
            let expected = t.ansi[i as usize];
            let [er, eg, eb, _] = expected.to_array();
            assert_eq!((r, g, b), (er, eg, eb), "mismatch at ANSI index {i}");
        }
    }

    #[test]
    fn test_ansi_indexed_216_cube() {
        let t = theme::active();
        // Index 16 → first cube entry → (0,0,0)
        assert_eq!(ansi_indexed(16, t), (0, 0, 0));
        // Index 231 → last cube entry → (255,255,255)
        assert_eq!(ansi_indexed(231, t), (255, 255, 255));
        // Index 52 → n=36 → r=CUBE_STEPS[1]=95, g=0, b=0
        assert_eq!(ansi_indexed(52, t), (95, 0, 0));
        // Index 21 → n=5 → r=0, g=0, b=CUBE_STEPS[5]=255
        assert_eq!(ansi_indexed(21, t), (0, 0, 255));
        // Index 196 → n=180 → r=CUBE_STEPS[5]=255, g=0, b=0
        assert_eq!(ansi_indexed(196, t), (255, 0, 0));
    }

    #[test]
    fn test_ansi_indexed_grayscale() {
        let t = theme::active();
        // Index 232 → v = 8 + 0*10 = 8
        assert_eq!(ansi_indexed(232, t), (8, 8, 8));
        // Index 255 → v = 8 + 23*10 = 238
        assert_eq!(ansi_indexed(255, t), (238, 238, 238));
        // Index 243 → v = 8 + 11*10 = 118
        assert_eq!(ansi_indexed(243, t), (118, 118, 118));
    }

    #[test]
    fn a_pane_too_small_for_one_cell_draws_nothing() {
        let ctx = egui::Context::default();
        let session = Arc::new(RwLock::new(Session::new_for_test(1, 80, 24)));
        let snapshot = Mutex::new(TerminalSnapshot::default());
        let sliver = Rect::from_min_max(pos2(0.0, 0.0), pos2(2.0, 2.0));
        assert!(frame(&ctx, &session, &snapshot, sliver).is_empty());
    }
}

/// Frame cost with full screens of coloured text, unchanged and with one
/// new line per frame. Run on demand, in release:
/// `cargo test --release frame_cost -- --ignored --nocapture`
#[cfg(test)]
mod frame_cost {
    use super::*;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
    use egui::{pos2, vec2};
    use std::time::Instant;

    const WARMUP: usize = 20;
    const FRAMES: usize = 200;
    /// (columns, rows, panes side by side, pixels per point)
    const LAYOUTS: [(u16, u16, usize, f32); 3] =
        [(200, 50, 1, 2.0), (240, 65, 2, 2.0), (120, 65, 4, 1.0)];
    /// Printable ASCII starts here; this many characters follow.
    const FIRST_PRINTABLE: u8 = 33;
    const PRINTABLE: u32 = 94;
    /// Every this many characters is a space.
    const SPACE_EVERY: u32 = 6;

    fn line(row: u32, cols: u16) -> String {
        let mut line = format!("\x1b[3{}m", row % 8);
        for c in 0..cols as u32 {
            let n = (row * 31 + c * 7) % PRINTABLE;
            line.push(if n.is_multiple_of(SPACE_EVERY) {
                ' '
            } else {
                (FIRST_PRINTABLE + n as u8) as char
            });
        }
        line + "\r\n"
    }

    fn feed(session: &Arc<RwLock<Session>>, text: &str) {
        let mut s = session.write();
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut s.term, text.as_bytes());
        s.mark_content_changed();
    }

    fn median_p95(mut v: Vec<f64>) -> (f64, f64) {
        v.sort_by(|a, b| a.total_cmp(b));
        (v[v.len() / 2], v[v.len() * 95 / 100])
    }

    /// Milliseconds per frame (UI pass + tessellation), `output` = one new
    /// line in every pane before each frame.
    fn measure(cols: u16, rows: u16, panes: usize, ppp: f32, output: bool) -> (f64, f64) {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(ppp);
        let sessions: Vec<_> = (0..panes)
            .map(|_| {
                let s = Arc::new(RwLock::new(Session::new_for_test(1, cols, rows)));
                let text: String = (0..rows as u32 * 2).map(|r| line(r, cols)).collect();
                feed(&s, &text);
                s
            })
            .collect();
        let snapshots: Vec<_> = (0..panes)
            .map(|_| Mutex::new(TerminalSnapshot::default()))
            .collect();
        let (w, h) = (cols as f32 * 8.5 + 20.0, rows as f32 * 17.0 + 10.0);
        let mut times = Vec::with_capacity(FRAMES);
        for i in 0..WARMUP + FRAMES {
            if output {
                for s in &sessions {
                    feed(s, &line(i as u32, cols));
                }
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    pos2(0.0, 0.0),
                    vec2(w * panes as f32, h),
                )),
                ..Default::default()
            };
            let start = Instant::now();
            let out = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                for (k, (s, snap)) in sessions.iter().zip(&snapshots).enumerate() {
                    let r = Rect::from_min_size(pos2(k as f32 * w, 0.0), vec2(w, h));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(k), |ui| {
                        TerminalView::new(Arc::clone(s), snap).show(
                            ui,
                            true,
                            1.0,
                            None,
                            theme::FONT_TERM,
                            CursorStyle::Block,
                        );
                    });
                }
            });
            std::hint::black_box(ctx.tessellate(out.shapes, ppp));
            if i >= WARMUP {
                times.push(start.elapsed().as_secs_f64() * 1e3);
            }
        }
        median_p95(times)
    }

    #[test]
    #[ignore = "benchmark: run on demand in release"]
    fn frame_cost() {
        println!("layout                 unchanged (median / p95)   one new line per frame");
        for (cols, rows, panes, ppp) in LAYOUTS {
            let (still, still_p95) = measure(cols, rows, panes, ppp, false);
            let (busy, busy_p95) = measure(cols, rows, panes, ppp, true);
            println!(
                "{panes}x({cols}x{rows}) @{ppp}x      {still:6.2} / {still_p95:6.2} ms          {busy:6.2} / {busy_p95:6.2} ms"
            );
            assert!(
                still < busy,
                "an unchanged frame costs less than a changed one"
            );
        }
    }
}
