//! What a window shows, in words: one line per thing drawn, in the order it
//! is painted, with its place, text, style and colour. It is made from the
//! shapes egui gives to a graphics card, not from pixels: which font a letter
//! comes from does not show, only how much room it takes.
//!
//! Left out: what is fully transparent, and what is cut off entirely. What
//! can't be put into words (an image, painting by the graphics card) is an
//! error, never a guess.

use egui::emath::TSTransform;
use egui::epaint::{ClippedShape, ColorMode, Galley, PathStroke, RectShape, TextShape, Vertex};
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use super::terminal_drawing::{self, Characters, Tint};

/// A piece of text on screen: one line in one colour.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DrawnText {
    pub(super) text: String,
    pub(super) rect: Rect,
}

#[derive(Default)]
pub(super) struct Picture {
    pub(super) lines: Vec<String>,
    pub(super) texts: Vec<DrawnText>,
}

impl Picture {
    /// `shapes` as drawn into one window. `characters` are what the glyphs
    /// of the terminals' meshes stand for.
    pub(super) fn of(shapes: &[ClippedShape], characters: &Characters) -> Picture {
        let mut picture = Picture::default();
        let mut clip = None;
        for clipped in shapes {
            let mut part = Part {
                clip: clipped.clip_rect,
                characters,
                lines: Vec::new(),
                texts: Vec::new(),
            };
            let transform = clipped.transform_after_tessellation;
            if transform == TSTransform::IDENTITY {
                part.add(&clipped.shape);
            } else {
                // A popup still growing into place.
                let mut shape = clipped.shape.clone();
                shape.transform(transform);
                part.add(&shape);
            }
            if part.lines.is_empty() {
                continue;
            }
            if clip != Some(clipped.clip_rect) {
                clip = Some(clipped.clip_rect);
                let within = area(clipped.clip_rect);
                picture.lines.push(format!("within {within}"));
            }
            picture
                .lines
                .extend(part.lines.into_iter().map(|line| format!("  {line}")));
            picture.texts.append(&mut part.texts);
        }
        picture
    }
}

/// One shape's lines.
struct Part<'a> {
    clip: Rect,
    characters: &'a Characters,
    lines: Vec<String>,
    texts: Vec<DrawnText>,
}

