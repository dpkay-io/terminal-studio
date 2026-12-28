//! What the specimens share: what each call gives back as the thing to point
//! at, the values kept between frames, and the room for what is painted.

use std::sync::Arc;

use crate::ui_kit::{
    DividerResponse, SearchFieldResponse, SectionHeaderResponse, TabStripResponse,
};

/// What a component's call gives back, as the widget a pose is done to.
pub(super) trait Shown {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response;
}

impl Shown for egui::Response {
    fn shown(self, _: &mut egui::Ui) -> egui::Response {
        self
    }
}

impl Shown for egui::RichText {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        ui.label(self)
    }
}

impl Shown for Arc<egui::Galley> {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        ui.label(self)
    }
}

impl Shown for (Arc<egui::Galley>, bool) {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        ui.label(self.0)
    }
}

/// The collapse arrow where there is one, else the title.
impl Shown for SectionHeaderResponse {
    fn shown(self, _: &mut egui::Ui) -> egui::Response {
        self.collapse.unwrap_or(self.title)
    }
}

impl<const N: usize> Shown for TabStripResponse<N> {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        let first = self.tabs.into_iter().flatten().next();
        first.unwrap_or_else(|| ui.response())
    }
}

impl Shown for Option<egui::Response> {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        self.unwrap_or_else(|| ui.response())
    }
}

impl Shown for DividerResponse {
    fn shown(self, _: &mut egui::Ui) -> egui::Response {
        self.response
    }
}

impl Shown for SearchFieldResponse {
    fn shown(self, _: &mut egui::Ui) -> egui::Response {
        self.response
    }
}

impl<R> Shown for egui::scroll_area::ScrollAreaOutput<R> {
    fn shown(self, ui: &mut egui::Ui) -> egui::Response {
        ui.interact(self.inner_rect, self.id, egui::Sense::hover())
    }
}

/// A specimen: its state, its pose and the call that draws it, written once.
/// With `name = value` the call gets `name`, a `&mut` to a value that is
/// kept from frame to frame.
macro_rules! specimen {
    ($state:literal, $pose:ident, |$ui:ident| $call:expr) => {
        Specimen {
            state: $state,
            pose: Pose::$pose,
            call: stringify!($call),
            draw: |$ui| Shown::shown($call, $ui),
        }
    };
    ($state:literal, $pose:ident, $value:ident = $initial:expr, |$ui:ident| $call:expr) => {
        Specimen {
            state: $state,
            pose: Pose::$pose,
            call: stringify!($call),
            draw: |ui| {
                crate::ui_kit::gallery::shown::kept(
                    ui,
                    || $initial,
                    |$ui, $value| Shown::shown($call, $ui),
                )
            },
        }
    };
}
pub(super) use specimen;

/// Runs `draw` with the value this specimen keeps.
pub(super) fn kept<T: Clone + Send + Sync + 'static, R>(
    ui: &mut egui::Ui,
    initial: impl FnOnce() -> T,
    draw: impl FnOnce(&mut egui::Ui, &mut T) -> R,
) -> R {
    let id = ui.scope_id().with("kept");
    let mut value = ui.data(|data| data.get_temp(id)).unwrap_or_else(initial);
    let drawn = draw(ui, &mut value);
    ui.data_mut(|data| data.insert_temp(id, value));
    drawn
}

/// A place of that size, for what is painted into a rectangle.
pub(super) fn room(ui: &mut egui::Ui, width: f32, height: f32) -> egui::Response {
    ui.allocate_response(egui::vec2(width, height), egui::Sense::hover())
}

/// Draws what is painted into a rectangle in one of that size, with an id of
/// its own.
pub(super) fn placed<R>(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    draw: impl FnOnce(&mut egui::Ui, egui::Rect, egui::Id) -> R,
) -> R {
    let place = room(ui, width, height);
    draw(ui, place.rect, place.id.with("placed"))
}

/// Leaves what is drawn after it too little room for its words.
pub(super) fn narrow(ui: &mut egui::Ui) -> &mut egui::Ui {
    const NARROW_W: f32 = 120.0;
    ui.set_max_width(NARROW_W);
    ui
}

/// A button that opens an overlay, which stays until `show` says it is to
/// close.
pub(super) fn opened(
    ui: &mut egui::Ui,
    show: impl FnOnce(&egui::Context, egui::Id) -> bool,
) -> egui::Response {
    let id = ui.scope_id().with("open");
    let button = crate::ui_kit::Button::new("Open").show(ui);
    let mut is_open = button.clicked() || ui.data(|data| data.get_temp(id)).unwrap_or(false);
    if is_open && show(ui.ctx(), id) {
        is_open = false;
    }
    ui.data_mut(|data| data.insert_temp(id, is_open));
    button
}

/// Draws an entry as it stands in a menu: on its fill, without a button's.
pub(super) fn in_menu(
    ui: &mut egui::Ui,
    entry: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    egui::Frame::popup(ui.style())
        .show(ui, |ui| {
            egui::containers::menu::menu_style(ui.style_mut());
            entry(ui)
        })
        .inner
}
