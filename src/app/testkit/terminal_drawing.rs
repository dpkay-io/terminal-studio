//! Reads a mesh back into text and boxes. The terminal paints all its cells
//! as one mesh of triangles (`renderer::term_mesh`), which says nothing to a
//! person, and holds texture coordinates that depend on which letter was
//! drawn first since the app started.

use std::collections::HashMap;
use std::ops::Range;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, FontId, Pos2, Rect, Vec2};

use super::drawing::{area, hex, text_line, DrawnText};

/// Shown for a glyph nobody asked for: the font has no such character, or it
/// is on no terminal's screen.
const UNKNOWN: char = '\u{FFFD}';

/// A glyph's corner and size in the font texture.
type Place = [u32; 4];

/// Which character is at each place of the font texture.
#[derive(Default)]
pub(super) struct Characters {
    atlas: Vec2,
    known: HashMap<Place, Character>,
    /// The width of a terminal's cell.
    advance: f32,
}

#[derive(Clone, Copy)]
struct Character {
    char: char,
    /// From the cell's corner to the glyph's.
    offset: Vec2,
    height: f32,
}

impl Characters {
    /// Finds `characters` as a terminal of this font size draws them, in the
    /// font texture as it is now. Only between frames.
    pub(super) fn find(ctx: &egui::Context, characters: &[char], font_size: f32) -> Characters {
        let font = FontId::monospace(font_size);
        ctx.fonts_mut(|fonts| {
            let mut known = HashMap::new();
            let mut advance = 0.0;
            // The last character there is, which no font has: its glyph is
            // what every missing one looks like.
            for &char in std::iter::once(&char::MAX).chain(characters) {
                let galley = fonts.layout_no_wrap(char.to_string(), font.clone(), Color32::WHITE);
                let Some(row) = galley.rows.first() else {
                    continue;
                };
                let Some(glyph) = row.glyphs.first() else {
                    continue;
                };
                if char == ' ' {
                    advance = glyph.advance_width;
                }
                if glyph.uv_rect.is_nothing() {
                    continue;
                }
                let [left, top] = glyph.uv_rect.min.map(u32::from);
                let [right, bottom] = glyph.uv_rect.max.map(u32::from);
                known
                    .entry([left, top, right, bottom])
                    .or_insert(Character {
                        char: if char == char::MAX { UNKNOWN } else { char },
                        offset: (row.pos + glyph.pos.to_vec2()).to_vec2() + glyph.uv_rect.offset,
                        height: glyph.font_height,
                    });
            }
            Characters {
                atlas: Vec2::ZERO,
                known,
                advance,
            }
        })
    }

    /// For a window drawn while the font texture had this size.
    pub(super) fn set_atlas(&mut self, [width, height]: [usize; 2]) {
        self.atlas = Vec2::new(width as f32, height as f32);
    }

    fn at(&self, uv: Rect) -> Option<Character> {
        let texel = |at: Pos2| {
            let x = (at.x * self.atlas.x).round() as u32;
            [x, (at.y * self.atlas.y).round() as u32]
        };
        let ([left, top], [right, bottom]) = (texel(uv.min), texel(uv.max));
        self.known.get(&[left, top, right, bottom]).copied()
    }
}

/// How a text's own mesh is painted.
#[derive(Clone, Copy)]
pub(super) struct Tint {
    pub(super) placeholder: Color32,
    pub(super) opacity: f32,
    pub(super) moved: Vec2,
}

impl Default for Tint {
    fn default() -> Self {
        Tint {
            placeholder: Color32::PLACEHOLDER,
            opacity: 1.0,
            moved: Vec2::ZERO,
        }
    }
}

impl Tint {
    pub(super) fn moved_by(&self, by: Vec2) -> Tint {
        let moved = self.moved + by;
        Tint { moved, ..*self }
    }

    pub(super) fn apply(&self, color: Color32) -> Color32 {
        let color = if color == Color32::PLACEHOLDER {
            self.placeholder
        } else {
            color
        };
        if self.opacity < 1.0 {
            color.gamma_multiply(self.opacity)
        } else {
            color
        }
    }
}

/// Something a mesh draws.
#[derive(Debug)]
pub(super) struct Part {
    pub(super) rect: Rect,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Fill(Color32),
    /// Several colours running into each other: the corners' colours.
    Blend(Vec<Color32>),
    Text {
        text: String,
        color: Color32,
        bold: bool,
        /// The last glyph's cell.
        last: Pos2,
    },
}

