//! A terminal's cells as one kept mesh: built when what it shows changes,
//! painted again as is on every other frame.
//!
//! Laying out and tessellating one text shape per character cost 3–8 ms a
//! frame for a full screen (more with splits), paid even when only the mouse
//! moved. The mesh holds backgrounds, glyphs, underlines and strike-throughs;
//! the cursor, the selection and the scrollbar are drawn over it each frame.
//!
//! Two keys decide what is redone:
//! - [`ContentKey`]: when equal, the cells copied from the session are still
//!   right, so they are not copied (or the lock held) again.
//! - [`PaintKey`]: when [`PaintKey::same`], the mesh built from those cells
//!   is still right: same cells, same place, size and scale, same font atlas.

use super::terminal_pass::CellInfo;
use crate::theme::ThemeId;
use egui::epaint::{Galley, Mesh, Tessellator};
use egui::{FontId, Pos2, Shape, Vec2};
use std::sync::Arc;

/// What the copied cells depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContentKey {
    /// `Session::content_generation`: bumped on every grid change.
    pub(super) generation: u64,
    /// Scrolling the history changes what is shown without new output.
    pub(super) display_offset: usize,
    pub(super) rows: usize,
    pub(super) cols: usize,
    /// Colours are resolved for the theme when copied.
    pub(super) theme: ThemeId,
}

/// The state of egui's font atlas, which a mesh's glyphs point into.
///
/// egui clears the atlas (when it is 80 % full, or when text options such as
/// the pixels per point change) together with its galley caches. A probe laid
/// out every frame therefore comes back as the same `Arc` until exactly that
/// happens. Holding the `Arc` keeps its address from being reused.
#[derive(Clone, Debug)]
pub(super) struct AtlasStamp {
    probe: Arc<Galley>,
    image_size: [usize; 2],
}

/// Laid out every frame, so the galley cache keeps it until a reset.
const ATLAS_PROBE: &str = "M";

impl AtlasStamp {
    pub(super) fn now(ui: &egui::Ui) -> Self {
        let font = FontId::monospace(crate::theme::FONT_TERM);
        ui.fonts_mut(|f| Self {
            probe: f.layout_no_wrap(ATLAS_PROBE.to_owned(), font, egui::Color32::WHITE),
            image_size: f.font_image_size(),
        })
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.probe, &other.probe) && self.image_size == other.image_size
    }
}

/// Everything a kept mesh depends on.
#[derive(Clone, Debug)]
pub(super) struct PaintKey {
    /// Which copy of the cells it was built from (`TerminalSnapshot::copies`).
    pub(super) copies: u64,
    pub(super) origin: Pos2,
    pub(super) cell: Vec2,
    pub(super) font_size: f32,
    pub(super) pixels_per_point: f32,
    pub(super) atlas: AtlasStamp,
}

impl PaintKey {
    pub(super) fn same(&self, other: &Self) -> bool {
        self.copies == other.copies
            && self.origin == other.origin
            && self.cell == other.cell
            && self.font_size == other.font_size
            && self.pixels_per_point == other.pixels_per_point
            && self.atlas.same(&other.atlas)
    }
}

/// A line under text, this far above the cell's bottom.
const UNDERLINE_INSET: f32 = 1.5;
/// Underline and strike-through thickness.
const LINE_STROKE: f32 = 1.0;
/// Bold text is drawn twice, the second time this far to the right.
const BOLD_OFFSET: f32 = 1.0;

/// The shapes for `rows` × `cols` cells with the top-left cell at `origin`:
/// background runs, then each glyph at its exact grid position (no
/// cumulative advance drift), then underline and strike-through runs.
pub(super) fn cell_shapes(
    ui: &egui::Ui,
    cells: &[CellInfo],
    cols: usize,
    rows: usize,
    origin: Pos2,
    cell: Vec2,
    font: &FontId,
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let x_at = |col: usize| origin.x + col as f32 * cell.x;
    ui.fonts_mut(|fonts| {
        for row in 0..rows {
            let row_off = row * cols;
            if row_off >= cells.len() {
                break;
            }
            let row_cells = &cells[row_off..(row_off + cols).min(cells.len())];
            let y = origin.y + row as f32 * cell.y;

            // Background runs.
            let mut run_start = 0usize;
            let mut run_color = egui::Color32::TRANSPARENT;
            for col in 0..=row_cells.len() {
                let bg = row_cells
                    .get(col)
                    .map_or(egui::Color32::TRANSPARENT, |c| c.bg);
                if bg != run_color {
                    if run_color != egui::Color32::TRANSPARENT && run_start < col {
                        shapes.push(Shape::rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(x_at(run_start), y),
                                egui::pos2(x_at(col), y + cell.y),
                            ),
                            0.0,
                            run_color,
                        ));
                    }
                    run_start = col;
                    run_color = bg;
                }
            }

            // Glyphs.
            for (col, c) in row_cells.iter().enumerate() {
                if c.ch == ' ' {
                    continue;
                }
                let galley = fonts.layout_no_wrap(c.ch.to_string(), font.clone(), c.fg);
                let x = x_at(col);
                if c.wide {
                    let x = x + (2.0 * cell.x - galley.size().x) * 0.5;
                    shapes.push(Shape::galley(
                        egui::pos2(x, y),
                        galley,
                        egui::Color32::TRANSPARENT,
                    ));
                } else {
                    if c.bold {
                        shapes.push(Shape::galley(egui::pos2(x, y), Arc::clone(&galley), c.fg));
                        shapes.push(Shape::galley(egui::pos2(x + BOLD_OFFSET, y), galley, c.fg));
                    } else {
                        shapes.push(Shape::galley(egui::pos2(x, y), galley, c.fg));
                    }
                }
            }

            // Underline, then strike-through runs.
            let line_runs = |shapes: &mut Vec<Shape>, on: fn(&CellInfo) -> bool, line_y: f32| {
                let mut start: Option<(usize, egui::Color32)> = None;
                for col in 0..=row_cells.len() {
                    let (is_on, fg) = row_cells
                        .get(col)
                        .map_or((false, egui::Color32::TRANSPARENT), |c| (on(c), c.fg));
                    match start {
                        Some((from, color)) if !is_on || fg != color => {
                            shapes.push(Shape::line_segment(
                                [
                                    egui::pos2(x_at(from), line_y),
                                    egui::pos2(x_at(col), line_y),
                                ],
                                egui::Stroke::new(LINE_STROKE, color),
                            ));
                            start = is_on.then_some((col, fg));
                        }
                        None if is_on => start = Some((col, fg)),
                        _ => {}
                    }
                }
            };
            line_runs(&mut shapes, |c| c.underline, y + cell.y - UNDERLINE_INSET);
            line_runs(&mut shapes, |c| c.strike, y + cell.y * 0.5);
        }
    });
    shapes
}

/// `shapes` as one mesh, tessellated as egui would at the end of the frame.
pub(super) fn tessellate(ctx: &egui::Context, shapes: Vec<Shape>, pixels_per_point: f32) -> Mesh {
    let options = ctx.tessellation_options(|o| *o);
    let font_image_size = ctx.fonts(|f| f.font_image_size());
    // Prepared discs only speed up small circles; there are none here.
    let mut tessellator = Tessellator::new(pixels_per_point, options, font_image_size, Vec::new());
    let mut mesh = Mesh::default();
    for shape in shapes {
        tessellator.tessellate_shape(shape, &mut mesh);
    }
    mesh
}
