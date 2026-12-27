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
            let outside = ui.interact(window, id.with("_dim_click"), egui::Sense::click());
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

    let area = egui::Area::new(id.with("_dialog")).order(egui::Order::Foreground);
    let area = match place {
        OverlayPlace::Center => area.anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO),
        OverlayPlace::Top { width } => area.fixed_pos(egui::pos2(
            window.center().x - width / 2.0,
            window.min.y + theme::DIALOG_TOP_OFFSET,
        )),
    };
    // Directly above its dimmed background, wherever that is: a click on
    // either never puts the one over the other, nor over an open menu.
    ctx.set_sublayer(dim_layer, area.layer());
    area.show(ctx, |ui| add_contents(ui, &OverlayKeys { ctx, id }));
    close
}

/// The widget of overlay `id` that had the keyboard last.
#[derive(Clone, Copy)]
struct LastInside(egui::Id);

/// While overlay `id` is the top one, Tab and the arrow keys move only among
/// its widgets, and what had the keyboard when it opened gives it up:
/// otherwise a text box behind it would go on being typed in.
fn keep_keyboard_inside(ctx: &egui::Context, id: egui::Id, dim_layer: egui::LayerId) {
    let opened_now = super::just_shown(ctx, id.with("keyboard"));
    if !is_top_overlay(ctx, id) {
        return;
    }
    ctx.memory_mut(|m| m.set_modal_layer(dim_layer));

    let slot = id.with("last_inside").with(ctx.viewport_id());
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
    let last_inside = ctx
        .data(|data| data.get_temp::<LastInside>(slot))
        .filter(|last| !opened_now && ctx.read_response(last.0).is_some());
    ctx.memory_mut(|m| match last_inside {
        Some(LastInside(inside)) => m.request_focus(inside),
        None => m.surrender_focus(focused),
    });
}