impl Part {
    pub(super) fn line(&self) -> String {
        match &self.kind {
            Kind::Fill(color) => format!("fill {} {}", area(self.rect), hex(*color)),
            Kind::Blend(colors) => {
                let colors: Vec<String> = colors.iter().map(|c| hex(*c)).collect();
                format!("blend {} {}", area(self.rect), colors.join(" "))
            }
            Kind::Text {
                text, color, bold, ..
            } => {
                let line = text_line(self.rect, text, *color);
                line + if *bold { " bold" } else { "" }
            }
        }
    }

    pub(super) fn text(&self) -> Option<DrawnText> {
        match &self.kind {
            Kind::Text { text, .. } => Some(DrawnText {
                text: text.clone(),
                rect: self.rect,
            }),
            _ => None,
        }
    }
}

/// Everything `mesh` draws, in order, letters joined into lines of text.
pub(super) fn read(mesh: &Mesh, characters: &Characters, tint: &Tint) -> Vec<Part> {
    let mut letters: Vec<Part> = Vec::new();
    for vertices in pieces(mesh) {
        let Some(part) = read_piece(&mesh.vertices[vertices], characters, tint) else {
            continue;
        };
        let again = letters
            .last_mut()
            .is_some_and(|last| make_bold(last, &part));
        if !again {
            letters.push(part);
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    for part in letters {
        let joined = parts
            .last_mut()
            .is_some_and(|last| join(last, &part, characters.advance));
        if !joined {
            parts.push(part);
        }
    }
    parts
}

/// What a line of text's own mesh draws before and after its glyphs.
pub(super) fn read_around(
    mesh: &Mesh,
    glyphs: &Range<usize>,
    characters: &Characters,
    tint: &Tint,
) -> (Vec<Part>, Vec<Part>) {
    let read = |within: Range<usize>| {
        pieces(mesh)
            .into_iter()
            .filter(|piece| piece.start >= within.start && piece.end <= within.end)
            .filter_map(|piece| read_piece(&mesh.vertices[piece], characters, tint))
            .collect()
    };
    (read(0..glyphs.start), read(glyphs.end..mesh.vertices.len()))
}

/// The vertices of each piece of `mesh` that hangs together. Pieces are
/// added one after another, so each has a run of vertices to itself.
fn pieces(mesh: &Mesh) -> Vec<Range<usize>> {
    let mut pieces: Vec<Range<usize>> = Vec::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let corners = triangle.iter().map(|&i| i as usize);
        let first = corners.clone().min().unwrap_or_default();
        let end = corners.max().unwrap_or_default() + 1;
        match pieces.last_mut() {
            Some(piece) if first < piece.end && end > piece.start => {
                piece.start = piece.start.min(first);
                piece.end = piece.end.max(end);
            }
            _ => pieces.push(first..end),
        }
    }
    pieces
}

fn read_piece(vertices: &[Vertex], characters: &Characters, tint: &Tint) -> Option<Part> {
    let color_of = |v: &Vertex| tint.apply(v.color);
    // The outermost corners of a soft edge are transparent.
    let seen = || vertices.iter().filter(|v| color_of(v).a() > 0);
    let first = seen().next()?;
    let rect = Rect::from_points(&seen().map(|v| v.pos).collect::<Vec<_>>()).translate(tint.moved);

    if vertices.iter().all(|v| v.uv == WHITE_UV) {
        let mut colors: Vec<Color32> = Vec::new();
        for color in seen().map(color_of) {
            if !colors.contains(&color) {
                colors.push(color);
            }
        }
        // A gradient to nothing: its transparent corners are part of it.
        let kind = match colors.as_slice() {
            [one] => Kind::Fill(*one),
            _ => Kind::Blend(colors),
        };
        return Some(Part { rect, kind });
    }

    let uv = Rect::from_points(&vertices.iter().map(|v| v.uv).collect::<Vec<_>>());
    let character = characters.at(uv).unwrap_or(Character {
        char: UNKNOWN,
        offset: Vec2::ZERO,
        height: rect.height(),
    });
    let corner = rect.min - character.offset;
    let cell = Vec2::new(characters.advance, character.height);
    Some(Part {
        rect: Rect::from_min_size(corner, cell),
        kind: Kind::Text {
            text: character.char.to_string(),
            color: color_of(first),
            bold: false,
            last: corner,
        },
    })
}

/// Glyphs are drawn on whole pixels: a cell's place is off by up to one.
const ROUNDING: f32 = 1.0;

/// Whether `next` is the `letter` before it drawn again, a pixel further
/// right: how a terminal draws bold ones.
fn make_bold(letter: &mut Part, next: &Part) -> bool {
    let step = next.rect.min - letter.rect.min;
    let (
        Kind::Text {
            text, color, bold, ..
        },
        Kind::Text {
            text: again,
            color: again_color,
            ..
        },
    ) = (&mut letter.kind, &next.kind)
    else {
        return false;
    };
    let doubled = !*bold
        && text == again
        && color == again_color
        && step.y == 0.0
        && (0.0..=ROUNDING).contains(&step.x);
    *bold |= doubled;
    doubled
}

/// Adds `next` to the text `line` if it goes on there.
fn join(line: &mut Part, next: &Part, advance: f32) -> bool {
    let (
        Kind::Text {
            text,
            color,
            bold,
            last,
        },
        Kind::Text {
            text: letter,
            color: next_color,
            bold: next_bold,
            ..
        },
    ) = (&mut line.kind, &next.kind)
    else {
        return false;
    };
    let at = next.rect.min;
    let step = at.x - last.x;
    let goes_on = color == next_color
        && bold == next_bold
        && (at.y - last.y).abs() <= ROUNDING
        && step > ROUNDING
        && advance > 0.0;
    if !goes_on {
        return false;
    }
    let blanks = ((step / advance).round() as usize).saturating_sub(1);
    text.extend(std::iter::repeat_n(' ', blanks));
    text.push_str(letter);
    *last = at;
    line.rect = line.rect.union(next.rect);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use egui::epaint::{TessellationOptions, Tessellator};
    use egui::{pos2, vec2, Shape};

    const FONT_SIZE: f32 = 14.0;
    const CELL: Vec2 = vec2(8.4, 18.0);

    /// `letters` (column, letter, bold) as a terminal paints them, after
    /// whatever `before` put into the font texture first.
    fn read_back(before: &str, letters: &[(usize, char, bool)]) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut mesh = Mesh::default();
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            let font = FontId::monospace(FONT_SIZE);
            let mut shapes = vec![Shape::rect_filled(
                Rect::from_min_size(pos2(8.0, 4.0), vec2(16.0, 18.0)),
                0.0,
                Color32::DARK_GREEN,
            )];
            ui.fonts_mut(|fonts| {
                fonts.layout_no_wrap(before.to_owned(), font.clone(), Color32::WHITE);
                for &(col, letter, bold) in letters {
                    let galley =
                        fonts.layout_no_wrap(letter.to_string(), font.clone(), Color32::WHITE);
                    let at = pos2(8.0 + col as f32 * CELL.x, 4.0);
                    for twice in 0..=usize::from(bold) {
                        let at = at + vec2(twice as f32, 0.0);
                        shapes.push(Shape::galley(at, galley.clone(), Color32::WHITE));
                    }
                }
            });
            let atlas = ui.fonts(|fonts| fonts.font_image_size());
            let mut tessellator =
                Tessellator::new(1.0, TessellationOptions::default(), atlas, Vec::new());
            mesh = Mesh::default();
            for shape in shapes {
                tessellator.tessellate_shape(shape, &mut mesh);
            }
        });
        let known: Vec<char> = " abcé".chars().collect();
        let mut characters = Characters::find(&ctx, &known, FONT_SIZE);
        characters.set_atlas(ctx.fonts(|fonts| fonts.font_image_size()));
        let parts = read(&mesh, &characters, &Tint::default());
        parts.iter().map(Part::line).collect()
    }

    #[test]
    fn a_terminals_mesh_reads_back_as_its_text() {
        let letters = [(0, 'a', false), (1, 'b', false), (4, 'é', false)];
        let lines = read_back("", &letters);
        assert_eq!(lines.len(), 2, "{lines:#?}");
        // The fill without its soft edge, half a pixel all round.
        assert!(lines[0].starts_with("fill 8.5,4.5 15×17"), "{lines:#?}");
        assert!(lines[1].contains("\"ab  é\" #ffffff"), "{lines:#?}");
        // The same whatever was drawn before: only the texture differs.
        assert_eq!(lines, read_back("xyz€", &letters));
    }

    #[test]
    fn bold_letters_are_told_apart() {
        let letters = [
            (0, 'a', false),
            (1, 'b', true),
            (2, 'c', true),
            (3, 'a', false),
        ];
        let lines = read_back("", &letters);
        let texts: Vec<_> = lines[1..]
            .iter()
            .map(|line| line.split_once('"').unwrap().1)
            .collect();
        assert_eq!(texts, ["a\" #ffffff", "bc\" #ffffff bold", "a\" #ffffff"]);
    }

    #[test]
    fn a_letter_nobody_asked_for_is_marked() {
        let lines = read_back("", &[(0, 'q', false)]);
        assert!(lines[1].contains(UNKNOWN), "{lines:#?}");
    }
}
