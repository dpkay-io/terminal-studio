//! A row of a list in a dialog, picked by a click or the arrow keys: a title
//! with what names it before, where it is from and its key after.

use std::sync::Arc;

use super::pointer::hand_on_hover;
use crate::theme;

/// What stands for a file that has no extension, or anything else unnamed.
pub const NO_KIND_GLYPH: &str = "\u{2022}";
/// How far above the middle a title starts, in title sizes.
const TITLE_RISE: f32 = 0.55;
/// Cut to less than this a subtitle says nothing.
const MIN_SUBTITLE_W: f32 = 40.0;
/// What a title leaves for the subtitle when they don't fit together.
const SUBTITLE_SHARE: f32 = 1.0 / 3.0;
/// Under this a selection fade counts as not selected.
const SELECTION_SEEN: f32 = 0.01;

pub struct ListRow<'a> {
    id: egui::Id,
    width: Option<f32>,
    selected: bool,
    title: &'a str,
    kind: Option<&'a str>,
    subtitle: Option<&'a str>,
    keys: Option<&'a str>,
    whole: Option<&'a str>,
}

impl<'a> ListRow<'a> {
    /// `id` keeps the row's fades and a press on it: the same row has the
    /// same one, and no other row of the window.
    pub fn new(id: egui::Id) -> Self {
        Self {
            id,
            width: None,
            selected: false,
            title: "",
            kind: None,
            subtitle: None,
            keys: None,
            whole: None,
        }
    }

    /// Without one the row takes the room there is.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn title(mut self, title: &'a str) -> Self {
        self.title = title;
        self
    }

    /// A short word in a chip before the title: a kind, such as an extension.
    pub fn kind(mut self, kind: &'a str) -> Self {
        self.kind = Some(kind);
        self
    }

    /// Quieter text at the row's right edge, such as a folder. What doesn't
    /// fit is cut at its start: the end tells the most.
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// A keyboard shortcut in a chip at the row's right edge.
    pub fn keys(mut self, keys: &'a str) -> Self {
        self.keys = Some(keys);
        self
    }

    /// The hover text of a row with something cut; without one, its title.
    pub fn whole(mut self, text: &'a str) -> Self {
        self.whole = Some(text);
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let contents = self.lay_out(ui, width);
        let size = egui::vec2(width, theme::DIALOG_ITEM_H);
        let (resp, _) = super::allocate_row(ui, self.id, size, egui::Sense::click());
        let rect = resp.rect;
        hand_on_hover(&resp);
        self.paint_fill(ui, rect, resp.hovered());
        let cut = contents.cut;
        contents.paint(ui.painter(), rect);
        if cut {
            resp.on_hover_text(self.whole.unwrap_or(self.title))
        } else {
            resp
        }
    }

    fn paint_fill(&self, ui: &egui::Ui, rect: egui::Rect, hovered: bool) {
        let t = theme::active();
        let fade = |name: &str, on: bool| super::fade(ui.ctx(), self.id.with(name), on);
        let selection = fade("sel", self.selected);
        let hover = fade("hover", hovered);
        let fill = if selection > SELECTION_SEEN {
            theme::lerp_color(egui::Color32::TRANSPARENT, t.surface1, selection)
        } else {
            theme::lerp_color(egui::Color32::TRANSPARENT, t.surface0, hover)
        };
        ui.painter().rect_filled(rect, theme::R_MD, fill);
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    fn lay_out(&self, ui: &egui::Ui, width: f32) -> Contents {
        let t = theme::active();
        let chip = |text: Option<&str>, look: &ChipLook| {
            text.map(|text| Chip::new(ui.painter(), text, look, self.selected))
        };
        let kind = chip(self.kind, &KIND_CHIP);
        let keys = chip(self.keys, &KEYS_CHIP);
        let beside = |chip: &Option<Chip>| chip.as_ref().map_or(0.0, |c| c.size.x + theme::SP_3);
        let room = width - 2.0 * theme::SP_3 - beside(&kind) - beside(&keys);

        let font = egui::FontId::proportional(theme::FONT_UI_SM);
        let title_colour = title_colour(t, self.selected);
        let subtitle_colour = subtitle_colour(t, self.selected);
        let whole_w = |text: &str| {
            let text = text.to_owned();
            let galley = ui
                .painter()
                .layout_no_wrap(text, font.clone(), title_colour);
            galley.size().x
        };
        let subtitle = self.subtitle.filter(|s| !s.is_empty());
        let (title_w, subtitle_w) = subtitle.map_or((room, 0.0), |subtitle| {
            shared_room(room, whole_w(self.title), whole_w(subtitle))
        });
        let title = super::elided(ui, self.title, font.clone(), title_colour, title_w);
        let mut cut = title.elided;
        let subtitle = subtitle.and_then(|subtitle| {
            let (subtitle, subtitle_cut) =
                super::elided_at_start(ui, subtitle, font.clone(), subtitle_colour, subtitle_w);
            cut |= subtitle_cut;
            (!subtitle_cut || subtitle_w >= MIN_SUBTITLE_W).then_some(subtitle)
        });
        Contents {
            kind,
            title,
            title_colour,
            subtitle,
            subtitle_colour,
            keys,
            cut,
        }
    }
}

