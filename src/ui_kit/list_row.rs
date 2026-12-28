//! A row of a list in a dialog, picked by a click or the arrow keys: a title
//! with what names it before, where it is from and its key after.

use super::pointer::hand_on_hover;
use crate::theme;

/// What stands for a file that has no extension, or anything else unnamed.
pub const NO_KIND_GLYPH: &str = "\u{2022}";
/// How far above the middle a title starts, in title sizes.
const TITLE_RISE: f32 = 0.55;
/// Under this much room a subtitle is left out.
const MIN_SUBTITLE_W: f32 = 40.0;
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
}

impl<'a> ListRow<'a> {
    /// `id` keeps the row's fades: the same row has the same one.
    pub fn new(id: egui::Id) -> Self {
        Self {
            id,
            width: None,
            selected: false,
            title: "",
            kind: None,
            subtitle: None,
            keys: None,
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

    /// Quieter text at the row's right edge, such as a folder.
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    /// A keyboard shortcut in a chip at the row's right edge.
    pub fn keys(mut self, keys: &'a str) -> Self {
        self.keys = Some(keys);
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> egui::Response {
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(width, theme::DIALOG_ITEM_H),
            egui::Sense::click(),
        );
        hand_on_hover(&resp);
        self.paint_fill(ui, rect, resp.hovered());
        self.paint_contents(ui.painter(), rect);
        resp
    }

    fn paint_fill(&self, ui: &egui::Ui, rect: egui::Rect, hovered: bool) {
        let t = theme::active();
        let fade = |name: &str, on: bool| {
            ui.ctx()
                .animate_bool_with_time(self.id.with(name), on, theme::ANIM_FAST)
        };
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
    fn paint_contents(&self, painter: &egui::Painter, rect: egui::Rect) {
        let t = theme::active();
        let title_colour = title_colour(t, self.selected);
        let font = egui::FontId::proportional(theme::FONT_UI_SM);
        let title_x = match self.kind {
            Some(kind) => {
                let chip = Chip::new(painter, kind, &KIND_CHIP, self.selected);
                let left = rect.min.x + theme::SP_3;
                chip.paint(painter, left, rect.center().y).max.x + theme::SP_3
            }
            None => rect.min.x + theme::SP_3,
        };
        painter.text(
            egui::pos2(title_x, rect.center().y - theme::FONT_UI_SM * TITLE_RISE),
            egui::Align2::LEFT_TOP,
            self.title,
            font.clone(),
            title_colour,
        );
        if let Some(subtitle) = self.subtitle.filter(|s| !s.is_empty()) {
            let colour = subtitle_colour(t, self.selected);
            let galley = painter.layout_no_wrap(subtitle.to_owned(), font, colour);
            let room = (rect.max.x - title_x - theme::SP_6)
                .max(0.0)
                .min(galley.size().x);
            if room > MIN_SUBTITLE_W {
                let at = egui::pos2(
                    rect.max.x - theme::SP_3 - room,
                    rect.center().y - galley.size().y / 2.0,
                );
                painter.galley(at, galley, colour);
            }
        }
        if let Some(keys) = self.keys {
            let chip = Chip::new(painter, keys, &KEYS_CHIP, self.selected);
            let left = rect.max.x - theme::SP_3 - chip.size.x;
            chip.paint(painter, left, rect.center().y);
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
    galley: std::sync::Arc<egui::Galley>,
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
    use crate::ui_kit::testing::{assert_draws_like, pressed};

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

    const ROWS: [Row; 5] = [
        Row::File(ROW_W, FOLDER),
        Row::File(ROW_W, ""),
        // No room for the folder.
        Row::File(70.0, FOLDER),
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
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(width, theme::DIALOG_ITEM_H),
            egui::Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let id = row_id();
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
                file_by_hand(ui.painter(), rect, folder, selected, name_colour, chip_fill)
            }
            Row::Command(keys) => command_by_hand(ui.painter(), rect, keys, name_colour, chip_fill),
        }
        resp
    }

    fn file_by_hand(
        painter: &egui::Painter,
        rect: egui::Rect,
        folder: &str,
        selected: bool,
        name_colour: egui::Color32,
        chip_fill: egui::Color32,
    ) {
        let t = theme::active();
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
        painter.text(
            egui::pos2(name_x, rect.center().y - theme::FONT_UI_SM * 0.55),
            egui::Align2::LEFT_TOP,
            TITLE,
            egui::FontId::proportional(theme::FONT_UI_SM),
            name_colour,
        );
        if folder.is_empty() {
            return;
        }
        let colour = if selected { name_colour } else { t.fg_muted };
        let galley = painter.layout_no_wrap(
            folder.to_string(),
            egui::FontId::proportional(theme::FONT_UI_SM),
            colour,
        );
        let room = (rect.max.x - name_x - theme::SP_6)
            .max(0.0)
            .min(galley.size().x);
        if room > 40.0 {
            let at = egui::pos2(
                rect.max.x - theme::SP_3 - room,
                rect.center().y - galley.size().y / 2.0,
            );
            painter.galley(at, galley, colour);
        }
    }

    fn command_by_hand(
        painter: &egui::Painter,
        rect: egui::Rect,
        keys: Option<&str>,
        name_colour: egui::Color32,
        chip_fill: egui::Color32,
    ) {
        let t = theme::active();
        painter.text(
            egui::pos2(
                rect.min.x + theme::SP_3,
                rect.center().y - theme::FONT_UI_SM * 0.55,
            ),
            egui::Align2::LEFT_TOP,
            TITLE,
            egui::FontId::proportional(theme::FONT_UI_SM),
            name_colour,
        );
        let Some(keys) = keys else { return };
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
