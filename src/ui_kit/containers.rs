use crate::theme;

// ── Dialog types ───────────────────────────────────────────────────────────

pub enum DialogAnchor {
    Center,
}

#[derive(Clone, Copy)]
pub enum DialogWidth {
    /// At least this; wider contents make it wider.
    Fixed(f32),
    /// This, and what is in it wraps or fills it.
    Exactly(f32),
    Responsive {
        pct: f32,
        min: f32,
        max: f32,
    },
}

impl DialogWidth {
    /// The width in a window that wide, which it never exceeds.
    pub fn in_window(&self, window_w: f32) -> f32 {
        match *self {
            Self::Fixed(w) | Self::Exactly(w) => w,
            Self::Responsive { pct, min, max } => (window_w * pct).clamp(min, max),
        }
        .min(window_w)
    }
}

pub struct DialogConfig {
    pub width: DialogWidth,
    pub max_height: f32,
    pub anchor: DialogAnchor,
    pub margin: f32,
    pub dismiss_on_click_outside: bool,
}

impl Default for DialogConfig {
    fn default() -> Self {
        Self {
            width: DialogWidth::Fixed(340.0),
            max_height: 200.0,
            anchor: DialogAnchor::Center,
            margin: theme::DIALOG_MARGIN,
            dismiss_on_click_outside: true,
        }
    }
}

pub struct DialogResponse {
    pub dismissed: bool,
}

pub fn dialog(
    ctx: &egui::Context,
    id_base: egui::Id,
    config: DialogConfig,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> DialogResponse {
    // Never past the window's edges, whatever the contents ask for.
    let room = super::overlay_room(ctx) - egui::Vec2::splat(2.0 * config.margin);
    let width = config.width.in_window(ctx.content_rect().width());
    let place = match config.anchor {
        DialogAnchor::Center => super::OverlayPlace::Center,
    };
    let dismissed = super::overlay(
        ctx,
        id_base,
        place,
        config.dismiss_on_click_outside,
        |ui, _| {
            egui::Frame::NONE
                .fill(theme::active().bg_term)
                .corner_radius(egui::CornerRadius::same(theme::R_LG))
                .stroke(egui::Stroke::new(
                    theme::STROKE_THIN,
                    theme::active().surface2,
                ))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 12,
                    spread: 4,
                    color: theme::active().shadow_md,
                })
                .inner_margin(theme::margin_same(config.margin))
                .show(ui, |ui| {
                    match config.width {
                        DialogWidth::Fixed(_) => {
                            ui.set_max_width(room.x);
                            ui.set_min_width(width.min(room.x));
                        }
                        DialogWidth::Exactly(_) | DialogWidth::Responsive { .. } => {
                            ui.set_width(width.min(room.x));
                        }
                    }
                    ui.set_max_height(config.max_height.min(room.y));
                    add_contents(ui);
                });
        },
    );
    DialogResponse {
        dismissed: dismissed.is_some(),
    }
}

// ── Dialog header ──────────────────────────────────────────────────────────

pub fn dialog_header(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(theme::FONT_UI_LG)
            .color(theme::active().text),
    );
    ui.add_space(theme::SP_4);
}

pub fn dialog_header_with_close(ui: &mut egui::Ui, title: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong().size(theme::FONT_UI_LG));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.add(
                egui::Button::new(
                    egui::RichText::new("\u{00d7}")
                        .size(theme::FONT_UI_LG)
                        .color(super::on_plain_button(ui, theme::active().fg_muted)),
                )
                .corner_radius(theme::R_MD)
                .min_size(egui::vec2(theme::BTN_W, theme::BTN_W)),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                close = true;
            }
        });
    });
    // Subtle border instead of hard separator
    let sep_rect = ui.allocate_space(egui::vec2(ui.available_width(), 1.0)).1;
    ui.painter()
        .rect_filled(sep_rect, 0.0, theme::active().border_subtle);
    close
}

// ── Dialog footer ──────────────────────────────────────────────────────────

