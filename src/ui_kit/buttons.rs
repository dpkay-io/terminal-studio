use crate::theme;

// ── Icon button styles ─────────────────────────────────────────────────────

pub enum IconButtonStyle {
    Default,
    Danger,
}

/// The icon's colour `hover_t` of the way (0–1) to hovered. Default: the
/// caller's `fg` (readable on what the button sits on, e.g. a workspace's
/// colour) at rest, the theme's text made readable on the hover fill
/// (`surface1`) while hovered. Danger: `fg` turning to the theme's error red.
pub(crate) fn icon_color(
    t: &theme::Theme,
    style: &IconButtonStyle,
    fg: egui::Color32,
    hover_t: f32,
) -> egui::Color32 {
    match style {
        IconButtonStyle::Default => {
            let on = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
            theme::lerp_color(fg, theme::faded_text_on(t.fg_secondary, on, 0.0), hover_t)
        }
        IconButtonStyle::Danger => {
            let hovered = theme::readable_on(t.error, danger_fill(t, 1.0));
            theme::lerp_color(fg, hovered, hover_t)
        }
    }
}

/// Behind a Danger icon: a tint of what it is on, and opaque once hovered,
/// so the icon reads on any workspace colour.
fn danger_fill(t: &theme::Theme, hover_t: f32) -> egui::Color32 {
    let idle = theme::with_alpha(t.error, theme::ALPHA_BTN_IDLE);
    let hovered = t
        .surface0
        .blend(theme::with_alpha(t.error, theme::ALPHA_BTN_HOVER));
    theme::lerp_color(idle, hovered, hover_t)
}

/// A Danger icon at rest.
pub fn danger_icon_color() -> egui::Color32 {
    let t = theme::active();
    theme::readable_on(t.danger_fg, t.surface0.blend(danger_fill(t, 0.0)))
}

/// `colour` as the text of a plain button, which egui fills itself: readable
/// at rest and under the pointer.
pub fn on_plain_button(ui: &egui::Ui, colour: egui::Color32) -> egui::Color32 {
    plain_button_text(theme::active(), ui.visuals(), colour)
}

fn plain_button_text(
    t: &theme::Theme,
    visuals: &egui::Visuals,
    colour: egui::Color32,
) -> egui::Color32 {
    // The fill under the pointer is the nearer one to the text: what reads on
    // it reads at rest too.
    let fill = visuals.widgets.hovered.weak_bg_fill;
    theme::blended_until_readable(theme::rgb(colour), theme::rgb(t.text), theme::rgb(fill))
}

/// The text of a tab or toggle egui fills while hovered, `hover_t` of the
/// way there: quiet at rest.
pub fn hovered_tab_text(ui: &egui::Ui, hover_t: f32) -> egui::Color32 {
    let t = theme::active();
    let fill = ui.visuals().widgets.hovered.weak_bg_fill;
    theme::lerp_color(
        t.fg_muted,
        theme::readable_on(t.fg_secondary, fill),
        hover_t,
    )
}