/// The widths a title and its subtitle get of `room`: the title all it needs,
/// but not the share of a subtitle that doesn't fit beside it.
fn shared_room(room: f32, title_w: f32, subtitle_w: f32) -> (f32, f32) {
    let room = (room - theme::SP_3).max(0.0);
    let kept = subtitle_w.min(room * SUBTITLE_SHARE);
    let title_w = title_w.min(room - kept);
    (title_w, subtitle_w.min(room - title_w))
}

/// A row's texts, cut to their room.
struct Contents {
    kind: Option<Chip>,
    title: Arc<egui::Galley>,
    title_colour: egui::Color32,
    subtitle: Option<Arc<egui::Galley>>,
    subtitle_colour: egui::Color32,
    keys: Option<Chip>,
    /// Something is not shown whole.
    cut: bool,
}

impl Contents {
    fn paint(self, painter: &egui::Painter, rect: egui::Rect) {
        let middle = rect.center().y;
        let mut left = rect.min.x + theme::SP_3;
        if let Some(kind) = self.kind {
            left = kind.paint(painter, left, middle).max.x + theme::SP_3;
        }
        let title_at = egui::pos2(left, middle - theme::FONT_UI_SM * TITLE_RISE);
        painter.galley(title_at, self.title, self.title_colour);
        let mut right = rect.max.x - theme::SP_3;
        if let Some(keys) = self.keys {
            right -= keys.size.x;
            keys.paint(painter, right, middle);
            right -= theme::SP_3;
        }
        if let Some(subtitle) = self.subtitle {
            let size = subtitle.size();
            let at = egui::pos2(right - size.x, middle - size.y / 2.0);
            painter.galley(at, subtitle, self.subtitle_colour);
        }
    }
}

/// How a chip painted in a row is spaced and coloured.
struct ChipLook {
    pad: egui::Vec2,
    text: fn(&theme::Theme) -> egui::Color32,
}

/// The kind before a title.
const KIND_CHIP: ChipLook = ChipLook {
    pad: egui::vec2(theme::SP_2, theme::SP_1 / 2.0),
    text: |t| t.fg_path,
};
/// The shortcut after it.
const KEYS_CHIP: ChipLook = ChipLook {
    pad: egui::vec2(theme::SP_3, theme::SP_1),
    text: |t| t.fg_muted,
};

fn chip_fill(t: &theme::Theme, selected: bool) -> egui::Color32 {
    if selected {
        t.surface2
    } else {
        t.surface0
    }
}

fn chip_text(t: &theme::Theme, look: &ChipLook, selected: bool) -> egui::Color32 {
    theme::readable_on((look.text)(t), chip_fill(t, selected))
}