impl Part<'_> {
    fn add(&mut self, shape: &Shape) {
        if let Shape::Vec(shapes) = shape {
            shapes.iter().for_each(|shape| self.add(shape));
            return;
        }
        if !self.clip.intersects(shape.visual_bounding_rect()) {
            return;
        }
        let line = match shape {
            Shape::Noop | Shape::Vec(_) => None,
            Shape::Rect(rect) => rect_line(rect),
            Shape::Text(text) => {
                self.add_text(text);
                None
            }
            Shape::Mesh(mesh) => {
                let clip = self.clip;
                let drawn = terminal_drawing::read(mesh, self.characters, &Tint::default());
                for part in drawn.iter().filter(|part| clip.intersects(part.rect)) {
                    self.lines.push(part.line());
                    self.texts.extend(part.text());
                }
                None
            }
            Shape::LineSegment { points, stroke } => line_stroke(stroke)
                .map(|s| format!("line {} to {}{s}", at(points[0]), at(points[1]))),
            Shape::Path(path) => {
                let points: Vec<String> = path.points.iter().map(|p| at(*p)).collect();
                let kind = if path.closed { "outline" } else { "path" };
                with_paint(
                    format!("{kind} {}", points.join(" ")),
                    path.fill,
                    path_stroke(&path.stroke),
                )
            }
            Shape::Circle(circle) => with_paint(
                format!("circle {} r{}", at(circle.center), number(circle.radius)),
                circle.fill,
                line_stroke(&circle.stroke),
            ),
            // The app draws none of these today. What egui says of them is
            // every number it draws them from.
            Shape::Ellipse(_)
            | Shape::Band(_)
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_) => Some(format!("{shape:?}")),
            Shape::Callback(_) => {
                panic!("the graphics card's own painting can't be recorded")
            }
        };
        self.lines.extend(line);
    }

    fn add_text(&mut self, shape: &TextShape) {
        let tint = Tint {
            placeholder: shape.fallback_color,
            opacity: shape.opacity_factor,
            moved: shape.pos.to_vec2(),
        };
        let turned = if shape.angle == 0.0 {
            String::new()
        } else {
            format!(" turned {}", number(shape.angle))
        };
        let galley: &Galley = &shape.galley;
        for row in &galley.rows {
            let tint = tint.moved_by(row.pos.to_vec2());
            let mesh = &row.visuals.mesh;
            let glyphs = &row.visuals.glyph_vertex_range;
            // Selections and highlights lie behind the text, underlines and
            // strike-throughs over it.
            let (behind, over) =
                terminal_drawing::read_around(mesh, glyphs, self.characters, &tint);
            self.lines.extend(behind.iter().map(|part| part.line()));

            let mut run: Option<Run> = None;
            for glyph in &row.glyphs {
                let vertices = mesh.vertices.get(glyph.first_vertex as usize..);
                let own = vertices.and_then(|v| v.first());
                let own = own.map_or(Color32::PLACEHOLDER, |v| v.color);
                // Where a letter of this font stands, whatever its shape.
                let left_top = tint.moved + glyph.pos.to_vec2();
                let rect = Rect::from_min_size(
                    Pos2::new(left_top.x, left_top.y - glyph.font_ascent),
                    Vec2::new(glyph.advance_width, glyph.font_height),
                );
                let style = Style {
                    color: tint.apply(shape.override_text_color.unwrap_or(own)),
                    top: rect.top(),
                    height: glyph.font_height,
                    italic: vertices.is_some_and(is_slanted),
                };
                // Blanks have no colour of their own.
                let blank = glyph.uv_rect.is_nothing();
                match &mut run {
                    Some(run) if blank || run.style == style => {
                        run.text.text.push(glyph.chr);
                        run.text.rect.max.x = run.text.rect.max.x.max(rect.max.x);
                    }
                    _ if blank => {}
                    _ => {
                        self.finish(run.take(), &turned);
                        let text = glyph.chr.to_string();
                        run = Some(Run {
                            text: DrawnText { text, rect },
                            style,
                        });
                    }
                }
            }
            self.finish(run, &turned);
            self.lines.extend(over.iter().map(|part| part.line()));
        }
        if let Some(underline) = line_stroke(&shape.underline) {
            self.lines.push(format!("underlined{underline}"));
        }
    }

    fn finish(&mut self, run: Option<Run>, turned: &str) {
        let Some(Run { text, style }) = run else {
            return;
        };
        if style.color == Color32::TRANSPARENT || !self.clip.intersects(text.rect) {
            return;
        }
        let line = text_line(text.rect, &text.text, style.color);
        let italic = if style.italic { " italic" } else { "" };
        self.lines.push(format!("{line}{italic}{turned}"));
        self.texts.push(text);
    }
}

/// Letters of one line that look alike.
struct Run {
    text: DrawnText,
    style: Style,
}

#[derive(PartialEq)]
struct Style {
    color: Color32,
    top: f32,
    height: f32,
    italic: bool,
}

/// Whether the glyph whose corners come first in `vertices` leans to the
/// right: egui moves its upper corners (left, right, then the lower ones).
fn is_slanted(vertices: &[Vertex]) -> bool {
    matches!(vertices, [top, _, bottom, ..] if top.pos.x != bottom.pos.x)
}

pub(super) fn text_line(rect: Rect, text: &str, color: Color32) -> String {
    format!("text {} {text:?} {}", area(rect), hex(color))
}

fn rect_line(shape: &RectShape) -> Option<String> {
    // Every field by name: one more in a later egui must be dealt with here.
    let &RectShape {
        rect,
        corner_radius,
        fill,
        stroke,
        stroke_kind,
        round_to_pixels,
        blur_width,
        ref brush,
        angle,
    } = shape;
    let mut line = format!("box {}", area(rect));
    // A picture egui made itself (a gradient of its colour picker; the app
    // loads none): that it is one and where, not what is in it.
    if let Some(brush) = brush {
        let egui_made = matches!(brush.fill_texture_id, egui::TextureId::Managed(_));
        assert!(egui_made, "a box with an image can't be recorded");
        line += " picture";
    }
    if corner_radius != CornerRadius::ZERO {
        let CornerRadius { nw, ne, sw, se } = corner_radius;
        if [ne, sw, se] == [nw; 3] {
            line += &format!(" r{nw}");
        } else {
            line += &format!(" r{nw},{ne},{se},{sw}");
        }
    }
    if let Some(on) = round_to_pixels {
        line += if on { " on pixels" } else { " between pixels" };
    }
    if blur_width > 0.0 {
        line += &format!(" blur {}", number(blur_width));
    }
    if angle != 0.0 {
        line += &format!(" turned {}", number(angle));
    }
    with_paint(
        line,
        fill,
        line_stroke(&stroke).map(|s| s + side(stroke_kind)),
    )
}