/// A clickable icon in `rect`, drawn in `fg` at rest (see [`icon_color`]).
pub fn icon_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    icon: &str,
    font_size: f32,
    fg: egui::Color32,
    style: IconButtonStyle,
) -> egui::Response {
    let resp = ui.interact(rect, id, egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let t = theme::active();
    let hover_t = super::animated_hover(ui.ctx(), id, resp.hovered());

    let bg = match style {
        IconButtonStyle::Default => {
            theme::lerp_color(egui::Color32::TRANSPARENT, t.surface1, hover_t)
        }
        IconButtonStyle::Danger => danger_fill(t, hover_t),
    };

    let text_color = icon_color(t, &style, fg, hover_t);

    ui.painter().rect_filled(rect, theme::R_MD, bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(font_size),
        text_color,
    );

    resp
}

// ── Action button styles ───────────────────────────────────────────────────

pub enum ActionButtonStyle {
    Primary,
    Danger,
    Cancel,
}

pub fn action_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    style: ActionButtonStyle,
) -> egui::Response {
    let t = theme::active();
    // Its colour on a light tint of it, on a dialog.
    let tinted = |text: egui::Color32, tint: egui::Color32| {
        let fill = theme::with_alpha(tint, theme::ALPHA_BTN_FILL);
        let text = theme::readable_on(text, t.bg_term.blend(fill));
        egui::Button::new(egui::RichText::new(label).color(text))
            .fill(fill)
            .stroke(egui::Stroke::new(
                theme::STROKE_THIN,
                theme::with_alpha(tint, theme::ALPHA_BTN_STROKE),
            ))
            .corner_radius(theme::R_MD)
    };
    let btn = match style {
        ActionButtonStyle::Primary => tinted(t.accent_strong, t.accent),
        ActionButtonStyle::Danger => tinted(t.error, t.error),
        ActionButtonStyle::Cancel => {
            egui::Button::new(egui::RichText::new(label).color(t.fg_muted))
                .fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(theme::STROKE_THIN, t.border_subtle))
                .corner_radius(theme::R_MD)
        }
    };
    let resp = ui.add_enabled(enabled, btn);
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A filled button whose text reads on `fill`.
pub fn choice_button(ui: &mut egui::Ui, label: &str, fill: egui::Color32, size: f32) -> bool {
    let text = theme::text_on(theme::rgb(fill));
    let label = egui::RichText::new(label).size(size).color(text);
    let button = egui::Button::new(label)
        .fill(fill)
        .corner_radius(theme::R_SM);
    ui.add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

// ── Toggle chip ────────────────────────────────────────────────────────────

pub fn toggle_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let t = theme::active();
    let fill = if selected { t.accent } else { t.surface1 };
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(theme::FONT_UI_MD)
            .color(theme::text_on(theme::rgb(fill))),
    )
    .fill(fill)
    .stroke(if selected {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(theme::STROKE_THIN, t.border_subtle)
    })
    .corner_radius(theme::R_MD)
    .min_size(egui::vec2(0.0, theme::BTN_H_ACTION));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ── Pill button ────────────────────────────────────────────────────────────