/// A chip laid out, not yet painted: one at the right edge needs its width.
struct Chip {
    galley: Arc<egui::Galley>,
    size: egui::Vec2,
    pad: f32,
    fill: egui::Color32,
    text: egui::Color32,
}

impl Chip {
    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    fn new(painter: &egui::Painter, text: &str, look: &ChipLook, selected: bool) -> Self {
        let t = theme::active();
        let colour = chip_text(t, look, selected);
        let font = egui::FontId::monospace(theme::FONT_UI_SM);
        let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
        Self {
            size: galley.size() + look.pad * 2.0,
            galley,
            pad: look.pad.x,
            fill: chip_fill(t, selected),
            text: colour,
        }
    }

    /// Paints it from `left`, centred on `middle`; where it went.
    fn paint(self, painter: &egui::Painter, left: f32, middle: f32) -> egui::Rect {
        let rect =
            egui::Rect::from_min_size(egui::pos2(left, middle - self.size.y / 2.0), self.size);
        painter.rect_filled(rect, theme::R_SM, self.fill);
        let at = egui::pos2(
            rect.min.x + self.pad,
            rect.center().y - self.galley.size().y / 2.0,
        );
        painter.galley(at, self.galley, self.text);
        rect
    }
}

/// A title's colour: the selected row's is on the list's selection fill.
fn title_colour(t: &theme::Theme, selected: bool) -> egui::Color32 {
    if selected {
        theme::text_on(t.surface1_rgb)
    } else {
        t.subtext0
    }
}