/// `line` with how it is painted; `None` when that shows nothing.
fn with_paint(line: String, fill: Color32, stroke: Option<String>) -> Option<String> {
    let filled = (fill != Color32::TRANSPARENT).then(|| format!(" {}", hex(fill)));
    if filled.is_none() && stroke.is_none() {
        return None;
    }
    let stroke = stroke.map(|s| format!(" edge{s}"));
    Some(line + &filled.unwrap_or_default() + &stroke.unwrap_or_default())
}

/// ` <colour> <width>`, or nothing for a stroke that draws nothing.
fn line_stroke(stroke: &Stroke) -> Option<String> {
    let shows = stroke.width > 0.0 && stroke.color != Color32::TRANSPARENT;
    shows.then(|| format!(" {} {}", hex(stroke.color), number(stroke.width)))
}

fn path_stroke(stroke: &PathStroke) -> Option<String> {
    let color = match &stroke.color {
        ColorMode::Solid(color) => *color,
        ColorMode::UV(_) => panic!("a line of changing colour can't be recorded"),
    };
    let line = line_stroke(&Stroke::new(stroke.width, color))?;
    Some(line + side(stroke.kind))
}

fn side(kind: StrokeKind) -> &'static str {
    match kind {
        StrokeKind::Inside => " inside",
        StrokeKind::Middle => "",
        StrokeKind::Outside => " outside",
    }
}

// ── Numbers and colours ──────────────────────────────────────────────────────

/// To a hundredth, without trailing zeros.
pub(super) fn number(value: f32) -> String {
    const HUNDREDTHS: f64 = 100.0;
    let rounded = (f64::from(value) * HUNDREDTHS).round() / HUNDREDTHS;
    // `+ 0.0`: no "-0".
    format!("{}", rounded + 0.0)
}

pub(super) fn at(pos: Pos2) -> String {
    format!("{},{}", number(pos.x), number(pos.y))
}

/// `x,y w×h`; a side without an end is `∞`.
pub(super) fn area(rect: Rect) -> String {
    let side = |length: f32| {
        if length.is_finite() {
            number(length)
        } else {
            "∞".into()
        }
    };
    format!(
        "{} {}×{}",
        at(rect.min),
        side(rect.width()),
        side(rect.height())
    )
}