#[allow(dead_code)]
pub fn pill_button(ui: &mut egui::Ui, label: &str, rect: egui::Rect) -> egui::Response {
    let t = theme::active();
    let resp = ui.allocate_rect(rect, egui::Sense::click());
    let hovered = resp.hovered();

    let tint = if hovered {
        theme::tinted(t.blue_rgb, theme::BLEND_LIGHT)
    } else {
        theme::tinted(t.blue_rgb, theme::BLEND_SUBTLE)
    };
    let bg = egui::Color32::from_rgb(tint[0], tint[1], tint[2]);
    let p = ui.painter();
    p.rect_filled(rect, theme::R_SM, bg);

    let pill_font = egui::FontId::monospace(theme::FONT_UI_SM);
    let text_galley = p.layout_no_wrap(label.to_string(), pill_font, t.accent);
    p.galley(
        egui::pos2(
            rect.min.x + theme::SP_4,
            rect.center().y - text_galley.size().y * 0.5,
        ),
        text_galley,
        t.accent,
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ── Color swatch ───────────────────────────────────────────────────────────

/// Drawn on the chosen swatch of a colour row.
pub const SWATCH_CHOSEN_GLYPH: &str = "\u{2713}";

/// A colour swatch; the `selected` one has a bold ring and a ✓ in a colour
/// readable on it, so the chosen colour shows whichever swatch it is.
pub fn color_swatch(ui: &mut egui::Ui, color: [u8; 3], selected: bool) -> egui::Response {
    let t = theme::active();
    let swatch = egui::Button::new("")
        .fill(theme::from_rgb(color))
        .stroke(if selected {
            egui::Stroke::new(theme::STROKE_BOLD, t.text)
        } else {
            egui::Stroke::new(theme::STROKE_THIN, t.overlay0)
        })
        .min_size(egui::vec2(theme::BTN_W, theme::BTN_W))
        .corner_radius(theme::R_MD);
    let resp = ui.add(swatch);
    if selected {
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            SWATCH_CHOSEN_GLYPH,
            egui::FontId::proportional(theme::FONT_UI_LG),
            theme::text_on(color),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {

    /// An icon at rest is drawn in the colour its caller picked for the
    /// surface under it: the default style used the theme's muted grey
    /// whatever it was given, which vanished on workspace colours.
    #[test]
    fn an_idle_icon_takes_the_callers_colour() {
        let t = &theme::all_themes()[0];
        let fg = egui::Color32::from_rgb(250, 250, 250);
        for style in [IconButtonStyle::Default, IconButtonStyle::Danger] {
            assert_eq!(icon_color(t, &style, fg, 0.0), fg);
        }
    }

    /// The bug: the red cross at under 4:1 on its own red tint.
    #[test]
    fn a_danger_icon_reads_on_its_tint() {
        for t in theme::all_themes() {
            let c = icon_color(t, &IconButtonStyle::Danger, egui::Color32::BLACK, 1.0);
            let on = danger_fill(t, 1.0);
            let contrast = theme::contrast_between(c, theme::rgb(on));
            assert!(contrast >= theme::CONTRAST_AA, "{:?}: {contrast}", t.id);
        }
    }

    /// Under the pointer "Delete" in Workspace Settings read at 3.8:1 in the
    /// worst theme: its colour was picked for the fill at rest.
    #[test]
    fn a_plain_buttons_text_reads_at_rest_and_under_the_pointer() {
        let mut faint = Vec::new();
        for t in theme::all_themes() {
            let visuals = if t.is_light {
                egui::Visuals::light()
            } else {
                egui::Visuals::dark()
            };
            let widgets = &visuals.widgets;
            for colour in [t.error, t.accent_strong, t.fg_muted] {
                let text = plain_button_text(t, &visuals, colour);
                for look in [&widgets.inactive, &widgets.hovered] {
                    let contrast = theme::contrast_between(text, theme::rgb(look.weak_bg_fill));
                    if contrast < theme::CONTRAST_AA {
                        faint.push(format!("{:?} {colour:?} {contrast:.2}", t.id));
                    }
                }
            }
        }
        assert!(faint.is_empty(), "{}", faint.join("\n"));
    }

    /// "Delete" misses by 0.02 in Catppuccin Mocha: it is to look as it did.
    #[test]
    fn a_plain_buttons_text_changes_no_more_than_it_has_to() {
        const NO_MORE_THAN: f32 = theme::CONTRAST_AA + 0.4;
        for t in theme::all_themes().iter().filter(|t| !t.is_light) {
            let visuals = egui::Visuals::dark();
            let fill = theme::rgb(visuals.widgets.hovered.weak_bg_fill);
            for colour in [t.error, t.accent_strong, t.fg_muted] {
                let text = plain_button_text(t, &visuals, colour);
                let contrast = theme::contrast_between(text, fill);
                assert!(
                    text == colour || contrast <= NO_MORE_THAN,
                    "{:?} {colour:?} {contrast:.2}",
                    t.id
                );
            }
        }
    }

    /// Hovered, a default icon reads (AA) on the hover fill in every theme.
    #[test]
    fn a_hovered_icon_reads_on_the_hover_fill() {
        for t in theme::all_themes() {
            let c = icon_color(t, &IconButtonStyle::Default, egui::Color32::BLACK, 1.0);
            let fill = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
            assert!(
                theme::contrast_between(c, fill) >= theme::CONTRAST_AA,
                "{:?}",
                t.id
            );
        }
    }

    use super::*;

    /// The ✓ on a chosen swatch reads on any colour a workspace may have: a
    /// sweep of the RGB cube.
    #[test]
    fn the_chosen_mark_reads_on_every_swatch_colour() {
        let steps = || (0..=255u8).step_by(51);
        let cube = steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| [r, g, b])));
        for colour in cube {
            let mark = theme::text_on(colour);
            let ratio = theme::contrast_between(mark, colour);
            assert!(ratio >= theme::CONTRAST_AA, "{colour:?}: {ratio:.2}:1");
        }
    }

    const BUTTON: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(40.0, 40.0));

    /// Hovers, presses and releases on an `icon_button`, enabled or not:
    /// whether it was clicked, and the pointer shown while hovering.
    fn press(enabled: bool) -> (bool, egui::CursorIcon) {
        let ctx = egui::Context::default();
        let at = BUTTON.center();
        let mut clicked = false;
        let mut cursor = egui::CursorIcon::Default;
        let events = [
            vec![egui::Event::PointerMoved(at)],
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ];
        for frame_events in events {
            let input = egui::RawInput {
                events: frame_events,
                ..Default::default()
            };
            let output = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let resp = icon_button(
                        ui,
                        egui::Id::unique("button"),
                        BUTTON,
                        "x",
                        theme::ICON_MD,
                        theme::active().text,
                        IconButtonStyle::Default,
                    );
                    clicked |= resp.clicked();
                });
            });
            if cursor == egui::CursorIcon::Default {
                cursor = output.platform_output.cursor_icon;
            }
        }
        (clicked, cursor)
    }

    #[test]
    fn enabled_icon_button_clicks_with_a_pointing_hand() {
        assert_eq!(press(true), (true, egui::CursorIcon::PointingHand));
    }

    #[test]
    fn disabled_icon_button_never_clicks_or_points() {
        assert_eq!(press(false), (false, egui::CursorIcon::Default));
    }
}
