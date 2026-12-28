//! The lines that part two areas and are dragged to resize them. They only
//! report the drag: what it resizes, and what a right-click offers, is the
//! caller's.

use crate::theme;

/// How much of a panel divider's width its line takes.
const PANEL_LINE_SHARE: f32 = 0.6;
/// Under this share of the fade the grab dots are not painted.
const DOTS_SEEN: f32 = 0.01;
/// The grab dots, in gaps from the middle of the line.
const DOT_STEPS: [f32; 3] = [-1.0, 0.0, 1.0];

/// The axis a divider moves along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Left and right: an upright line between two areas side by side.
    X,
    /// Up and down: a level line between one area and the one under it.
    Y,
}

impl Axis {
    fn along(self, p: egui::Pos2) -> f32 {
        match self {
            Axis::X => p.x,
            Axis::Y => p.y,
        }
    }

    fn cursor(self) -> egui::CursorIcon {
        match self {
            Axis::X => egui::CursorIcon::ResizeHorizontal,
            Axis::Y => egui::CursorIcon::ResizeVertical,
        }
    }
}

pub struct DividerResponse {
    /// Takes clicks too, for a context menu of the caller's.
    pub response: egui::Response,
    /// Whether that menu was open when this was drawn.
    pub menu_open: bool,
    /// While dragged: where along its axis the middle of the line is to go,
    /// so that the spot it was grabbed at stays under the pointer.
    pub dragged_to: Option<f32>,
}

/// The divider between two parts of the window: a line along the whole of
/// its rectangle, which lights and shows grab dots under the pointer and
/// while its menu is open, and thickens while dragged.
#[must_use]
pub struct Divider {
    id: egui::Id,
    axis: Axis,
}

impl Divider {
    pub fn new(id: egui::Id, axis: Axis) -> Self {
        Self { id, axis }
    }

    pub fn show(self, ui: &mut egui::Ui, rect: egui::Rect) -> DividerResponse {
        let Self { id, axis } = self;
        let response = ui.interact(rect, id, egui::Sense::CLICK | egui::Sense::DRAG);
        let menu = egui::Popup::default_response_id(&response);
        let menu_open = egui::Popup::is_id_open(ui.ctx(), menu);
        let is_active = response.dragged() || response.hovered() || menu_open;
        let ctx = ui.ctx();
        let lit = ctx.animate_bool_with_time(id.with("anim"), is_active, theme::ANIM_FAST);
        let held =
            ctx.animate_bool_with_time(id.with("drag"), response.dragged(), theme::ANIM_FAST);
        paint_full(ui.painter(), rect, axis, lit, held);

        // A drag is only reported past egui's threshold (the divider also
        // takes clicks), so adding up deltas would leave it behind: it goes
        // where the pointer is, held where it was pressed.
        let grab_id = id.with("grab");
        if response.drag_started() {
            let pressed_at = ui.input(|i| i.pointer.press_origin());
            let offset = pressed_at.map_or(0.0, |p| axis.along(p) - axis.along(rect.center()));
            ui.data_mut(|d| d.insert_temp(grab_id, offset));
        }
        let pointer = response
            .interact_pointer_pos()
            .filter(|_| response.dragged());
        let dragged_to =
            pointer.map(|p| axis.along(p) - ui.data(|d| d.get_temp::<f32>(grab_id)).unwrap_or(0.0));

        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(axis.cursor());
        }
        DividerResponse {
            response,
            menu_open,
            dragged_to,
        }
    }
}

/// `lit` and `held` are how far the fades to lit and to dragged have got.
fn paint_full(painter: &egui::Painter, rect: egui::Rect, axis: Axis, lit: f32, held: f32) {
    let t = theme::active();
    let width = theme::STROKE_THIN + (theme::STROKE_MEDIUM - theme::STROKE_THIN) * held;
    let colour = theme::lerp_color(t.border_subtle, t.border_focus, lit);
    let center = rect.center();
    let ends = match axis {
        Axis::X => [
            egui::pos2(center.x, rect.min.y),
            egui::pos2(center.x, rect.max.y),
        ],
        Axis::Y => [
            egui::pos2(rect.min.x, center.y),
            egui::pos2(rect.max.x, center.y),
        ],
    };
    painter.line_segment(ends, egui::Stroke::new(width, colour));
    if lit <= DOTS_SEEN {
        return;
    }
    let dot_colour = theme::lerp_color(
        egui::Color32::TRANSPARENT,
        theme::lerp_color(t.overlay0, t.fg_secondary, lit),
        lit,
    );
    for step in DOT_STEPS {
        let offset = step * theme::DOT_GAP;
        let dot = match axis {
            Axis::X => egui::pos2(center.x, center.y + offset),
            Axis::Y => egui::pos2(center.x + offset, center.y),
        };
        painter.circle_filled(dot, theme::DOT_R, dot_colour);
    }
}

