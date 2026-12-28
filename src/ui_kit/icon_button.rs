use super::pointer::hand_on_hover;
use super::tooltip::with_hover_text;
use crate::theme;

#[derive(Clone, Copy)]
pub enum IconButtonStyle {
    Default,
    Danger,
}

/// The sizes of the app's icon buttons, by where they are.
#[derive(Clone, Copy)]
pub enum IconSize {
    /// A pane's info bar.
    Bar,
    /// The find bar's arrows.
    Find,
    /// The ✕ of a tab or a list row.
    Close,
    /// The window's own buttons in the title bar, which the app draws only
    /// off macOS.
    #[cfg(any(test, not(target_os = "macos")))]
    Window,
    /// The + of a split's header in the session list.
    Add,
}

impl IconSize {
    fn points(self) -> f32 {
        match self {
            IconSize::Bar => theme::ICON_SM,
            IconSize::Find => theme::FONT_UI_SM,
            IconSize::Close => theme::FONT_TERM,
            #[cfg(any(test, not(target_os = "macos")))]
            IconSize::Window => theme::FONT_UI_MD,
            IconSize::Add => theme::FONT_UI_LG,
        }
    }
}

/// The icon's colour `hover_t` of the way (0–1) to hovered. Default: the
/// caller's `fg` (readable on what the button sits on, e.g. a workspace's
/// colour) at rest, the theme's text made readable on the hover fill
/// (`surface1`) while hovered. Danger: `fg` turning to the theme's error red.
pub(crate) fn icon_color(
    t: &theme::Theme,
    style: IconButtonStyle,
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

/// A clickable icon drawn in a rectangle the caller laid out, which is all
/// `show_at` and the two styles are for. One that flows in the layout
/// (frameless, a header's square, disabled with a tooltip) has no way to be
/// drawn here yet: it comes with the first such button to move here
/// (`docs/restructure/controls.md`).
pub struct IconButton<'a> {
    icon: &'a str,
    size: IconSize,
    colour: Option<egui::Color32>,
    style: IconButtonStyle,
    tooltip: Option<&'a str>,
}

impl<'a> IconButton<'a> {
    pub fn new(icon: &'a str) -> Self {
        Self {
            icon,
            size: IconSize::Bar,
            colour: None,
            style: IconButtonStyle::Default,
            tooltip: None,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// The colour at rest, which has to read on what the button sits on.
    /// The theme's text colour unless set.
    pub fn colour(mut self, colour: egui::Color32) -> Self {
        self.colour = Some(colour);
        self
    }

    pub fn style(mut self, style: IconButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Draws it in `rect`. `id` must be unique in the window.
    #[expect(
        clippy::disallowed_methods,
        reason = "ui_kit is where the controls are built from egui"
    )]
    pub fn show_at(self, ui: &mut egui::Ui, id: egui::Id, rect: egui::Rect) -> egui::Response {
        let resp = ui.interact(rect, id, egui::Sense::click());
        hand_on_hover(&resp);
        let t = theme::active();
        let hover_t = ui.ctx().animate_bool_with_time(
            id.with("hover_anim"),
            resp.hovered(),
            theme::ANIM_FAST,
        );

        let bg = match self.style {
            IconButtonStyle::Default => {
                theme::lerp_color(egui::Color32::TRANSPARENT, t.surface1, hover_t)
            }
            IconButtonStyle::Danger => danger_fill(t, hover_t),
        };
        let fg = self.colour.unwrap_or(t.text);

        ui.painter().rect_filled(rect, theme::R_MD, bg);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            self.icon,
            egui::FontId::proportional(self.size.points()),
            icon_color(t, self.style, fg, hover_t),
        );

        with_hover_text(resp, self.tooltip)
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::ui_kit::testing::{assert_draws_like, drawn, pressed};

    /// An icon at rest is drawn in the colour its caller picked for the
    /// surface under it: the default style used the theme's muted grey
    /// whatever it was given, which vanished on workspace colours.
    #[test]
    fn an_idle_icon_takes_the_callers_colour() {
        let t = &theme::all_themes()[0];
        let fg = egui::Color32::from_rgb(250, 250, 250);
        for style in [IconButtonStyle::Default, IconButtonStyle::Danger] {
            assert_eq!(icon_color(t, style, fg, 0.0), fg);
        }
    }

    /// The bug: the red cross at under 4:1 on its own red tint.
    #[test]
    fn a_danger_icon_reads_on_its_tint() {
        for t in theme::all_themes() {
            let c = icon_color(t, IconButtonStyle::Danger, egui::Color32::BLACK, 1.0);
            let on = danger_fill(t, 1.0);
            let contrast = theme::contrast_between(c, theme::rgb(on));
            assert!(contrast >= theme::CONTRAST_AA, "{:?}: {contrast}", t.id);
        }
    }

    /// Hovered, a default icon reads (AA) on the hover fill in every theme.
    #[test]
    fn a_hovered_icon_reads_on_the_hover_fill() {
        for t in theme::all_themes() {
            let c = icon_color(t, IconButtonStyle::Default, egui::Color32::BLACK, 1.0);
            let fill = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
            assert!(
                theme::contrast_between(c, fill) >= theme::CONTRAST_AA,
                "{:?}",
                t.id
            );
        }
    }

    const BUTTON: egui::Rect =
        egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(40.0, 40.0));

