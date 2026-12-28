//! A dialog: a framed panel on an `overlay()` under its title, with its
//! answers in a footer.

use super::pointer::hand_on_hover;
use crate::theme;

const DEFAULT_W: f32 = 340.0;
const DEFAULT_MAX_H: f32 = 200.0;
/// The × of a title that has one.
const CLOSE_GLYPH: &str = "\u{00d7}";
const RULE_H: f32 = 1.0;

/// How wide a dialog is. None is ever wider than its window has room for.
#[derive(Clone, Copy, Debug)]
pub enum DialogWidth {
    /// At least this wide; wider for wider contents.
    AtLeast(f32),
    /// This wide: what is in it wraps or fills it.
    Exactly(f32),
    /// A share of the window's width.
    Responsive { pct: f32, min: f32, max: f32 },
}

impl DialogWidth {
    /// The width in a window that wide, which it never exceeds.
    fn in_window(self, window_w: f32) -> f32 {
        match self {
            Self::AtLeast(w) | Self::Exactly(w) => w,
            Self::Responsive { pct, min, max } => (window_w * pct).clamp(min, max),
        }
        .min(window_w)
    }
}

pub struct DialogResponse<R> {
    /// What the body returned.
    pub inner: Option<R>,
    /// Escape, or a click outside it.
    pub dismissed: bool,
    /// The × beside the title; always false without one.
    pub close_clicked: bool,
}

#[must_use]
pub struct Dialog<'a> {
    id: egui::Id,
    title: &'a str,
    closable: bool,
    width: DialogWidth,
    max_height: f32,
}

impl<'a> Dialog<'a> {
    pub fn new(id: egui::Id, title: &'a str) -> Self {
        Self {
            id,
            title,
            closable: false,
            width: DialogWidth::AtLeast(DEFAULT_W),
            max_height: DEFAULT_MAX_H,
        }
    }

    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = width;
        self
    }

    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = max_height;
        self
    }

    /// A × beside the title, and a line under both.
    pub fn closable(mut self) -> Self {
        self.closable = true;
        self
    }

    pub fn show<R>(
        self,
        ctx: &egui::Context,
        body: impl FnOnce(&mut egui::Ui) -> R,
    ) -> DialogResponse<R> {
        // Never past the window's edges, whatever the contents ask for.
        let room = super::overlay_room(ctx) - egui::Vec2::splat(2.0 * theme::DIALOG_MARGIN);
        let width = self.width.in_window(ctx.content_rect().width());
        let (mut inner, mut close_clicked) = (None, false);
        let dismissed = super::overlay(ctx, self.id, super::OverlayPlace::Center, true, |ui, _| {
            frame().show(ui, |ui| {
                match self.width {
                    DialogWidth::AtLeast(_) => {
                        ui.set_max_width(room.x);
                        ui.set_min_width(width.min(room.x));
                    }
                    DialogWidth::Exactly(_) | DialogWidth::Responsive { .. } => {
                        ui.set_width(width.min(room.x));
                    }
                }
                ui.set_max_height(self.max_height.min(room.y));
                if self.closable {
                    close_clicked = header_with_close(ui, self.title);
                } else {
                    header(ui, self.title);
                }
                inner = Some(body(ui));
            });
        });
        DialogResponse {
            inner,
            dismissed: dismissed.is_some(),
            close_clicked,
        }
    }
}

fn frame() -> egui::Frame {
    let t = theme::active();
    egui::Frame::NONE
        .fill(t.bg_term)
        .corner_radius(egui::CornerRadius::same(theme::R_LG))
        .stroke(egui::Stroke::new(theme::STROKE_THIN, t.surface2))
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 12,
            spread: 4,
            color: t.shadow_md,
        })
        .inner_margin(theme::margin_same(theme::DIALOG_MARGIN))
}

fn header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(theme::FONT_UI_LG)
            .color(theme::active().text),
    );
    ui.add_space(theme::SP_4);
}

#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
fn header_with_close(ui: &mut egui::Ui, title: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong().size(theme::FONT_UI_LG));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.add(
                egui::Button::new(
                    egui::RichText::new(CLOSE_GLYPH)
                        .size(theme::FONT_UI_LG)
                        .color(super::on_plain_button(ui, theme::active().fg_muted)),
                )
                .corner_radius(theme::R_MD)
                .min_size(egui::vec2(theme::BTN_W, theme::BTN_W)),
            );
            hand_on_hover(&resp);
            close = resp.clicked();
        });
    });
    // Subtle border instead of hard separator
    let rule = ui
        .allocate_space(egui::vec2(ui.available_width(), RULE_H))
        .1;
    ui.painter()
        .rect_filled(rule, 0.0, theme::active().border_subtle);
    close
}

