//! What every dialog and picker is drawn on: the window behind it dimmed and
//! out of reach, the keyboard kept inside, the one opened last on top.
//!
//! Both layers are on egui's `Foreground`, where its menus and drop-downs
//! open too, so one opened from a dialog is drawn over it.

use super::overlay_keys::{escape_closes, is_top_overlay};
use crate::theme;

/// Room left between an overlay and the window's edges.
const OVERLAY_EDGE_GAP: f32 = theme::SP_4;

#[derive(Clone, Copy)]
pub enum OverlayPlace {
    Center,
    /// Below the title bar, for lists that grow and shrink while typing.
    Top {
        width: f32,
    },
}

/// How the user asked for an overlay to close.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CloseRequest {
    Escape,
    ClickOutside,
}

/// The keys of an overlay: none while another is open on top of it.
pub struct OverlayKeys<'a> {
    ctx: &'a egui::Context,
    id: egui::Id,
}

impl OverlayKeys<'_> {
    pub fn on_top(&self) -> bool {
        is_top_overlay(self.ctx, self.id)
    }

    /// Whether `key` was pressed for this overlay, using it up if so.
    pub fn take(&self, modifiers: egui::Modifiers, key: egui::Key) -> bool {
        self.on_top() && self.ctx.input_mut(|i| i.consume_key(modifiers, key))
    }
}

/// The most room an overlay has in the window.
pub fn overlay_room(ctx: &egui::Context) -> egui::Vec2 {
    (ctx.content_rect().size() - egui::Vec2::splat(2.0 * OVERLAY_EDGE_GAP)).max(egui::Vec2::ZERO)
}

/// Draws the overlay `id`. Returns whether it is to close; a click outside it
/// asks for that only where `closes_on_click_outside`.
pub fn overlay(
    ctx: &egui::Context,
    id: egui::Id,
    place: OverlayPlace,
    closes_on_click_outside: bool,
    add_contents: impl FnOnce(&mut egui::Ui, &OverlayKeys<'_>),
) -> Option<CloseRequest> {
    let window = ctx.content_rect();
    // First, so that an open menu or drop-down of the contents still sees the
    // Escape that closes it and only it.
    let mut close = escape_closes(ctx, id).then_some(CloseRequest::Escape);

    let dim = egui::Area::new(id.with("_dim"))
        .fixed_pos(window.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Clicked, but no stop of the Tab key.
            let outside = ui.interact(window, id.with("_dim_click"), egui::Sense::CLICK);
            if closes_on_click_outside && outside.clicked() {
                close = Some(CloseRequest::ClickOutside);
            }
            ui.painter().rect_filled(
                window,
                0.0,
                egui::Color32::from_black_alpha(theme::ALPHA_OVERLAY_DIM),
            );
        });
    let dim_layer = dim.response.layer_id;
    keep_keyboard_inside(ctx, id, dim_layer);

    let place_slot = id.with("_placed_for");
    let placed_for: Option<PlacedFor> = ctx.data(|data| data.get_temp(place_slot));
    let area = egui::Area::new(id.with("_dialog")).order(egui::Order::Foreground);
    let area = match place {
        OverlayPlace::Center => match placed_for {
            Some(PlacedFor(size)) => area.fixed_pos(window.center() - size / 2.0),
            // egui places it as soon as it knows its size.
            None => area.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO),
        },
        OverlayPlace::Top { width } => area.fixed_pos(egui::pos2(
            window.center().x - width / 2.0,
            window.min.y + theme::DIALOG_TOP_OFFSET,
        )),
    };
    // Directly above its dimmed background, wherever that is: a click on
    // either never puts the one over the other, nor over an open menu.
    ctx.set_sublayer(dim_layer, area.layer());
    let area_id = area.layer().id;
    area.show(ctx, |ui| add_contents(ui, &OverlayKeys { ctx, id }));
    let size = egui::AreaState::load(ctx, area_id).and_then(|area| area.size);
    let has_changed = |size: &egui::Vec2| {
        placed_for.is_none_or(|PlacedFor(old)| (*size - old).abs().max_elem() > same_size(ctx))
    };
    let is_centered = matches!(place, OverlayPlace::Center);
    if let Some(size) = size.filter(|size| is_centered && has_changed(size)) {
        ctx.data_mut(|data| data.insert_temp(place_slot, PlacedFor(size)));
        ctx.request_repaint();
    }
    close
}

