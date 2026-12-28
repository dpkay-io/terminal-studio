//! What the component tests share: a component and the egui it stands in for,
//! drawn the same way and compared.

use crate::egui_test_frames::{click_at, run_ui};
use crate::theme;

/// Frames after which hover fades are over and a tooltip is up with its words.
const SETTLE_FRAMES: usize = 60;

/// What the last of a few frames drew, the pointer it asked for, and the
/// widget's place, id and sense.
pub(super) struct Drawn {
    pub shapes: Vec<egui::epaint::ClippedShape>,
    pub cursor: egui::CursorIcon,
    pub rect: egui::Rect,
    pub id: egui::Id,
    pub sense: egui::Sense,
}

impl Drawn {
    /// The words painted.
    pub fn texts(&self) -> Vec<&str> {
        fn add<'a>(shape: &'a egui::Shape, texts: &mut Vec<&'a str>) {
            match shape {
                egui::Shape::Text(text) => texts.push(text.galley.text()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| add(s, texts)),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for clipped in &self.shapes {
            add(&clipped.shape, &mut texts);
        }
        texts
    }
}

/// A context that spaces and scrolls as the app's does: egui's own style
/// hides differences that the app's would show.
pub(super) fn app_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(theme::apply_widget_metrics);
    ctx
}

fn input(events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        events,
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 300.0),
        )),
        ..Default::default()
    }
}

/// Draws the widget, in a disabled `Ui` unless `enabled`, with the pointer
/// resting at `pointer`, until it has come to rest.
pub(super) fn drawn(
    enabled: bool,
    pointer: Option<egui::Pos2>,
    mut draw: impl FnMut(&mut egui::Ui) -> egui::Response,
) -> Drawn {
    let ctx = app_context();
    let mut widget = None;
    let mut frame = |events| {
        run_ui(&ctx, input(events), |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                let response = draw(ui);
                widget = Some((response.rect, response.id, response.sense));
            });
        })
    };
    let moved = pointer.map(egui::Event::PointerMoved);
    let mut output = frame(moved.clone().into_iter().collect());
    for _ in 0..SETTLE_FRAMES {
        output = frame(Vec::new());
    }
    let (rect, id, sense) = widget.expect("a frame drew the widget");
    Drawn {
        shapes: output.shapes,
        cursor: output.platform_output.cursor_icon,
        rect,
        id,
        sense,
    }
}

/// Whether a click on the widget reaches it, and the pointer shown over it.
pub(super) fn pressed(
    enabled: bool,
    mut draw: impl FnMut(&mut egui::Ui) -> egui::Response,
) -> (bool, egui::CursorIcon) {
    let at = drawn(enabled, None, &mut draw).rect.center();
    let ctx = app_context();
    let mut clicked = false;
    let mut frame = |input| {
        run_ui(&ctx, input, |ui| {
            ui.add_enabled_ui(enabled, |ui| clicked |= draw(ui).clicked());
        })
    };
    frame(input(vec![egui::Event::PointerMoved(at)]));
    frame(input(click_at(at).events));
    let cursor = frame(input(Vec::new())).platform_output.cursor_icon;
    (clicked, cursor)
}

/// The component draws what the egui it stands in for does: at rest and
/// hovered, enabled and disabled, with the same pointer, id and sense.
pub(super) fn assert_draws_like(
    mut component: impl FnMut(&mut egui::Ui) -> egui::Response,
    mut reference: impl FnMut(&mut egui::Ui) -> egui::Response,
) {
    for enabled in [true, false] {
        let at_rest = drawn(enabled, None, &mut reference);
        assert!(!at_rest.shapes.is_empty(), "the reference drew something");
        for pointer in [None, Some(at_rest.rect.center())] {
            let expected = drawn(enabled, pointer, &mut reference);
            let got = drawn(enabled, pointer, &mut component);
            let when = format!("enabled: {enabled}, hovered: {}", pointer.is_some());
            assert_eq!(got.rect, expected.rect, "{when}");
            assert_eq!(got.id, expected.id, "{when}");
            assert_eq!(got.sense, expected.sense, "{when}");
            assert_eq!(got.shapes, expected.shapes, "{when}");
            assert_eq!(got.cursor, expected.cursor, "{when}");
        }
    }
}