/// The divider inside a side panel: a short level line, dragged up and
/// down. `Response::drag_delta()` says how far it went.
#[must_use]
pub struct PanelDivider {
    id: egui::Id,
}

impl PanelDivider {
    pub fn new(id: egui::Id) -> Self {
        Self { id }
    }

    pub fn show(self, ui: &mut egui::Ui, rect: egui::Rect) -> egui::Response {
        let response = ui.interact(rect, self.id, egui::Sense::DRAG);
        let is_active = response.hovered() || response.dragged();
        if is_active {
            ui.ctx().set_cursor_icon(Axis::Y.cursor());
        }
        let lit =
            ui.ctx()
                .animate_bool_with_time(self.id.with("anim"), is_active, theme::ANIM_FAST);
        let t = theme::active();
        let colour = theme::lerp_color(t.border_subtle, t.border_focus, lit);
        let half = rect.width() * PANEL_LINE_SHARE / 2.0;
        let center = rect.center();
        ui.painter().line_segment(
            [
                egui::pos2(center.x - half, center.y),
                egui::pos2(center.x + half, center.y),
            ],
            egui::Stroke::new(theme::STROKE_THIN, colour),
        );
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::{app_context, assert_draws_like};

    /// Enough for the fades to be over.
    const SETTLE_FRAMES: usize = 30;

    fn id() -> egui::Id {
        egui::Id::unique("divider_under_test")
    }

    fn area() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(40.0, 30.0), egui::vec2(200.0, 8.0))
    }

    fn area_of(axis: Axis) -> egui::Rect {
        match axis {
            Axis::Y => area(),
            Axis::X => egui::Rect::from_min_size(egui::pos2(40.0, 30.0), egui::vec2(4.0, 200.0)),
        }
    }

    /// The panel divider as `drag_divider` and the notes' one drew it.
    fn panel_reference(ui: &mut egui::Ui) -> egui::Response {
        let t = theme::active();
        let response = ui.interact(area(), id(), egui::Sense::DRAG);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let lit = ui.ctx().animate_bool_with_time(
            id().with("reference"),
            response.hovered() || response.dragged(),
            0.12,
        );
        let colour = theme::lerp_color(t.border_subtle, t.border_focus, lit);
        let w = area().width() * 0.6;
        let x = area().center().x - w * 0.5;
        let y = area().center().y;
        ui.painter().line_segment(
            [egui::pos2(x, y), egui::pos2(x + w, y)],
            egui::Stroke::new(1.0_f32, colour),
        );
        response
    }

    /// The split divider as `app/ui/split_divider.rs` drew it.
    fn split_reference(ui: &mut egui::Ui, axis: Axis) -> egui::Response {
        let t = theme::active();
        let rect = area_of(axis);
        let response = ui.interact(rect, id(), egui::Sense::CLICK | egui::Sense::DRAG);
        let menu_open =
            egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
        let active = response.dragged() || response.hovered() || menu_open;
        let lit = ui
            .ctx()
            .animate_bool_with_time(id().with("lit"), active, 0.12);
        let held = ui
            .ctx()
            .animate_bool_with_time(id().with("held"), response.dragged(), 0.12);
        let stroke = egui::Stroke::new(
            1.0 + 0.5 * held,
            theme::lerp_color(t.border_subtle, t.border_focus, lit),
        );
        let c = rect.center();
        let ends = if axis == Axis::X {
            [egui::pos2(c.x, rect.min.y), egui::pos2(c.x, rect.max.y)]
        } else {
            [egui::pos2(rect.min.x, c.y), egui::pos2(rect.max.x, c.y)]
        };
        ui.painter().line_segment(ends, stroke);
        if lit > 0.01 {
            let dot = theme::lerp_color(
                egui::Color32::TRANSPARENT,
                theme::lerp_color(t.overlay0, t.fg_secondary, lit),
                lit,
            );
            for i in [-4.5_f32, 0.0, 4.5] {
                let at = if axis == Axis::X {
                    egui::pos2(c.x, c.y + i)
                } else {
                    egui::pos2(c.x + i, c.y)
                };
                ui.painter().circle_filled(at, 1.5, dot);
            }
        }
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if axis == Axis::X {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::ResizeVertical
            });
        }
        response
    }

    fn button(at: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// What is drawn and the pointer after `events`, a frame each, then
    /// rest.
    fn after(
        events: &[egui::Event],
        mut draw: impl FnMut(&mut egui::Ui),
    ) -> (Vec<egui::epaint::ClippedShape>, egui::CursorIcon) {
        let ctx = app_context();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, &mut draw)
        };
        frame(Vec::new());
        for event in events {
            frame(vec![event.clone()]);
        }
        let mut last = frame(Vec::new());
        for _ in 0..SETTLE_FRAMES {
            last = frame(Vec::new());
        }
        (last.shapes, last.platform_output.cursor_icon)
    }

    /// Held with the button down, away from where it was pressed.
    fn drag(rect: egui::Rect) -> Vec<egui::Event> {
        let from = rect.center();
        vec![
            egui::Event::PointerMoved(from),
            button(from, egui::PointerButton::Primary, true),
            egui::Event::PointerMoved(from + egui::vec2(30.0, 30.0)),
        ]
    }

    #[test]
    fn the_panel_divider_draws_as_what_it_replaced() {
        let ours = |ui: &mut egui::Ui| PanelDivider::new(id()).show(ui, area());
        assert_draws_like(ours, panel_reference);
        let dragged = after(&drag(area()), |ui| {
            ours(ui);
        });
        let expected = after(&drag(area()), |ui| {
            panel_reference(ui);
        });
        assert_eq!(dragged, expected);
        assert_eq!(dragged.1, egui::CursorIcon::ResizeVertical);
    }

    #[test]
    fn the_split_divider_draws_as_what_it_replaced() {
        for axis in [Axis::X, Axis::Y] {
            let rect = area_of(axis);
            let ours = |ui: &mut egui::Ui| Divider::new(id(), axis).show(ui, rect).response;
            let theirs = |ui: &mut egui::Ui| split_reference(ui, axis);
            assert_draws_like(ours, theirs);
            let right_click = [
                egui::Event::PointerMoved(rect.center()),
                button(rect.center(), egui::PointerButton::Secondary, true),
                button(rect.center(), egui::PointerButton::Secondary, false),
                egui::Event::PointerMoved(egui::pos2(300.0, 300.0)),
            ];
            let dragged = drag(rect);
            for events in [&dragged[..], &right_click[..]] {
                let got = after(events, |ui| {
                    ours(ui).context_menu(|ui| {
                        ui.label("Flip");
                    });
                });
                let expected = after(events, |ui| {
                    theirs(ui).context_menu(|ui| {
                        ui.label("Flip");
                    });
                });
                assert_eq!(got, expected, "{axis:?} {}", events.len());
            }
        }
    }

    /// What it says of a drag, along its own axis only.
    #[test]
    fn a_drag_says_where_the_line_is_to_go() {
        for axis in [Axis::X, Axis::Y] {
            let rect = area_of(axis);
            let ctx = app_context();
            let from = rect.center() + egui::vec2(1.0, 1.0);
            let mut said = None;
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                run_ui(&ctx, input, |ui| {
                    said = Divider::new(id(), axis).show(ui, rect).dragged_to;
                });
                said
            };
            frame(vec![egui::Event::PointerMoved(from)]);
            assert_eq!(
                frame(vec![button(from, egui::PointerButton::Primary, true)]),
                None
            );
            let to = from + egui::vec2(50.0, 70.0);
            frame(vec![egui::Event::PointerMoved(to)]);
            let said = frame(Vec::new()).expect("dragged");
            assert_eq!(said, axis.along(to) - 1.0, "{axis:?}");
        }
    }

    #[test]
    fn a_disabled_divider_keeps_the_arrow_and_reports_nothing() {
        let hover = [egui::Event::PointerMoved(area().center())];
        for split in [false, true] {
            let (_, pointer) = after(&hover, |ui| {
                ui.add_enabled_ui(false, |ui| {
                    if split {
                        Divider::new(id(), Axis::Y).show(ui, area());
                    } else {
                        PanelDivider::new(id()).show(ui, area());
                    }
                });
            });
            assert_eq!(pointer, egui::CursorIcon::Default, "split: {split}");
        }
    }
}
