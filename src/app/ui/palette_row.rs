//! The rows of the command palette: a command with its shortcut, a file with
//! its folder. What doesn't fit ends in … and is shown whole on hover.

use std::borrow::Cow;
use std::ffi::OsStr;
use std::path::Path;
use std::sync::Arc;

use egui::{pos2, Color32, FontId, Galley, Id, Pos2, Rect, Response, Ui};

use crate::theme::{self, Theme};
use crate::ui_kit;

/// Shown for a file without an extension.
const NO_EXTENSION: &str = "\u{2022}";
/// Below this a cut folder says nothing.
const MIN_FOLDER_W: f32 = 40.0;
/// What a file's name leaves for its folder when they don't fit together.
const FOLDER_SHARE: f32 = 1.0 / 3.0;
/// From a row's middle up to the top of its name, in font sizes.
const NAME_RISE: f32 = 0.55;

/// A command, with the shortcut that runs it.
pub fn command_row(
    ui: &mut Ui,
    id: Id,
    label: &str,
    shortcut: Option<&str>,
    selected: bool,
    width: f32,
) -> Response {
    let t = theme::active();
    let badge = shortcut.map(|keys| Badge::new(ui, keys, t.fg_muted, selected, SHORTCUT_PAD));
    let badge_w = badge
        .as_ref()
        .map_or(0.0, |badge| badge.size.x + theme::SP_3);
    let label_w = width - 2.0 * theme::SP_3 - badge_w;
    let name = ui_kit::one_line_elided(ui, label, font(), row_text(selected, t), label_w);
    let is_cut = name.elided;

    let row = ui_kit::list_item(ui, id, width, selected, |painter, row| {
        painter.galley(name_at(row, row.min.x + theme::SP_3), name, t.text);
        if let Some(badge) = badge {
            let x = row.max.x - theme::SP_3 - badge.size.x;
            badge.paint(painter, pos2(x, row.center().y));
        }
    });
    if is_cut {
        row.on_hover_text(label)
    } else {
        row
    }
}

/// A file: its extension, its name, and the folder it is in.
pub fn file_row(ui: &mut Ui, path: &Path, selected: bool, width: f32) -> Response {
    let t = theme::active();
    let extension = lossy(path.extension());
    let kind = if extension.is_empty() {
        NO_EXTENSION
    } else {
        &extension
    };
    let badge = Badge::new(ui, kind, t.fg_path, selected, KIND_PAD);
    let name_x = theme::SP_3 + badge.size.x + theme::SP_3;
    let room = width - name_x - theme::SP_3;

    let name_color = row_text(selected, t);
    let folder_color = if selected { name_color } else { t.fg_muted };
    let file_name = lossy(path.file_name());
    let folder = lossy(path.parent().map(Path::as_os_str));
    let whole = |text: &str| ui.painter().layout_no_wrap(text.into(), font(), name_color);
    let (name_w, folder_w) = shared_room(room, whole(&file_name).size().x, whole(&folder).size().x);
    let name = ui_kit::one_line_elided(ui, &file_name, font(), name_color, name_w);
    let (folder, folder_cut) =
        ui_kit::one_line_elided_at_start(ui, &folder, font(), folder_color, folder_w);
    let shows_folder = !folder_cut || folder_w >= MIN_FOLDER_W;
    let is_cut = name.elided || folder_cut;

    let id = Id::unique(("file_item", path.to_string_lossy().as_ref()));
    let row = ui_kit::list_item(ui, id, width, selected, |painter, row| {
        badge.paint(painter, pos2(row.min.x + theme::SP_3, row.center().y));
        painter.galley(name_at(row, row.min.x + name_x), name, name_color);
        if shows_folder {
            let size = folder.size();
            let at = pos2(
                row.max.x - theme::SP_3 - size.x,
                row.center().y - size.y / 2.0,
            );
            painter.galley(at, folder, folder_color);
        }
    });
    if is_cut {
        row.on_hover_text(path.to_string_lossy())
    } else {
        row
    }
}

fn lossy(part: Option<&OsStr>) -> Cow<'_, str> {
    part.unwrap_or_default().to_string_lossy()
}

/// The widths a file's name and its folder get of `room`: the name all it
/// needs, but not the share of a folder that doesn't fit beside it.
fn shared_room(room: f32, name_w: f32, folder_w: f32) -> (f32, f32) {
    let room = (room - theme::SP_3).max(0.0);
    let kept = folder_w.min(room * FOLDER_SHARE);
    let name_w = name_w.min(room - kept);
    (name_w, folder_w.min(room - name_w))
}

fn font() -> FontId {
    FontId::proportional(theme::FONT_UI_SM)
}

fn name_at(row: Rect, x: f32) -> Pos2 {
    pos2(x, row.center().y - theme::FONT_UI_SM * NAME_RISE)
}

/// A row's text: on the selected one it is on the list's selection fill.
fn row_text(selected: bool, t: &Theme) -> Color32 {
    if selected {
        theme::text_on(t.surface1_rgb)
    } else {
        t.subtext0
    }
}

/// Around the text of a badge.
const SHORTCUT_PAD: egui::Vec2 = egui::vec2(theme::SP_3, theme::SP_1);
const KIND_PAD: egui::Vec2 = egui::vec2(theme::SP_2, theme::SP_1 / 2.0);

struct Badge {
    text: Arc<Galley>,
    text_color: Color32,
    fill: Color32,
    size: egui::Vec2,
}