/// The answers at the foot of a dialog, on a second line where the window has
/// no room for one.
pub fn dialog_footer(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(theme::SP_4);
    ui.horizontal_wrapped(|ui| {
        // Each goes to the next line whole.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        add_buttons(ui);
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
    use crate::ui_kit::testing::{app_context, assert_draws_like, drawn, Drawn};
    use crate::ui_kit::{overlay, OverlayPlace};

    const LONG: &str = "Words enough to wrap inside any dialog, so that its width \
                        shows in where each line of them breaks.";

    fn id() -> egui::Id {
        egui::Id::unique("dialog_under_test")
    }

    /// What the tests put in a dialog; its response stands for the dialog's.
    fn body(ui: &mut egui::Ui) -> egui::Response {
        body_with(ui, dialog_footer)
    }

    /// The footer as it was, written out, so a change of the component's shows.
    fn old_footer(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
        ui.add_space(8.0);
        ui.horizontal(add_buttons);
    }

    fn body_with<F>(ui: &mut egui::Ui, footer: F) -> egui::Response
    where
        F: FnOnce(&mut egui::Ui, fn(&mut egui::Ui)),
    {
        ui.label(LONG);
        // What scrolls or fills a dialog goes by this.
        ui.label(format!("{} high", ui.available_height()));
        let probe = ui.allocate_response(egui::vec2(40.0, 10.0), egui::Sense::CLICK);
        footer(ui, |ui| {
            ui.label("Answer");
        });
        ui.label("after");
        probe
    }

    /// The dialog as the function it replaced drew it, written out.
    fn reference(
        ui: &mut egui::Ui,
        closable: bool,
        width: (f32, bool),
        max_height: f32,
    ) -> egui::Response {
        let ctx = ui.ctx().clone();
        let t = theme::active();
        let room = crate::ui_kit::overlay_room(&ctx) - egui::Vec2::splat(32.0);
        let (wanted, wraps) = width;
        let wide = wanted.min(ctx.content_rect().width());
        let mut probe = None;
        overlay(&ctx, id(), OverlayPlace::Center, true, |ui, _| {
            egui::Frame::NONE
                .fill(t.bg_term)
                .corner_radius(egui::CornerRadius::same(8))
                .stroke(egui::Stroke::new(1.0_f32, t.surface2))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 12,
                    spread: 4,
                    color: t.shadow_md,
                })
                .inner_margin(egui::Margin::same(16))
                .show(ui, |ui| {
                    if wraps {
                        ui.set_width(wide.min(room.x));
                    } else {
                        ui.set_max_width(room.x);
                        ui.set_min_width(wide.min(room.x));
                    }
                    ui.set_max_height(max_height.min(room.y));
                    if closable {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Title").strong().size(14.0));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let colour = crate::ui_kit::on_plain_button(ui, t.fg_muted);
                                    let close = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("\u{00d7}")
                                                .size(14.0)
                                                .color(colour),
                                        )
                                        .corner_radius(6)
                                        .min_size(egui::vec2(24.0, 24.0)),
                                    );
                                    if close.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                },
                            );
                        });
                        let rule = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
                        ui.painter().rect_filled(rule, 0.0, t.border_subtle);
                    } else {
                        ui.label(
                            egui::RichText::new("Title")
                                .strong()
                                .size(14.0)
                                .color(t.text),
                        );
                        ui.add_space(8.0);
                    }
                    probe = Some(body_with(ui, old_footer));
                });
        });
        probe.expect("the reference drew its body")
    }

    fn component(
        ui: &mut egui::Ui,
        closable: bool,
        width: DialogWidth,
        max_height: f32,
    ) -> egui::Response {
        let dialog = Dialog::new(id(), "Title")
            .width(width)
            .max_height(max_height);
        let dialog = if closable { dialog.closable() } else { dialog };
        let shown = dialog.show(ui.ctx(), body);
        shown.inner.expect("the dialog drew its body")
    }

    /// The window of these tests is 400 by 300: 450 never fits it.
    #[test]
    fn draws_as_the_function_it_replaced() {
        let responsive = |min| DialogWidth::Responsive {
            pct: 0.5,
            min,
            max: 480.0,
        };
        let widths = [
            (DialogWidth::AtLeast(300.0), (300.0, false), 200.0),
            (DialogWidth::AtLeast(450.0), (450.0, false), 200.0),
            (DialogWidth::Exactly(250.0), (250.0, true), 450.0),
            (DialogWidth::Exactly(450.0), (450.0, true), 240.0),
            (responsive(150.0), (200.0, true), 120.0),
            (responsive(450.0), (450.0, true), 450.0),
        ];
        for closable in [false, true] {
            for (width, written_out, max_height) in widths {
                assert_draws_like(
                    |ui| component(ui, closable, width, max_height),
                    |ui| reference(ui, closable, written_out, max_height),
                );
            }
        }
    }

    #[test]
    fn it_stays_inside_a_narrow_window() {
        let answers = ["Replace File", "Use File's Version", "Cancel"];
        let ctx = app_context();
        for window_w in [240.0, 320.0, 400.0, 1280.0] {
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(window_w, 600.0));
            for width in [
                DialogWidth::AtLeast(420.0),
                DialogWidth::Exactly(420.0),
                DialogWidth::Responsive {
                    pct: 0.5,
                    min: 420.0,
                    max: 600.0,
                },
            ] {
                let frame = || {
                    let input = egui::RawInput {
                        screen_rect: Some(window),
                        ..Default::default()
                    };
                    run_ui(&ctx, input, |ui| {
                        Dialog::new(id(), "Title")
                            .width(width)
                            .show(ui.ctx(), |ui| {
                                ui.label(LONG);
                                dialog_footer(ui, |ui| {
                                    for answer in answers {
                                        let _ = ui.button(answer);
                                    }
                                });
                            });
                    })
                };
                // The first frame only measures it.
                frame();
                let mut texts = 0;
                for shown in frame().shapes {
                    if let egui::Shape::Text(text) = shown.shape {
                        let inside = window.contains_rect(text.visual_bounding_rect());
                        assert!(inside, "{:?}, {window_w} wide", text.galley.text());
                        texts += 1;
                    }
                }
                assert_eq!(texts, 2 + answers.len());
            }
        }
    }

    /// Without a width or height said: 340 wide and 200 high, as before.
    #[test]
    fn the_default_size_is_what_it_was() {
        assert_draws_like(
            |ui| {
                let shown = Dialog::new(id(), "Title").show(ui.ctx(), body);
                shown.inner.expect("the dialog drew its body")
            },
            |ui| reference(ui, false, (340.0, false), 200.0),
        );
    }

    /// Where `text` was painted.
    fn at(shown: &Drawn, text: &str) -> egui::Pos2 {
        shown
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text} is painted"))
    }

    #[test]
    fn the_cross_looks_as_before_under_the_pointer() {
        let width = DialogWidth::AtLeast(300.0);
        let resting = drawn(true, None, |ui| component(ui, true, width, 200.0));
        let cross = Some(at(&resting, CLOSE_GLYPH));
        let got = drawn(true, cross, |ui| component(ui, true, width, 200.0));
        let expected = drawn(true, cross, |ui| reference(ui, true, (300.0, false), 200.0));
        assert_eq!(got.shapes, expected.shapes);
        assert_eq!(got.cursor, egui::CursorIcon::PointingHand);
    }

    /// What a dialog with a × answers to a press of `at`, or to `key`.
    fn answer(at: Option<egui::Pos2>, key: Option<egui::Key>) -> (bool, bool) {
        let ctx = app_context();
        let mut got = (false, false);
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                let shown = Dialog::new(id(), "Title")
                    .width(DialogWidth::AtLeast(300.0))
                    .closable()
                    .show(ui.ctx(), body);
                got = (got.0 || shown.dismissed, got.1 || shown.close_clicked);
            });
        };
        for _ in 0..4 {
            frame(Vec::new());
        }
        if let Some(pos) = at {
            frame(vec![egui::Event::PointerMoved(pos)]);
            frame(click_at(pos).events);
        }
        if let Some(key) = key {
            frame(vec![key_pressed(key)]);
        }
        frame(Vec::new());
        got
    }

    #[test]
    fn the_cross_and_the_ways_out_answer_apart() {
        let shown = drawn(true, None, |ui| {
            component(ui, true, DialogWidth::AtLeast(300.0), 200.0)
        });
        let (nothing, dismissed, crossed) = ((false, false), (true, false), (false, true));
        assert_eq!(answer(None, None), nothing);
        assert_eq!(answer(Some(shown.rect.center()), None), nothing, "inside");
        assert_eq!(answer(Some(at(&shown, CLOSE_GLYPH)), None), crossed);
        assert_eq!(answer(Some(egui::pos2(2.0, 2.0)), None), dismissed);
        assert_eq!(answer(None, Some(egui::Key::Escape)), dismissed);
    }

    #[test]
    fn a_title_reads_on_a_dialog_in_every_theme() {
        for t in theme::all_themes() {
            let ratio = theme::contrast_between(t.text, theme::rgb(t.bg_term));
            assert!(ratio >= theme::CONTRAST_AA, "{:?} {ratio:.2}:1", t.id);
        }
    }
}
