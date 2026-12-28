//! What a title bar button shows: a font glyph, or an icon drawn as vector
//! shapes — the side panel toggles and the recently closed wall clock.
//!
//! A panel toggle is a window outline split where its panel sits, the panel
//! part filled while the panel is open and empty while it is hidden (the
//! sidebar icons editors use), so the icon itself says which state it is
//! in. The geometry is pure (`PanelIcon::new`, `ClockIcon::new`); `paint`
//! only hands it to the painter.

use crate::theme;
use egui::emath::GuiRounding;
use egui::{pos2, vec2, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind};

/// Which edge of the window a panel sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelSide {
    Left,
    Right,
}

/// A title bar button's face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ButtonIcon {
    /// Drawn with the UI font.
    Glyph(&'static str),
    /// The side panel at `PanelSide`, filled while open.
    Panel(PanelSide),
    /// A wall clock: the recently closed sessions.
    WallClock,
}

/// The outline's height for its width: a window's shape, wider than tall.
const PANEL_ASPECT: f32 = 0.8;
/// How much of the outline's width the panel part takes.
const PANEL_SHARE: f32 = 0.38;
/// The clock face's radius for the icon size.
const CLOCK_RADIUS_SHARE: f32 = 0.46;
/// Each hand's length as a share of the face's radius.
const CLOCK_MINUTE_HAND: f32 = 0.62;
const CLOCK_HOUR_HAND: f32 = 0.46;

/// A panel toggle's shapes: the window outline, the line where the panel
/// ends, and the panel part filled while open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PanelIcon {
    pub(super) frame: Rect,
    pub(super) divider: [Pos2; 2],
    pub(super) fill: Option<Rect>,
    /// The fill's corners: rounded only where they meet the outline's.
    pub(super) fill_corners: CornerRadius,
}

impl PanelIcon {
    /// The icon `size` wide, centred on `center`, its outline on whole
    /// pixels at `pixels_per_point` so the strokes stay sharp.
    pub(super) fn new(
        center: Pos2,
        size: f32,
        side: PanelSide,
        open: bool,
        pixels_per_point: f32,
    ) -> Self {
        let frame = Rect::from_center_size(center, vec2(size, size * PANEL_ASPECT))
            .round_to_pixels(pixels_per_point);
        let panel_w = (frame.width() * PANEL_SHARE).round_to_pixels(pixels_per_point);
        let x = match side {
            PanelSide::Left => frame.min.x + panel_w,
            PanelSide::Right => frame.max.x - panel_w,
        };
        let panel = match side {
            PanelSide::Left => Rect::from_min_max(frame.min, pos2(x, frame.max.y)),
            PanelSide::Right => Rect::from_min_max(pos2(x, frame.min.y), frame.max),
        };
        let r = theme::R_SM;
        let fill_corners = match side {
            PanelSide::Left => CornerRadius {
                nw: r,
                sw: r,
                ne: 0,
                se: 0,
            },
            PanelSide::Right => CornerRadius {
                nw: 0,
                sw: 0,
                ne: r,
                se: r,
            },
        };
        Self {
            frame,
            divider: [pos2(x, frame.min.y), pos2(x, frame.max.y)],
            fill: open.then_some(panel),
            fill_corners,
        }
    }

    fn paint(&self, painter: &Painter, color: egui::Color32) {
        let stroke = Stroke::new(theme::ICON_STROKE, color);
        if let Some(fill) = self.fill {
            painter.rect_filled(fill, self.fill_corners, color);
        }
        painter.rect_stroke(self.frame, theme::R_SM, stroke, StrokeKind::Inside);
        painter.line_segment(self.divider, stroke);
    }
}

/// A wall clock: its face and two hands, the minute hand at 12 and the
/// hour hand at 3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ClockIcon {
    pub(super) center: Pos2,
    pub(super) radius: f32,
    pub(super) minute_tip: Pos2,
    pub(super) hour_tip: Pos2,
}

impl ClockIcon {
    pub(super) fn new(center: Pos2, size: f32) -> Self {
        let radius = size * CLOCK_RADIUS_SHARE;
        Self {
            center,
            radius,
            minute_tip: center - vec2(0.0, radius * CLOCK_MINUTE_HAND),
            hour_tip: center + vec2(radius * CLOCK_HOUR_HAND, 0.0),
        }
    }

    fn paint(&self, painter: &Painter, color: egui::Color32) {
        let stroke = Stroke::new(theme::ICON_STROKE, color);
        // Inside the icon's box: the stroke is centred on the radius.
        painter.circle_stroke(self.center, self.radius - theme::ICON_STROKE * 0.5, stroke);
        painter.line_segment([self.center, self.minute_tip], stroke);
        painter.line_segment([self.center, self.hour_tip], stroke);
    }
}