/// As painted: with an alpha the colour is multiplied by it (egui's own
/// form), and `aa` follows.
pub(super) fn hex(color: Color32) -> String {
    let [r, g, b, a] = color.to_array();
    if a == u8::MAX {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use egui::text::{LayoutJob, TextFormat};
    use egui::{pos2, vec2, Align, FontId};

    const WINDOW: Vec2 = vec2(400.0, 300.0);

    /// Draws a small screen: `text` in `color`, `right` points further
    /// right, over a box.
    fn screen(text: &str, color: Color32, right: f32) -> Vec<String> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
            ..Default::default()
        };
        let output = run_ui(&ctx, input, |ui| {
            let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 40.0));
            ui.painter().rect_filled(area, 4.0, Color32::DARK_BLUE);
            let font = egui::FontId::proportional(13.0);
            let place = pos2(20.0 + right, 20.0);
            ui.painter()
                .text(place, egui::Align2::LEFT_TOP, text, font, color);
        });
        Picture::of(&output.shapes, &Characters::default()).lines
    }

    #[test]
    fn a_box_with_a_picture_says_so() {
        let area = Rect::from_min_size(pos2(1.0, 2.0), vec2(3.0, 4.0));
        let plain = RectShape::filled(area, 0.0, Color32::WHITE);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let picture = plain.clone().with_texture(egui::TextureId::Managed(1), uv);
        assert_eq!(rect_line(&plain).as_deref(), Some("box 1,2 3×4 #ffffff"));
        assert_eq!(
            rect_line(&picture).as_deref(),
            Some("box 1,2 3×4 picture #ffffff")
        );
    }

    #[test]
    fn the_same_shapes_give_the_same_text() {
        let first = screen("Open Folder…", Color32::WHITE, 0.0);
        assert_eq!(first, screen("Open Folder…", Color32::WHITE, 0.0));
        assert!(
            first.iter().any(|l| l.contains("\"Open Folder…\" #ffffff")),
            "{first:#?}"
        );

        // And anything a person could see gives another one.
        assert_ne!(first, screen("Open Folders", Color32::WHITE, 0.0));
        let nearly_white = Color32::from_rgb(255, 255, 254);
        assert_ne!(first, screen("Open Folder…", nearly_white, 0.0));
        assert_ne!(first, screen("Open Folder…", Color32::WHITE, 1.0));
    }

    fn lines_of(shape: Shape) -> Vec<String> {
        let clip_rect = Rect::from_min_size(Pos2::ZERO, WINDOW);
        let shapes = [ClippedShape::new(clip_rect, shape)];
        Picture::of(&shapes, &Characters::default()).lines
    }

    #[test]
    fn what_can_not_be_seen_is_left_out() {
        let inside = Rect::from_min_size(pos2(5.0, 5.0), vec2(10.0, 10.0));
        let outside = inside.translate(vec2(500.0, 0.0));
        let red = Color32::RED;
        assert!(lines_of(Shape::rect_filled(inside, 0.0, Color32::TRANSPARENT)).is_empty());
        assert!(lines_of(Shape::rect_filled(outside, 0.0, red)).is_empty());
        assert_eq!(
            lines_of(Shape::rect_filled(inside, 3.0, red)),
            ["within 0,0 400×300", "  box 5,5 10×10 r3 #ff0000"]
        );
    }

    #[test]
    fn strokes_and_lines_say_where_and_how() {
        let edge = Stroke::new(1.5, Color32::from_rgba_premultiplied(16, 32, 48, 128));
        let rect = Rect::from_min_size(pos2(1.0, 2.0), vec2(3.0, 4.0));
        let boxed = Shape::rect_stroke(rect, 0.0, edge, StrokeKind::Inside);
        assert_eq!(
            lines_of(boxed)[1],
            "  box 1,2 3×4 edge #10203080 1.5 inside"
        );
        let line = Shape::line_segment([pos2(0.0, 1.0), pos2(9.126, 1.0)], edge);
        assert_eq!(lines_of(line)[1], "  line 0,1 to 9.13,1 #10203080 1.5");
    }

    /// "one two", the second word as `change` makes it.
    fn two_words(change: impl Fn(&mut TextFormat)) -> Vec<String> {
        let ctx = egui::Context::default();
        let output = run_ui(&ctx, egui::RawInput::default(), |ui| {
            let mut job = LayoutJob::default();
            let mut format = TextFormat::simple(FontId::proportional(20.0), Color32::WHITE);
            job.append("one ", 0.0, format.clone());
            format.font_id.size = 10.0;
            change(&mut format);
            job.append("two", 0.0, format);
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            ui.painter().galley(pos2(0.0, 0.0), galley, Color32::WHITE);
        });
        Picture::of(&output.shapes, &Characters::default()).lines
    }

    #[test]
    fn slanted_letters_are_told_apart() {
        let upright = two_words(|_| {});
        let slanted = two_words(|format| format.italics = true);
        assert!(
            upright.iter().all(|l| !l.contains("italic")),
            "{upright:#?}"
        );
        let with: Vec<_> = slanted.iter().filter(|l| l.contains("italic")).collect();
        assert!(
            matches!(with.as_slice(), [one] if one.contains("\"two\" #ffffff italic")),
            "{slanted:#?}"
        );
    }

    #[test]
    fn letters_stand_as_high_as_they_are_drawn() {
        let [top, middle, bottom] = [Align::TOP, Align::Center, Align::BOTTOM].map(|valign| {
            let lines = two_words(|format| format.valign = valign);
            lines.last().unwrap().clone()
        });
        assert_ne!(top, middle);
        assert_ne!(middle, bottom);
    }

    #[test]
    fn light_added_to_what_is_below_shows() {
        let inside = Rect::from_min_size(pos2(5.0, 5.0), vec2(10.0, 10.0));
        let light = Color32::from_rgb_additive(9, 0, 0);
        let lines = lines_of(Shape::rect_filled(inside, 0.0, light));
        assert_eq!(lines[1], "  box 5,5 10×10 #09000000");
    }

    #[test]
    #[should_panic(expected = "an image can't be recorded")]
    fn an_image_is_refused() {
        let inside = Rect::from_min_size(pos2(5.0, 5.0), vec2(10.0, 10.0));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let image = RectShape::filled(inside, 0.0, Color32::WHITE)
            .with_texture(egui::TextureId::User(1), whole);
        lines_of(Shape::Rect(image));
    }

    #[test]
    fn numbers_are_short_and_steady() {
        assert_eq!(number(12.0), "12");
        assert_eq!(number(12.004), "12");
        assert_eq!(number(12.016), "12.02");
        assert_eq!(number(-0.001), "0");
    }
}