/// The size a centered overlay was put in the middle for.
#[derive(Clone, Copy)]
struct PlacedFor(egui::Vec2);

/// Sizes no more than this apart are the same: where its contents fall on
/// the pixels, and with it its size, depends on its place. Following that
/// would move it back and forth without end.
fn same_size(ctx: &egui::Context) -> f32 {
    const PIXELS: f32 = 1.5;
    PIXELS / ctx.pixels_per_point()
}

/// The widget of overlay `id` that had the keyboard last.
#[derive(Clone, Copy)]
struct LastInside(egui::Id);

/// While overlay `id` is the top one, Tab and the arrow keys move only among
/// its widgets, and what had the keyboard when it opened gives it up:
/// otherwise a text box behind it would go on being typed in. Once one on top
/// of it is closed, its own widget has the keyboard again.
fn keep_keyboard_inside(ctx: &egui::Context, id: egui::Id, dim_layer: egui::LayerId) {
    let opened_now = super::just_shown(ctx, id.with("keyboard"));
    if !is_top_overlay(ctx, id) {
        return;
    }
    ctx.memory_mut(|m| m.set_modal_layer(dim_layer));

    let slot = id.with("last_inside").with(ctx.viewport_id());
    if opened_now {
        ctx.data_mut(|data| data.remove::<LastInside>(slot));
    }
    let last_inside = ctx
        .data(|data| data.get_temp::<LastInside>(slot))
        .filter(|last| ctx.read_response(last.0).is_some());
    let on_top_again = super::just_shown(ctx, id.with("on_top"));
    if let Some(LastInside(inside)) = last_inside.filter(|_| on_top_again) {
        ctx.memory_mut(|m| m.request_focus(inside));
        return;
    }
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return;
    };
    // egui's arrow keys go to the nearest widget, also one behind.
    let is_behind = ctx
        .read_response(focused)
        .is_some_and(|widget| !ctx.memory(|m| m.is_above_modal_layer(widget.layer_id)));
    if !opened_now && !is_behind {
        ctx.data_mut(|data| data.insert_temp(slot, LastInside(focused)));
        return;
    }
    if opened_now {
        super::keyboard_return::remember_keyboard_before(ctx, focused);
    }
    ctx.memory_mut(|m| match last_inside {
        Some(LastInside(inside)) => m.request_focus(inside),
        None => m.surrender_focus(focused),
    });
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{click_at, key_pressed, run_ui};

    /// A window with a text box and, `over` it, an overlay with two buttons.
    struct Window {
        ctx: egui::Context,
        behind: egui::Id,
        buttons: [egui::Id; 2],
        inside: egui::Rect,
    }

    impl Window {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                behind: egui::Id::NULL,
                buttons: [egui::Id::NULL; 2],
                inside: egui::Rect::NOTHING,
            }
        }

        fn frame(
            &mut self,
            input: egui::RawInput,
            over: bool,
            closes_on_click_outside: bool,
        ) -> Option<CloseRequest> {
            let mut close = None;
            let ctx = self.ctx.clone();
            run_ui(&ctx, input, |ui| {
                self.behind = ui.text_edit_singleline(&mut String::new()).id;
                if !over {
                    return;
                }
                let id = egui::Id::unique("overlay");
                let place = OverlayPlace::Center;
                close = overlay(ui.ctx(), id, place, closes_on_click_outside, |ui, _| {
                    let buttons = [ui.button("Yes"), ui.button("No")];
                    self.inside = buttons[0].rect;
                    self.buttons = buttons.map(|b| b.id);
                });
            });
            close
        }

        fn key(&mut self, key: egui::Key) -> Option<CloseRequest> {
            let input = egui::RawInput {
                events: vec![key_pressed(key)],
                ..Default::default()
            };
            self.frame(input, true, true)
        }

        fn rest(&mut self, over: bool) {
            for _ in 0..3 {
                assert_eq!(self.frame(Default::default(), over, true), None);
            }
        }

        fn focused(&self) -> Option<egui::Id> {
            self.ctx.memory(|m| m.focused())
        }
    }

    #[test]
    fn a_text_box_behind_gives_the_keyboard_up() {
        let mut window = Window::new();
        window.rest(false);
        window.ctx.memory_mut(|m| m.request_focus(window.behind));
        window.rest(false);
        assert_eq!(window.focused(), Some(window.behind));
        window.rest(true);
        assert_eq!(window.focused(), None);
    }

    /// The bug: after the window was resized its dialog stayed beside the
    /// middle until the mouse moved.
    #[test]
    fn a_dialog_with_another_size_is_put_back_in_the_middle() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("overlay");
        let frame = |width: f32| {
            let mut drawn = egui::Rect::NOTHING;
            let output = run_ui(&ctx, Default::default(), |ui| {
                overlay(ui.ctx(), id, OverlayPlace::Center, true, |ui, _| {
                    ui.set_width(width);
                    drawn = ui.allocate_space(egui::vec2(width, 50.0)).1;
                });
            });
            let main = &output.viewport_output[&egui::ViewportId::ROOT];
            (drawn.center().x, main.repaint_delay.is_zero())
        };
        for _ in 0..60 {
            frame(400.0);
        }
        let (middle, wants_another) = frame(400.0);
        assert!(!wants_another, "at rest");
        for width in [200.0, 300.0] {
            assert!(frame(width).1, "asks for the frame that moves it");
            assert!((frame(width).0 - middle).abs() < 1.0);
        }
    }

    /// The bug: zoomed out, the shortcut sheet went to and fro, a pixel wider
    /// in the one place than in the other.
    #[test]
    fn a_dialog_whose_size_depends_on_its_place_comes_to_rest() {
        let ctx = egui::Context::default();
        let mut places = Vec::new();
        for _ in 0..60 {
            let _ = run_ui(&ctx, Default::default(), |ui| {
                let id = egui::Id::unique("overlay");
                overlay(ui.ctx(), id, OverlayPlace::Center, true, |ui, _| {
                    let left = ui.max_rect().left();
                    let middle = ui.ctx().content_rect().center().x;
                    let more = if left > middle - 150.5 { 1.4 } else { 0.0 };
                    ui.allocate_space(egui::vec2(300.0 + more, 50.0));
                    places.push(left);
                });
            });
        }
        let at_rest = &places[places.len() - 10..];
        assert!(at_rest.iter().all(|at| *at == at_rest[0]), "{at_rest:?}");
    }

    #[test]
    fn tab_and_the_arrows_stay_inside() {
        let mut window = Window::new();
        window.rest(true);
        let mut reached = std::collections::HashSet::new();
        let keys = [egui::Key::Tab, egui::Key::ArrowUp, egui::Key::ArrowLeft];
        for key in keys.into_iter().cycle().take(12) {
            window.key(key);
            window.rest(true);
            reached.extend(window.focused());
        }
        assert_eq!(reached, window.buttons.into());
    }

    #[test]
    fn a_click_outside_closes_only_where_it_may() {
        let mut window = Window::new();
        window.rest(true);
        let outside = click_at(egui::pos2(5.0, 200.0));
        let closed = window.frame(outside.clone(), true, true);
        assert_eq!(closed, Some(CloseRequest::ClickOutside));
        assert_eq!(window.frame(outside, true, false), None);
        let inside = click_at(window.inside.center());
        assert_eq!(window.frame(inside, true, true), None);
        assert_eq!(window.key(egui::Key::Escape), Some(CloseRequest::Escape));
    }
}
