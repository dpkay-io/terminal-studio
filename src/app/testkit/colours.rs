//! A step seen for its colours: what of them differs from an earlier
//! one (a screen in another theme), and whether its texts can be read on
//! what lies under them. Both read the lines of a recording.

use std::collections::BTreeMap;

use egui::{pos2, vec2, Color32, Rect};

use super::diff;
use super::harness::Harness;
use crate::theme;

/// What every window shows at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown(Vec<String>);

impl Harness {
    /// What every window shows, once at rest.
    pub fn shown(&mut self) -> Shown {
        self.rest();
        let seen = self.at_rest.as_ref().expect("just came to rest");
        Shown(seen.drawn.concat())
    }

    /// What the window `number` alone shows (1 is the main one), once at
    /// rest.
    pub fn shown_in_window(&mut self, number: usize) -> Shown {
        self.rest();
        let seen = self.at_rest.as_ref().expect("just came to rest");
        Shown(seen.drawn[number - 1].clone())
    }

    /// A step that writes only how the colours differ from `first`: each pair
    /// once, with how many lines it is on and the first of them. A line that
    /// differs in more than colours is written whole, both ways.
    pub fn record_colours(&mut self, step: &str, first: &Shown) {
        let now = self.shown();
        self.record_lines(step, "colours", differences(&first.0, &now.0));
    }
}

/// Where a `#rrggbb` or `#rrggbbaa` of `line` begins and ends.
fn colours_in(line: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (at, _) in line.match_indices('#') {
        let digits = line[at + 1..]
            .bytes()
            .take_while(u8::is_ascii_hexdigit)
            .count();
        // Not a `#` of a text on screen.
        let in_text = line[..at].matches('"').count() % 2 == 1;
        if (digits == 6 || digits == 8) && !in_text {
            found.push((at, at + 1 + digits));
        }
    }
    found
}

/// `line` with its colours left out, and the colours.
fn split(line: &str) -> (String, Vec<&str>) {
    let mut rest = String::new();
    let mut colours = Vec::new();
    let mut from = 0;
    for (start, end) in colours_in(line) {
        rest.push_str(&line[from..start]);
        rest.push('#');
        colours.push(&line[start..end]);
        from = end;
    }
    rest.push_str(&line[from..]);
    (rest, colours)
}

fn as_refs(lines: &[String]) -> Vec<&str> {
    lines.iter().map(String::as_str).collect()
}

/// The pairs of colours that differ between lines of the same shape, then the
/// lines only one of the two has.
pub(super) fn differences(first: &[String], now: &[String]) -> Vec<String> {
    let shapes = |lines: &[String]| -> Vec<String> { lines.iter().map(|l| split(l).0).collect() };
    let (old_shapes, new_shapes) = (shapes(first), shapes(now));
    let aligned = diff::compare(&as_refs(&old_shapes), &as_refs(&new_shapes));

    // In the order each pair is first met.
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut lines_of: BTreeMap<(String, String), (usize, &str)> = BTreeMap::new();
    let mut alone = Vec::new();
    let (mut old_at, mut new_at) = (0, 0);
    for line in aligned {
        match line {
            diff::Line::Old(_) => {
                alone.push(format!("only the first has: {}", first[old_at].trim()));
                old_at += 1;
            }
            diff::Line::New(_) => {
                alone.push(format!("only this has: {}", now[new_at].trim()));
                new_at += 1;
            }
            diff::Line::Same(shape) => {
                let (old, new) = (split(&first[old_at]).1, split(&now[new_at]).1);
                (old_at, new_at) = (old_at + 1, new_at + 1);
                let mut on_this_line = Vec::new();
                for (old, new) in old.into_iter().zip(new) {
                    let pair = (old.to_owned(), new.to_owned());
                    if old != new && !on_this_line.contains(&pair) {
                        on_this_line.push(pair);
                    }
                }
                for pair in on_this_line {
                    let seen = lines_of.entry(pair.clone()).or_insert_with(|| {
                        pairs.push(pair);
                        (0, shape.trim())
                    });
                    seen.0 += 1;
                }
            }
        }
    }
    let said = pairs.iter().map(|pair| {
        let (count, first) = &lines_of[pair];
        format!("{} → {} on {count}, first: {first}", pair.0, pair.1)
    });
    said.chain(alone).collect()
}

/// A piece of text and how well it can be read where it stands.
#[derive(Debug)]
pub struct Readability {
    pub text: String,
    pub rect: Rect,
    /// The contrast of its colour with what is filled under it, at the
    /// character where that is lowest.
    pub contrast: f32,
}

impl Shown {
    /// What lines of a recording show.
    #[cfg(test)]
    pub(super) fn of(lines: Vec<String>) -> Shown {
        Shown(lines)
    }

    /// Every text, with its contrast against the boxes and fills painted
    /// before it under its characters. Texts on nothing filled are left out.
    pub fn readability(&self) -> Vec<Readability> {
        let mut boxes: Vec<(Rect, Color32)> = Vec::new();
        let mut found = Vec::new();
        // What is drawn beyond it doesn't show.
        let mut clip = Rect::EVERYTHING;
        for line in &self.0 {
            let line = line.trim_start();
            if let Some(rest) = line.strip_prefix("within ") {
                clip = place(rest).unwrap_or(Rect::EVERYTHING);
                continue;
            }
            let shape = line.strip_prefix("box ");
            if let Some(rest) = shape.or_else(|| line.strip_prefix("fill ")) {
                // The colour after "edge" is that of its outline.
                let inside = rest.split_whitespace().skip(2);
                let fill = inside
                    .take_while(|w| *w != "edge")
                    .find(|w| w.starts_with('#'));
                if let (Some(rect), Some(fill)) = (place(rest), fill) {
                    boxes.push((rect.intersect(clip), colour(fill)));
                }
            } else if let Some(rest) = line.strip_prefix("text ") {
                let (Some(rect), Some(open), Some(close)) =
                    (place(rest), rest.find('"'), rest.rfind('"'))
                else {
                    continue;
                };
                let written = rest[close + 1..].split_whitespace();
                let Some(written) = written.into_iter().find(|w| w.starts_with('#')) else {
                    continue;
                };
                let text = &rest[open + 1..close];
                let written = colour(written);
                let contrast = character_centres(rect, text)
                    .filter(|at| clip.contains(*at))
                    .filter_map(|at| contrast_at(&boxes, at, written));
                if let Some(contrast) = contrast.min_by(f32::total_cmp) {
                    found.push(Readability {
                        text: text.to_owned(),
                        rect,
                        contrast,
                    });
                }
            }
        }
        found
    }
}