fn subtitle_colour(t: &theme::Theme, selected: bool) -> egui::Color32 {
    if selected {
        title_colour(t, selected)
    } else {
        t.fg_muted
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::{assert_draws_like, drawn, pressed};
    use crate::ui_kit::{elided, elided_at_start};

    const ROW_W: f32 = 320.0;
    const TITLE: &str = "main.rs";
    const KIND: &str = "rs";
    const FOLDER: &str = "/work/terminal-studio/src";
    const KEYS: &str = "\u{21E7}\u{2318}P";

    fn row_id() -> egui::Id {
        egui::Id::unique("row")
    }

    #[derive(Clone, Copy, Debug)]
    enum Row {
        /// A file of the finder, in a row that wide.
        File(f32, &'static str),
        Command(Option<&'static str>),
    }

    /// Rows with room for all they show.
    const ROWS: [Row; 4] = [
        Row::File(ROW_W, FOLDER),
        Row::File(ROW_W, ""),
        Row::Command(Some(KEYS)),
        Row::Command(None),
    ];

    fn component(ui: &mut egui::Ui, row: Row, selected: bool) -> egui::Response {
        let list_row = ListRow::new(row_id()).selected(selected).title(TITLE);
        match row {
            Row::File(width, folder) => list_row.width(width).kind(KIND).subtitle(folder).show(ui),
            Row::Command(keys) => {
                let list_row = list_row.width(ROW_W);
                match keys {
                    Some(keys) => list_row.keys(keys).show(ui),
                    None => list_row.show(ui),
                }
            }
        }
    }

    /// `list_item` with what `render_file_row` or `render_command_row` painted.
    fn by_hand(ui: &mut egui::Ui, row: Row, selected: bool) -> egui::Response {
        let t = theme::active();
        let width = match row {
            Row::File(width, _) => width,
            Row::Command(_) => ROW_W,
        };
        let id = row_id();
        let size = egui::vec2(width, theme::DIALOG_ITEM_H);
        let (resp, _) = crate::ui_kit::allocate_row(ui, id, size, egui::Sense::click());
        let rect = resp.rect;
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let sel_t = ui
            .ctx()
            .animate_bool_with_time(id.with("sel"), selected, theme::ANIM_FAST);
        let hover_t =
            ui.ctx()
                .animate_bool_with_time(id.with("hover"), resp.hovered(), theme::ANIM_FAST);
        let bg = if sel_t > 0.01 {
            theme::lerp_color(egui::Color32::TRANSPARENT, t.surface1, sel_t)
        } else {
            theme::lerp_color(egui::Color32::TRANSPARENT, t.surface0, hover_t)
        };
        ui.painter().rect_filled(rect, theme::R_MD, bg);
        let name_colour = if selected {
            theme::text_on(t.surface1_rgb)
        } else {
            t.subtext0
        };
        let chip_fill = if selected { t.surface2 } else { t.surface0 };
        match row {
            Row::File(_, folder) => {
                file_by_hand(ui, rect, folder, selected, name_colour, chip_fill)
            }
            Row::Command(keys) => command_by_hand(ui, rect, keys, name_colour, chip_fill),
        }
        resp
    }

    fn file_by_hand(
        ui: &egui::Ui,
        rect: egui::Rect,
        folder: &str,
        selected: bool,
        name_colour: egui::Color32,
        chip_fill: egui::Color32,
    ) {
        let (t, painter) = (theme::active(), ui.painter());
        let font = egui::FontId::proportional(theme::FONT_UI_SM);
        let colour = theme::readable_on(t.fg_path, chip_fill);
        let galley = painter.layout_no_wrap(
            KIND.to_string(),
            egui::FontId::monospace(theme::FONT_UI_SM),
            colour,
        );
        let size = egui::vec2(
            galley.size().x + theme::SP_2 * 2.0,
            galley.size().y + theme::SP_1,
        );
        let chip = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + theme::SP_3, rect.center().y - size.y / 2.0),
            size,
        );
        painter.rect_filled(chip, theme::R_SM, chip_fill);
        let at = egui::pos2(
            chip.min.x + theme::SP_2,
            chip.center().y - galley.size().y / 2.0,
        );
        painter.galley(at, galley, colour);
        let name_x = chip.max.x + theme::SP_3;
        let whole = painter.layout_no_wrap(TITLE.to_string(), font.clone(), name_colour);
        let name_w = if folder.is_empty() {
            rect.width() - 3.0 * theme::SP_3 - size.x
        } else {
            whole.size().x
        };
        let name = elided(ui, TITLE, font.clone(), name_colour, name_w);
        let name_at = egui::pos2(name_x, rect.center().y - theme::FONT_UI_SM * 0.55);
        painter.galley(name_at, name, name_colour);
        if folder.is_empty() {
            return;
        }
        let colour = if selected { name_colour } else { t.fg_muted };
        let (galley, _) = elided_at_start(ui, folder, font, colour, f32::INFINITY);
        let at = egui::pos2(
            rect.max.x - theme::SP_3 - galley.size().x,
            rect.center().y - galley.size().y / 2.0,
        );
        painter.galley(at, galley, colour);
    }

    fn command_by_hand(
        ui: &egui::Ui,
        rect: egui::Rect,
        keys: Option<&str>,
        name_colour: egui::Color32,
        chip_fill: egui::Color32,
    ) {
        let (t, painter) = (theme::active(), ui.painter());
        let font = egui::FontId::proportional(theme::FONT_UI_SM);
        let paint_name = |room: f32| {
            let name = elided(ui, TITLE, font.clone(), name_colour, room);
            let middle = rect.center().y;
            let at = egui::pos2(rect.min.x + theme::SP_3, middle - theme::FONT_UI_SM * 0.55);
            painter.galley(at, name, name_colour);
        };
        let room = rect.width() - 2.0 * theme::SP_3;
        let Some(keys) = keys else {
            return paint_name(room);
        };
        let colour = theme::readable_on(t.fg_muted, chip_fill);
        let galley = painter.layout_no_wrap(
            keys.to_string(),
            egui::FontId::monospace(theme::FONT_UI_SM),
            colour,
        );
        let size = egui::vec2(
            galley.size().x + theme::SP_3 * 2.0,
            galley.size().y + theme::SP_1 * 2.0,
        );
        paint_name(room - size.x - theme::SP_3);
        let chip = egui::Rect::from_min_size(
            egui::pos2(
                rect.max.x - theme::SP_3 - size.x,
                rect.center().y - size.y / 2.0,
            ),
            size,
        );
        painter.rect_filled(chip, theme::R_SM, chip_fill);
        let at = egui::pos2(
            chip.min.x + theme::SP_3,
            chip.center().y - galley.size().y / 2.0,
        );
        painter.galley(at, galley, colour);
    }

    #[test]
    fn each_row_draws_as_the_palettes_did() {
        for row in ROWS {
            for selected in [false, true] {
                assert_draws_like(
                    |ui| component(ui, row, selected),
                    |ui| by_hand(ui, row, selected),
                );
            }
        }
    }

    /// What a row shows from left to right and where, and its hover text.
    fn shown(row: impl Fn(&mut egui::Ui) -> egui::Response) -> (Vec<String>, Option<String>) {
        let at_rest = drawn(true, None, &row);
        let mut texts: Vec<(egui::Rect, String)> = Vec::new();
        for clipped in &at_rest.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let glyphs = text.galley.rows.iter().flat_map(|row| &row.glyphs);
                let place = text.galley.rect.translate(text.pos.to_vec2());
                texts.push((place, glyphs.map(|glyph| glyph.chr).collect()));
            }
        }
        texts.sort_by(|a, b| a.0.min.x.total_cmp(&b.0.min.x));
        let mut end = at_rest.rect.min.x;
        for (place, text) in &texts {
            assert!(place.min.x >= end, "{text:?} is over the text before it");
            assert!(place.max.x <= at_rest.rect.max.x, "{text:?} leaves the row");
            end = place.max.x;
        }
        let hovered = drawn(true, Some(at_rest.rect.center()), &row);
        let hover_text = hovered
            .texts()
            .get(texts.len())
            .map(|text| text.to_string());
        (
            texts.into_iter().map(|(_, text)| text).collect(),
            hover_text,
        )
    }

    #[test]
    fn a_long_title_ends_before_the_keys() {
        const LONG: &str = "Move the tab to the split on the other side of the window and back";
        let (texts, hover) = shown(|ui| {
            let row = ListRow::new(row_id()).width(ROW_W);
            row.title(LONG).keys("Ctrl+Alt+Shift+Right").show(ui)
        });
        assert!(texts[0].ends_with('\u{2026}'), "{texts:?}");
        assert_eq!(texts[1], "Ctrl+Alt+Shift+Right");
        assert_eq!(hover.as_deref(), Some(LONG));
    }

    fn file_row(ui: &mut egui::Ui, width: f32, name: &str, folder: &str) -> egui::Response {
        let row = ListRow::new(row_id()).width(width).kind(KIND);
        row.title(name).subtitle(folder).whole(WHOLE).show(ui)
    }
    const WHOLE: &str = "all of it";

    #[test]
    fn a_long_title_ends_before_the_end_of_a_long_subtitle() {
        let name = "a-name-that-goes-on-for-longer-than-a-row-is-wide-by-itself.rs";
        let (texts, hover) = shown(|ui| file_row(ui, ROW_W, name, "/home/me/projects/deep/down"));
        assert_eq!(texts[0], KIND);
        assert!(texts[1].starts_with("a-name") && texts[1].ends_with('\u{2026}'));
        assert!(texts[2].starts_with('\u{2026}') && texts[2].ends_with("down"));
        assert_eq!(hover.as_deref(), Some(WHOLE));
    }

    #[test]
    fn a_long_subtitle_leaves_a_short_title_whole() {
        let folder = "/home/me/projects/with/many/folders/inside/of/each/and/every/other";
        let (texts, hover) = shown(|ui| file_row(ui, ROW_W, "a.rs", folder));
        assert_eq!(texts[1], "a.rs");
        assert!(texts[2].starts_with('\u{2026}') && texts[2].ends_with("other"));
        assert_eq!(hover.as_deref(), Some(WHOLE));
    }

    #[test]
    fn what_fits_is_whole_and_has_no_hover_text() {
        let (texts, hover) = shown(|ui| file_row(ui, ROW_W, TITLE, FOLDER));
        assert_eq!(texts, [KIND, TITLE, FOLDER]);
        assert_eq!(hover, None);
    }

    #[test]
    fn a_subtitle_cut_to_nothing_is_left_out() {
        let (texts, hover) = shown(|ui| file_row(ui, 90.0, TITLE, FOLDER));
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert_eq!(hover.as_deref(), Some(WHOLE));
        for width in [0.0, 30.0, 60.0] {
            drawn(true, None, |ui| file_row(ui, width, TITLE, FOLDER));
        }
        assert_eq!(shared_room(-5.0, 50.0, 50.0), (0.0, 0.0));
    }

    #[test]
    fn a_row_takes_the_room_there_is_unless_given_a_width() {
        run_ui(&egui::Context::default(), egui::RawInput::default(), |ui| {
            let room = ui.available_width();
            let row = ListRow::new(row_id()).title(TITLE).show(ui);
            assert!(room > 0.0);
            assert_eq!(row.rect.width(), room);
        });
    }

    /// Frame by frame, while the selection and the hover come and go.
    #[test]
    fn a_row_fades_as_before() {
        let frames = |draw: fn(&mut egui::Ui, Row, bool) -> egui::Response| {
            let ctx = egui::Context::default();
            let over = egui::Event::PointerMoved(egui::pos2(30.0, 12.0));
            let gone = egui::Event::PointerGone;
            let steps = [
                (false, None),
                (false, Some(over)),
                (true, None),
                (false, None),
                (false, Some(gone)),
            ];
            let mut seen = Vec::new();
            for (selected, event) in steps {
                for frame in 0..4 {
                    let events = event.clone().filter(|_| frame == 0);
                    let input = egui::RawInput {
                        events: events.into_iter().collect(),
                        ..Default::default()
                    };
                    let output = run_ui(&ctx, input, |ui| {
                        draw(ui, Row::Command(None), selected);
                    });
                    seen.push(output.shapes);
                }
            }
            seen
        };
        assert_eq!(frames(component), frames(by_hand));
    }

    #[test]
    fn a_row_clicks_with_a_pointing_hand_unless_disabled() {
        let row = |ui: &mut egui::Ui| component(ui, ROWS[0], false);
        assert_eq!(pressed(true, row), (true, egui::CursorIcon::PointingHand));
        assert_eq!(pressed(false, row), (false, egui::CursorIcon::Default));
    }

    #[test]
    fn a_rows_text_reads_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            let resting = theme::rgb(t.bg_term);
            let texts = [
                ("title", title_colour(t, false), resting),
                ("selected title", title_colour(t, true), t.surface1_rgb),
                ("subtitle", subtitle_colour(t, false), resting),
                (
                    "selected subtitle",
                    subtitle_colour(t, true),
                    t.surface1_rgb,
                ),
                (
                    "kind",
                    chip_text(t, &KIND_CHIP, false),
                    theme::rgb(chip_fill(t, false)),
                ),
                (
                    "selected kind",
                    chip_text(t, &KIND_CHIP, true),
                    theme::rgb(chip_fill(t, true)),
                ),
                (
                    "keys",
                    chip_text(t, &KEYS_CHIP, false),
                    theme::rgb(chip_fill(t, false)),
                ),
                (
                    "selected keys",
                    chip_text(t, &KEYS_CHIP, true),
                    theme::rgb(chip_fill(t, true)),
                ),
            ];
            for (name, colour, fill) in texts {
                let ratio = theme::contrast_between(colour, fill);
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {name} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