/// A dialog's buttons, on a second line where the window has no room for one.
pub fn dialog_footer(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(theme::SP_4);
    ui.horizontal_wrapped(|ui| {
        // Each goes to the next line whole.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        add_buttons(ui);
    });
}

/// A popup list under `anchor`, laid out as egui 0.28's `popup_below_widget`
/// was (egui 0.37's `Popup` sizes each item to its text instead): items fill
/// the list's width, which is at least the anchor's. `open` opens, closes or
/// toggles it (`None` leaves egui's memory as it is); returns what
/// `add_contents` returned while it is open.
pub fn popup_below<R>(
    anchor: &egui::Response,
    id: egui::Id,
    open: Option<egui::SetOpenCommand>,
    close: egui::PopupCloseBehavior,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let frame_margin = egui::Frame::popup(&anchor.ctx.global_style()).total_margin();
    let inner_width = (anchor.rect.width() - frame_margin.sum().x).max(0.0);
    egui::Popup::from_response(anchor)
        .id(id)
        .open_memory(open)
        .close_behavior(close)
        .layout(egui::Layout::top_down_justified(egui::Align::LEFT))
        .width(inner_width)
        .show(|ui| {
            ui.set_min_width(inner_width);
            add_contents(ui)
        })
        .map(|r| r.inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// What a dialog of that width draws past the edges of a window this wide.
    fn drawn_outside(window_w: f32, width: DialogWidth) -> Vec<String> {
        let ctx = egui::Context::default();
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(window_w, 600.0));
        let frame = || {
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                let config = DialogConfig {
                    width,
                    ..Default::default()
                };
                dialog(ui.ctx(), egui::Id::unique("narrow"), config, |ui| {
                    ui.label("Another program may have changed the file, so saving loses that.");
                    dialog_footer(ui, |ui| {
                        for label in ["Replace File", "Use File's Version", "Cancel"] {
                            let _ = ui.button(label);
                        }
                    });
                });
            })
        };
        // The first frame only measures the dialog.
        frame();
        let texts = frame().shapes.into_iter().filter_map(|s| match s.shape {
            egui::Shape::Text(text) => Some(text),
            _ => None,
        });
        texts
            .filter(|text| !window.contains_rect(text.visual_bounding_rect()))
            .map(|text| text.galley.text().to_owned())
            .collect()
    }

    #[test]
    fn a_dialog_stays_inside_a_narrow_window() {
        for window_w in [240.0, 320.0, 400.0, 1280.0] {
            for width in [
                DialogWidth::Fixed(420.0),
                DialogWidth::Exactly(420.0),
                DialogWidth::Responsive {
                    pct: 0.5,
                    min: 420.0,
                    max: 600.0,
                },
            ] {
                assert_eq!(drawn_outside(window_w, width), [""; 0], "{window_w} wide");
            }
        }
    }

    #[test]
    fn popup_items_fill_the_list_at_least_as_wide_as_its_anchor() {
        const ANCHOR_W: f32 = 240.0;
        let ctx = egui::Context::default();
        let popup_id = egui::Id::unique("popup_below_test");
        egui::Popup::open_id(&ctx, popup_id);
        let mut item_widths = Vec::new();
        // A popup's first frame open is egui's invisible sizing pass; the
        // second is the one shown.
        for _ in 0..2 {
            item_widths.clear();
            let _ = run_ui(&ctx, egui::RawInput::default(), |ui| {
                let anchor = ui.allocate_response(egui::vec2(ANCHOR_W, 20.0), egui::Sense::click());
                super::popup_below(
                    &anchor,
                    popup_id,
                    None,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        for label in ["A", "Longer item"] {
                            item_widths.push(ui.button(label).rect.width());
                        }
                    },
                );
            });
        }
        let margin = egui::Frame::popup(&ctx.global_style())
            .total_margin()
            .sum()
            .x;
        assert_eq!(item_widths.len(), 2, "the open popup drew its items");
        for w in item_widths {
            assert!(w >= ANCHOR_W - margin - 0.5, "item width {w}");
        }
    }
}