    fn id() -> egui::Id {
        egui::Id::unique("button")
    }

    fn button(ui: &mut egui::Ui) -> egui::Response {
        IconButton::new("x")
            .size(IconSize::Window)
            .show_at(ui, id(), BUTTON)
    }

    #[test]
    fn enabled_icon_button_clicks_with_a_pointing_hand() {
        assert_eq!(
            pressed(true, button),
            (true, egui::CursorIcon::PointingHand)
        );
    }

    #[test]
    fn disabled_icon_button_never_clicks_or_points() {
        assert_eq!(pressed(false, button), (false, egui::CursorIcon::Default));
    }

    const TOOLTIP: &str = "Close tab";

    /// What `icon_button` drew, its colours worked out here as it did.
    fn by_hand(
        ui: &mut egui::Ui,
        style: IconButtonStyle,
        fg: egui::Color32,
        points: f32,
    ) -> egui::Response {
        let t = theme::active();
        let resp = ui.interact(BUTTON, id(), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hover_t = ui.ctx().animate_bool_with_time(
            id().with("hover_anim"),
            resp.hovered(),
            theme::ANIM_FAST,
        );
        let tint = |hover_t| {
            let idle = theme::with_alpha(t.error, theme::ALPHA_BTN_IDLE);
            let red = theme::with_alpha(t.error, theme::ALPHA_BTN_HOVER);
            theme::lerp_color(idle, t.surface0.blend(red), hover_t)
        };
        let (bg, hovered) = match style {
            IconButtonStyle::Default => {
                let on = [t.surface1.r(), t.surface1.g(), t.surface1.b()];
                (
                    theme::lerp_color(egui::Color32::TRANSPARENT, t.surface1, hover_t),
                    theme::faded_text_on(t.fg_secondary, on, 0.0),
                )
            }
            IconButtonStyle::Danger => (tint(hover_t), theme::readable_on(t.error, tint(1.0))),
        };
        ui.painter().rect_filled(BUTTON, theme::R_MD, bg);
        ui.painter().text(
            BUTTON.center(),
            egui::Align2::CENTER_CENTER,
            "x",
            egui::FontId::proportional(points),
            theme::lerp_color(fg, hovered, hover_t),
        );
        resp.on_hover_text(TOOLTIP)
    }

    #[test]
    fn it_draws_as_the_function_it_replaces() {
        for style in [IconButtonStyle::Default, IconButtonStyle::Danger] {
            assert_draws_like(
                |ui| {
                    IconButton::new("x")
                        .size(IconSize::Close)
                        .colour(theme::active().subtext0)
                        .style(style)
                        .tooltip(TOOLTIP)
                        .show_at(ui, id(), BUTTON)
                },
                |ui| by_hand(ui, style, theme::active().subtext0, theme::FONT_TERM),
            );
        }
    }

    /// With no size or colour asked for: an info bar's size, the theme's text.
    #[test]
    fn a_plain_icon_button_is_the_bar_size_in_the_text_colour() {
        for style in [IconButtonStyle::Default, IconButtonStyle::Danger] {
            assert_draws_like(
                |ui| {
                    IconButton::new("x")
                        .style(style)
                        .tooltip(TOOLTIP)
                        .show_at(ui, id(), BUTTON)
                },
                |ui| by_hand(ui, style, theme::active().text, theme::ICON_SM),
            );
        }
    }

    #[test]
    fn hovering_shows_the_tooltips_words() {
        let drawn = drawn(true, Some(BUTTON.center()), |ui| {
            IconButton::new("x")
                .tooltip(TOOLTIP)
                .show_at(ui, id(), BUTTON)
        });
        assert!(drawn.texts().contains(&TOOLTIP), "{:?}", drawn.texts());
    }

    #[test]
    fn each_size_is_its_points() {
        let sizes = [
            (IconSize::Bar, 10.0),
            (IconSize::Find, 11.0),
            (IconSize::Close, 14.0),
            (IconSize::Window, 13.0),
            (IconSize::Add, 14.0),
        ];
        for (at, (size, points)) in sizes.into_iter().enumerate() {
            assert_eq!(size.points(), points, "size {at}");
        }
    }
}