impl Badge {
    fn new(ui: &Ui, text: &str, color: Color32, selected: bool, pad: egui::Vec2) -> Self {
        let t = theme::active();
        let fill = if selected { t.surface2 } else { t.surface0 };
        let text_color = theme::readable_on(color, fill);
        let font = FontId::monospace(theme::FONT_UI_SM);
        let text = ui.painter().layout_no_wrap(text.into(), font, text_color);
        let size = text.size() + 2.0 * pad;
        Self {
            text,
            text_color,
            fill,
            size,
        }
    }

    fn paint(self, painter: &egui::Painter, left_middle: Pos2) {
        let at = left_middle - egui::vec2(0.0, self.size.y / 2.0);
        let rect = Rect::from_min_size(at, self.size);
        painter.rect_filled(rect, theme::R_SM, self.fill);
        let text_at = rect.min + (self.size - self.text.size()) / 2.0;
        painter.galley(text_at, self.text, self.text_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    const ROW_W: f32 = 300.0;

    /// The texts of one row and where they are, at rest; and all the texts
    /// while the pointer is on it.
    fn drawn(add: impl Fn(&mut Ui) -> Response) -> (Rect, Vec<(String, Rect)>, Vec<String>) {
        let ctx = egui::Context::default();
        let mut row = Rect::NOTHING;
        let mut frame = |time: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(time),
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0))),
                ..Default::default()
            };
            let output = run_ui(&ctx, input, |ui| row = add(ui).rect);
            let texts = output.shapes.iter().filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => {
                    let shown: String = text
                        .galley
                        .rows
                        .iter()
                        .flat_map(|row| row.glyphs.iter().map(|glyph| glyph.chr))
                        .collect();
                    Some((shown, text.galley.rect.translate(text.pos.to_vec2())))
                }
                _ => None,
            });
            (row, texts.collect::<Vec<_>>())
        };
        frame(0.0, Vec::new());
        let (row, at_rest) = frame(0.1, Vec::new());
        frame(0.2, vec![egui::Event::PointerMoved(row.center())]);
        frame(2.0, Vec::new());
        let (_, hovered) = frame(4.0, Vec::new());
        let hovered = hovered.into_iter().map(|(text, _)| text).collect();
        (row, at_rest, hovered)
    }

    /// No text leaves the row or touches the next one.
    fn assert_apart(row: Rect, texts: &[(String, Rect)]) {
        let mut end = row.min.x;
        for (text, rect) in texts {
            assert!(rect.min.x >= end, "{text:?} is over the text before it");
            assert!(rect.max.x <= row.max.x, "{text:?} leaves the row");
            end = rect.max.x;
        }
    }

    /// Those texts from left to right.
    fn sorted(mut texts: Vec<(String, Rect)>) -> Vec<(String, Rect)> {
        texts.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
        texts
    }

    #[test]
    fn a_long_command_ends_before_its_shortcut() {
        let label = "Move the tab to the split on the other side of the window";
        let id = Id::unique("row");
        let (row, texts, hovered) =
            drawn(|ui| command_row(ui, id, label, Some("Ctrl+Alt+Shift+Right"), false, ROW_W));
        let texts = sorted(texts);
        assert_apart(row, &texts);
        assert!(texts[0].0.ends_with('\u{2026}'), "{texts:?}");
        assert_eq!(texts[1].0, "Ctrl+Alt+Shift+Right");
        assert!(hovered.contains(&label.to_owned()), "{hovered:?}");
    }

    #[test]
    fn a_long_file_name_ends_before_its_folder() {
        let name = "a-name-that-goes-on-for-longer-than-a-row-is-wide.txt";
        let path = Path::new("/home/me/projects/somewhere/deep/down").join(name);
        let (row, texts, hovered) = drawn(|ui| file_row(ui, &path, false, ROW_W));
        let texts = sorted(texts);
        assert_apart(row, &texts);
        let [kind, name, folder] = &texts[..] else {
            panic!("{texts:?}");
        };
        assert_eq!(kind.0, "txt");
        assert!(name.0.starts_with("a-name") && name.0.ends_with('\u{2026}'));
        assert!(folder.0.starts_with('\u{2026}') && folder.0.ends_with("down"));
        let whole = path.to_string_lossy().into_owned();
        assert!(hovered.contains(&whole), "{hovered:?}");
    }

    #[test]
    fn a_long_folder_leaves_a_short_name_whole() {
        let path = Path::new("/home/me/projects/with/many/folders/inside/of/each/other/a.rs");
        let (row, texts, _) = drawn(|ui| file_row(ui, path, true, ROW_W));
        let texts = sorted(texts);
        assert_apart(row, &texts);
        assert_eq!(texts[1].0, "a.rs");
        assert!(texts[2].0.starts_with('\u{2026}') && texts[2].0.ends_with("other"));
    }

    #[test]
    fn what_fits_is_whole_and_has_no_hover_text() {
        let (_, texts, hovered) =
            drawn(|ui| file_row(ui, Path::new("/tmp/Makefile"), false, ROW_W));
        let texts = sorted(texts).into_iter().map(|(text, _)| text);
        assert_eq!(
            texts.collect::<Vec<_>>(),
            [NO_EXTENSION, "Makefile", "/tmp"]
        );
        assert_eq!(hovered.len(), 3, "{hovered:?}");
        let id = Id::unique("row");
        let (_, texts, hovered) = drawn(|ui| command_row(ui, id, "Split", None, false, ROW_W));
        assert_eq!(texts[0].0, "Split");
        assert_eq!(hovered, ["Split"]);
    }

    #[test]
    fn a_row_without_room_draws_nothing_outside_it() {
        let path = Path::new("/home/me/projects/name.txt");
        for width in [0.0, 30.0, 60.0, 90.0] {
            drawn(|ui| file_row(ui, path, false, width));
        }
        assert_eq!(shared_room(-5.0, 50.0, 50.0), (0.0, 0.0));
    }
}