impl ButtonIcon {
    /// Draw the icon `size` wide, centred on `center`; `open` = its view is
    /// showing (a panel icon fills its panel part).
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 25")]
    pub(super) fn paint(
        self,
        painter: &Painter,
        center: Pos2,
        size: f32,
        color: egui::Color32,
        open: bool,
    ) {
        match self {
            Self::Glyph(glyph) => {
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(size),
                    color,
                );
            }
            Self::Panel(side) => {
                PanelIcon::new(center, size, side, open, painter.pixels_per_point())
                    .paint(painter, color);
            }
            Self::WallClock => ClockIcon::new(center, size).paint(painter, color),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f32 = theme::ICON_MD;
    const CENTER: Pos2 = pos2(100.0, 14.0);

    fn panel(side: PanelSide, open: bool) -> PanelIcon {
        PanelIcon::new(CENTER, SIZE, side, open, 2.0)
    }

    /// Open, the part where the panel is is filled; hidden, only the
    /// outline and its divider are drawn: the state is in the icon.
    #[test]
    fn a_panel_icon_fills_its_panel_only_while_open() {
        for side in [PanelSide::Left, PanelSide::Right] {
            let open = panel(side, true);
            let shut = panel(side, false);
            assert!(open.fill.is_some(), "{side:?}");
            assert_eq!(shut.fill, None, "{side:?}");
            assert_eq!(open.frame, shut.frame);
            assert_eq!(open.divider, shut.divider);
        }
    }

    /// The filled part is on the panel's side of the divider, against the
    /// outline's edge on that side.
    #[test]
    fn the_fill_sits_on_the_panels_own_side() {
        let left = panel(PanelSide::Left, true);
        let fill = left.fill.unwrap();
        assert_eq!(fill.min.x, left.frame.min.x);
        assert_eq!(fill.max.x, left.divider[0].x);
        assert!(fill.center().x < left.frame.center().x);

        let right = panel(PanelSide::Right, true);
        let fill = right.fill.unwrap();
        assert_eq!(fill.max.x, right.frame.max.x);
        assert_eq!(fill.min.x, right.divider[0].x);
        assert!(fill.center().x > right.frame.center().x);
    }

    /// Left and right are mirror images: same outline, panels the same width.
    #[test]
    fn left_and_right_panel_icons_mirror_each_other() {
        let (l, r) = (panel(PanelSide::Left, true), panel(PanelSide::Right, true));
        assert_eq!(l.frame, r.frame);
        assert_eq!(l.fill.unwrap().width(), r.fill.unwrap().width());
        assert_eq!(l.fill_corners.nw, theme::R_SM);
        assert_eq!(l.fill_corners.ne, 0);
        assert_eq!(r.fill_corners.ne, theme::R_SM);
        assert_eq!(r.fill_corners.nw, 0);
    }

    /// The outline lands on whole pixels (sharp strokes) and stays about the
    /// icon's size, wider than tall, at every display scale.
    #[test]
    fn the_panel_outline_is_pixel_aligned_and_icon_sized() {
        for ppp in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let icon = PanelIcon::new(pos2(100.3, 14.7), SIZE, PanelSide::Left, true, ppp);
            for v in [icon.frame.min.x, icon.frame.max.x, icon.divider[0].x] {
                let px = v * ppp;
                assert!((px - px.round()).abs() < 1e-3, "{v} at {ppp}");
            }
            assert!((icon.frame.width() - SIZE).abs() <= 1.0, "at {ppp}");
            assert!(icon.frame.width() > icon.frame.height(), "at {ppp}");
            let panel_w = icon.fill.unwrap().width();
            assert!(
                panel_w > 0.0 && panel_w < icon.frame.width() / 2.0,
                "at {ppp}"
            );
        }
    }

    /// The clock's face fits the icon's box and both hands stay inside it:
    /// minute hand up, hour hand right, the longer one the minute hand.
    #[test]
    fn the_clock_hands_point_to_twelve_and_three_inside_the_face() {
        let c = ClockIcon::new(CENTER, SIZE);
        assert!(c.radius * 2.0 <= SIZE);
        for tip in [c.minute_tip, c.hour_tip] {
            assert!(tip.distance(c.center) < c.radius - theme::ICON_STROKE);
        }
        assert_eq!(c.minute_tip.x, c.center.x);
        assert!(c.minute_tip.y < c.center.y);
        assert_eq!(c.hour_tip.y, c.center.y);
        assert!(c.hour_tip.x > c.center.x);
        assert!(c.minute_tip.distance(c.center) > c.hour_tip.distance(c.center));
    }

    /// Every face paints something, open or not.
    #[test]
    fn every_icon_paints_shapes() {
        let ctx = egui::Context::default();
        let frame = |paint: &dyn Fn(&Painter)| {
            crate::egui_test_frames::run_ui(&ctx, egui::RawInput::default(), |ui| {
                paint(ui.painter())
            })
            .shapes
            .len()
        };
        let empty = frame(&|_| {});
        for icon in [
            ButtonIcon::Glyph("⚙"),
            ButtonIcon::Panel(PanelSide::Left),
            ButtonIcon::Panel(PanelSide::Right),
            ButtonIcon::WallClock,
        ] {
            for open in [false, true] {
                let shapes =
                    frame(&|painter| icon.paint(painter, CENTER, SIZE, egui::Color32::WHITE, open))
                        - empty;
                assert!(shapes > 0, "{icon:?} open={open}");
                if let ButtonIcon::Panel(_) = icon {
                    // Outline + divider, and the fill while open.
                    assert_eq!(shapes, if open { 3 } else { 2 }, "{icon:?}");
                }
            }
        }
    }
}