/// The middle of each character of `text` that shows, were all as wide as
/// each other: so it is in a terminal, and near enough elsewhere.
fn character_centres(rect: Rect, text: &str) -> impl Iterator<Item = egui::Pos2> + '_ {
    let each = rect.width() / text.chars().count().max(1) as f32;
    let shown = text.chars().enumerate().filter(|(_, c)| !c.is_whitespace());
    shown.map(move |(n, _)| pos2(rect.min.x + each * (n as f32 + 0.5), rect.center().y))
}

/// The contrast of `written` with what is filled at `at`, if anything is.
fn contrast_at(boxes: &[(Rect, Color32)], at: egui::Pos2, written: Color32) -> Option<f32> {
    // What is filled there, from the back.
    let under = boxes
        .iter()
        .filter(|(rect, _)| rect.contains(at))
        .fold(None, |under, &(_, fill)| Some(over(fill, under)))?;
    let on = over(written, Some(under));
    Some(theme::contrast_between(
        on,
        [under.r(), under.g(), under.b()],
    ))
}

/// `x,y w×h` at the start of `words`.
fn place(words: &str) -> Option<Rect> {
    let mut words = words.split_whitespace();
    let (x, y) = words.next()?.split_once(',')?;
    let (w, h) = words.next()?.split_once('×')?;
    let number = |text: &str| text.parse::<f32>().ok();
    let size = vec2(number(w)?, number(h)?);
    Some(Rect::from_min_size(pos2(number(x)?, number(y)?), size))
}

/// `#rrggbb` or `#rrggbbaa`, as a recording writes a colour: the parts as
/// egui keeps them, already times the alpha.
fn colour(written: &str) -> Color32 {
    let part = |at: usize| {
        let digits = written.get(at..at + 2).unwrap_or("ff");
        u8::from_str_radix(digits, 16).unwrap_or(u8::MAX)
    };
    Color32::from_rgba_premultiplied(part(1), part(3), part(5), part(7))
}

/// `top` painted on `under`: on black, which every window starts as, where
/// there is nothing yet.
fn over(top: Color32, under: Option<Color32>) -> Color32 {
    under.unwrap_or(Color32::BLACK).blend(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(all: &[&str]) -> Vec<String> {
        all.iter().map(|line| (*line).to_owned()).collect()
    }

    #[test]
    fn each_pair_of_colours_is_said_once() {
        let first = lines(&[
            "box 0,0 2×2 #000000",
            "  box 4,0 2×2 #000000 edge #111111 1",
            "text 0,0 1×1 \"#abcdef\" #222222",
        ]);
        let now = lines(&[
            "box 0,0 2×2 #ffffff",
            "  box 4,0 2×2 #ffffff edge #111111 1",
            "text 0,0 1×1 \"#abcdef\" #33333380",
        ]);
        assert_eq!(
            differences(&first, &now),
            [
                "#000000 → #ffffff on 2, first: box 0,0 2×2 #",
                "#222222 → #33333380 on 1, first: text 0,0 1×1 \"#abcdef\" #",
            ]
        );
        assert!(differences(&first, &first).is_empty());
    }

    #[test]
    fn a_line_only_one_has_is_written_whole() {
        let first = lines(&["box 0,0 2×2 #000000", "box 9,9 1×1 #000000"]);
        let now = lines(&["box 0,0 3×2 #000000", "box 9,9 1×1 #111111"]);
        assert_eq!(
            differences(&first, &now),
            [
                "#000000 → #111111 on 1, first: box 9,9 1×1 #",
                "only the first has: box 0,0 2×2 #000000",
                "only this has: box 0,0 3×2 #000000",
            ]
        );
        assert_eq!(differences(&first, &[]).len(), 2);
    }

    #[test]
    fn a_text_is_read_against_what_is_under_it() {
        let shown = Shown(lines(&[
            "text 50,50 1×1 \"on nothing\" #ffffff",
            "box 0,0 10×10 #ffffff",
            "box 0,0 5×5 r3 #000000",
            "box 0,0 10×10 edge #ff0000 1",
            "  text 1,1 2×2 \"white on black\" #ffffff",
            "  text 7,7 2×2 \"white on white\" #ffffff",
            "  fill 20,0 5×5 #000000",
            "  fill 25,0 5×5 #ffffff",
            "  text 20,1 10×2 \"a b\" #ffffff",
        ]));
        let read = shown.readability();
        let of: Vec<(&str, f32)> = read.iter().map(|r| (&*r.text, r.contrast)).collect();
        assert_eq!(of.len(), 3, "{of:?}");
        assert!(of[2].0 == "a b" && of[2].1 < 1.1, "its worst: {of:?}");
        assert!(of[0].0 == "white on black" && of[0].1 > 20.0, "{of:?}");
        assert!(of[1].0 == "white on white" && of[1].1 < 1.1, "{of:?}");
    }
}
