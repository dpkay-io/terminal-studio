//! A row of tabs over a panel. It scrolls sideways when the tabs don't fit.

use super::animation::animated_hover;
use super::button::hovered_tab_text;
use crate::theme;

const CLOSE_GLYPH: &str = "\u{00d7}";
const MENU_OPEN_GLYPH: &str = "\u{25b4}";
const MENU_SHUT_GLYPH: &str = "\u{25be}";
const MORE_LEFT_GLYPH: &str = "\u{2039}";
const MORE_RIGHT_GLYPH: &str = "\u{203a}";
/// The line under the tab shown.
const UNDERLINE_H: f32 = 2.0;
const UNDERLINE_R: u8 = 1;
/// The shade over an end that has more tabs past it.
const FADE_W: f32 = 14.0;
/// Less than this out of view is rounding, not a hidden tab.
const FADE_FROM: f32 = 1.0;
const SCROLL_BAR_MARGIN: f32 = 1.0;

/// What goes with a tab, after it.
#[derive(Default)]
pub enum TabTrailing {
    #[default]
    None,
    /// A button that closes it, and that button's hover text.
    Close { tip: String },
    /// An arrow for a tab that stands for several: the caller opens its menu
    /// on the tab's response. The tab stays filled while `open`.
    Menu { open: bool },
}

pub struct Tab<'a> {
    id: egui::Id,
    label: &'a str,
    tip: Option<String>,
    trailing: TabTrailing,
}

impl<'a> Tab<'a> {
    /// `id` keeps the tab's hover fade: the same tab has the same one.
    pub fn new(id: egui::Id, label: &'a str) -> Self {
        Self {
            id,
            label,
            tip: None,
            trailing: TabTrailing::None,
        }
    }

    pub fn tip(mut self, tip: String) -> Self {
        self.tip = Some(tip);
        self
    }

    pub fn trailing(mut self, trailing: TabTrailing) -> Self {
        self.trailing = trailing;
        self
    }
}

/// What was drawn, by each tab's place in the list given.
pub struct TabStripResponse<const N: usize> {
    pub tabs: [Option<egui::Response>; N],
    /// The close button of each tab that has one.
    pub close: [Option<egui::Response>; N],
}

impl<const N: usize> TabStripResponse<N> {
    /// The tab clicked.
    pub fn selected(&self) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.as_ref().is_some_and(egui::Response::clicked))
    }

    /// The tab whose close button was clicked.
    pub fn closed(&self) -> Option<usize> {
        self.close
            .iter()
            .position(|button| button.as_ref().is_some_and(egui::Response::clicked))
    }
}

/// A `None` in `tabs` is a tab not shown now, so the others keep their places.
pub struct TabStrip<'a, const N: usize> {
    id: egui::Id,
    tabs: [Option<Tab<'a>>; N],
    active: Option<usize>,
}

impl<'a, const N: usize> TabStrip<'a, N> {
    /// `id` keeps how far the strip is scrolled.
    pub fn new(id: egui::Id, tabs: [Option<Tab<'a>>; N]) -> Self {
        Self {
            id,
            tabs,
            active: None,
        }
    }

    pub fn active(mut self, index: Option<usize>) -> Self {
        self.active = index;
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> TabStripResponse<N> {
        let mut response = TabStripResponse {
            tabs: std::array::from_fn(|_| None),
            close: std::array::from_fn(|_| None),
        };
        // Lent, not moved: egui boxes the closures, in every frame.
        let mut tabs = self.tabs;
        egui::Frame::NONE
            .fill(theme::active().surface0)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                let scroll = &mut ui.style_mut().spacing.scroll;
                scroll.bar_width = theme::SCROLLBAR_W_IDLE;
                scroll.handle_min_length = theme::SCROLLBAR_MIN_THUMB * 0.5;
                scroll.bar_inner_margin = SCROLL_BAR_MARGIN;
                scroll.floating_allocated_width = 0.0;
                let area = egui::ScrollArea::horizontal()
                    .id_salt(self.id)
                    .max_height(theme::HEADER_H)
                    .show(ui, |ui| {
                        ui.set_min_height(theme::HEADER_H);
                        ui.horizontal(|ui| {
                            ui.set_min_height(theme::HEADER_H);
                            ui.spacing_mut().item_spacing.x = 0.0;
                            for (index, tab) in tabs.iter_mut().enumerate() {
                                let Some(tab) = tab.take() else { continue };
                                let active = self.active == Some(index);
                                let (resp, close) = show_tab(ui, tab, active);
                                response.tabs[index] = Some(resp);
                                response.close[index] = close;
                            }
                        });
                    });
                mark_hidden_tabs(ui, &area);
            });
        response
    }
}

/// One tab and what goes after it: the tab, and its close button.
#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
fn show_tab(
    ui: &mut egui::Ui,
    tab: Tab<'_>,
    active: bool,
) -> (egui::Response, Option<egui::Response>) {
    let t = theme::active();
    let open = matches!(tab.trailing, TabTrailing::Menu { open: true });
    // Known before it is drawn, from where it was in the last frame. With the
    // keyboard it is filled as under the pointer.
    let filled = ui
        .ctx()
        .read_response(ui.next_auto_id())
        .is_some_and(|tab| tab.hovered() || tab.has_focus());
    let fade = animated_hover(ui.ctx(), tab.id, filled);
    let rest = if active {
        t.text
    } else {
        hovered_tab_text(ui, fade)
    };
    let text = egui::RichText::new(tab.label)
        .size(theme::FONT_UI_MD)
        .color(if open { t.text } else { rest });
    let resp = ui.selectable_label(active || open, text);
    if active {
        underline(ui, resp.rect);
    }
    let resp = match tab.tip {
        Some(tip) => resp.on_hover_text(tip),
        None => resp,
    };
    let close = match tab.trailing {
        TabTrailing::None => None,
        TabTrailing::Close { tip } => {
            ui.add_space(theme::SP_1);
            let glyph = egui::RichText::new(CLOSE_GLYPH)
                .size(theme::FONT_UI_MD)
                .color(t.overlay1);
            let button = egui::Button::new(glyph)
                .frame(false)
                .min_size(egui::vec2(theme::HEADER_H, theme::HEADER_H));
            Some(ui.add(button).on_hover_text(tip))
        }
        TabTrailing::Menu { open } => {
            let arrow = if open {
                MENU_OPEN_GLYPH
            } else {
                MENU_SHUT_GLYPH
            };
            ui.label(
                egui::RichText::new(arrow)
                    .size(theme::FONT_UI_SM)
                    .color(t.overlay1),
            );
            None
        }
    };
    (resp, close)
}

fn underline(ui: &egui::Ui, tab: egui::Rect) {
    let line = egui::Rect::from_min_size(
        egui::pos2(tab.min.x + theme::SP_2, tab.max.y - UNDERLINE_H),
        egui::vec2(tab.width() - theme::SP_2 * 2.0, UNDERLINE_H),
    );
    ui.painter().rect_filled(
        line,
        egui::CornerRadius::same(UNDERLINE_R),
        theme::active().accent,
    );
}

/// Shades each end of the strip that has tabs out of view.
fn mark_hidden_tabs<R>(ui: &egui::Ui, area: &egui::scroll_area::ScrollAreaOutput<R>) {
    let inner = area.inner_rect;
    let offset = area.state.clamped_offset().x;
    if offset > FADE_FROM {
        let size = egui::vec2(FADE_W, inner.height());
        let rect = egui::Rect::from_min_size(inner.left_top(), size);
        shade(ui, rect, MORE_LEFT_GLYPH);
    }
    if area.content_size.x > inner.width() + offset + FADE_FROM {
        let left_top = egui::pos2(inner.right() - FADE_W, inner.top());
        let rect = egui::Rect::from_min_max(left_top, inner.right_bottom());
        shade(ui, rect, MORE_RIGHT_GLYPH);
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "ui_kit is where the controls are built from egui"
)]
fn shade(ui: &egui::Ui, rect: egui::Rect, glyph: &str) {
    let dark = egui::Color32::from_black_alpha(theme::ALPHA_SCROLL_INDICATOR);
    ui.painter().rect_filled(rect, theme::R_NONE, dark);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(theme::FONT_UI_SM),
        theme::active().text,
    );
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::{app_context, assert_draws_like, drawn, pressed};

    const NAMES: [&str; 3] = ["Directory", "Git Diff (2)", "notes.md"];
    const TIP: &str = "Directory (\u{2318}1)";
    const CLOSE_TIP: &str = "Close tab";
    /// Where the close button is among the widgets a test looks at.
    const CLOSE: usize = 3;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Third {
        Close,
        Menu { open: bool },
    }

    fn tab_id(index: usize) -> egui::Id {
        egui::Id::unique(("tab_hover", index))
    }

    fn strip_id() -> egui::Id {
        egui::Id::unique("strip")
    }

    fn component(ui: &mut egui::Ui, active: usize, third: Third) -> Vec<egui::Response> {
        let trailing = match third {
            Third::Close => TabTrailing::Close {
                tip: CLOSE_TIP.into(),
            },
            Third::Menu { open } => TabTrailing::Menu { open },
        };
        let tabs = [
            Some(Tab::new(tab_id(0), NAMES[0]).tip(TIP.into())),
            Some(Tab::new(tab_id(1), NAMES[1])),
            Some(Tab::new(tab_id(2), NAMES[2]).trailing(trailing)),
        ];
        let strip = TabStrip::new(strip_id(), tabs)
            .active(Some(active))
            .show(ui);
        let close = strip.close.into_iter().flatten();
        strip.tabs.into_iter().flatten().chain(close).collect()
    }

    /// One of the three pasted tabs, its fade asked for once a frame: asked
    /// for twice, first as not hovered, it never got on.
    fn tab_by_hand(ui: &mut egui::Ui, index: usize, active: usize, third: Third) -> egui::Response {
        let t = theme::active();
        let is_active = active == index;
        let open = index == 2 && third == Third::Menu { open: true };
        let hover_id = tab_id(index).with("hover_anim");
        let before = ui.ctx().read_response(ui.next_auto_id());
        let hovered = before.is_some_and(|tab| tab.hovered());
        let fade = ui
            .ctx()
            .animate_bool_with_time(hover_id, hovered, theme::ANIM_FAST);
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        let rest = if is_active {
            t.text
        } else {
            let hovered = theme::readable_on(t.fg_secondary, fill);
            theme::lerp_color(t.fg_muted, hovered, fade)
        };
        let resp = ui.selectable_label(
            is_active || open,
            egui::RichText::new(NAMES[index])
                .size(theme::FONT_UI_MD)
                .color(if open { t.text } else { rest }),
        );
        if is_active {
            let line = egui::Rect::from_min_size(
                egui::pos2(resp.rect.min.x + theme::SP_2, resp.rect.max.y - 2.0),
                egui::vec2(resp.rect.width() - theme::SP_2 * 2.0, 2.0),
            );
            ui.painter()
                .rect_filled(line, egui::CornerRadius::same(1), t.accent);
        }
        if index == 0 {
            resp.on_hover_text(TIP.to_string())
        } else {
            resp
        }
    }

    /// The close button or the arrow after the third tab.
    fn after_tab_by_hand(ui: &mut egui::Ui, third: Third) -> Option<egui::Response> {
        let t = theme::active();
        match third {
            Third::Close => {
                ui.add_space(theme::SP_1);
                let x = egui::RichText::new("\u{00d7}")
                    .size(theme::FONT_UI_MD)
                    .color(t.overlay1);
                let button = egui::Button::new(x)
                    .frame(false)
                    .min_size(egui::vec2(theme::HEADER_H, theme::HEADER_H));
                Some(ui.add(button).on_hover_text(CLOSE_TIP))
            }
            Third::Menu { open } => {
                let arrow = if open { "\u{25b4}" } else { "\u{25be}" };
                let arrow = egui::RichText::new(arrow)
                    .size(theme::FONT_UI_SM)
                    .color(t.overlay1);
                ui.label(arrow);
                None
            }
        }
    }

    fn shade_by_hand(ui: &egui::Ui, rect: egui::Rect, glyph: &str) {
        ui.painter().rect_filled(
            rect,
            0.0,
            egui::Color32::from_black_alpha(theme::ALPHA_SCROLL_INDICATOR),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(theme::FONT_UI_SM),
            theme::active().text,
        );
    }

    /// The right panel's tab row as it was written out in `app.rs`.
    fn by_hand(ui: &mut egui::Ui, active: usize, third: Third) -> Vec<egui::Response> {
        let mut widgets = Vec::new();
        let mut close = None;
        egui::Frame::NONE
            .fill(theme::active().surface0)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.style_mut().spacing.scroll.bar_width = theme::SCROLLBAR_W_IDLE;
                ui.style_mut().spacing.scroll.handle_min_length = theme::SCROLLBAR_MIN_THUMB * 0.5;
                ui.style_mut().spacing.scroll.bar_inner_margin = 1.0;
                ui.style_mut().spacing.scroll.floating_allocated_width = 0.0;
                let out = egui::ScrollArea::horizontal()
                    .id_salt(strip_id())
                    .max_height(theme::HEADER_H)
                    .show(ui, |ui| {
                        ui.set_min_height(theme::HEADER_H);
                        ui.horizontal(|ui| {
                            ui.set_min_height(theme::HEADER_H);
                            ui.spacing_mut().item_spacing.x = 0.0;
                            for index in 0..NAMES.len() {
                                widgets.push(tab_by_hand(ui, index, active, third));
                                if index == 2 {
                                    close = after_tab_by_hand(ui, third);
                                }
                            }
                        });
                    });
                let inner = out.inner_rect;
                let offset = out.state.clamped_offset().x;
                if offset > 1.0 {
                    let size = egui::vec2(14.0, inner.height());
                    let rect = egui::Rect::from_min_size(inner.left_top(), size);
                    shade_by_hand(ui, rect, "\u{2039}");
                }
                if out.content_size.x > inner.width() + offset + 1.0 {
                    let left_top = egui::pos2(inner.right() - 14.0, inner.top());
                    let rect = egui::Rect::from_min_max(left_top, inner.right_bottom());
                    shade_by_hand(ui, rect, "\u{203a}");
                }
            });
        widgets.extend(close);
        widgets
    }

    const EVERY_THIRD: [Third; 3] = [
        Third::Close,
        Third::Menu { open: false },
        Third::Menu { open: true },
    ];

    #[test]
    fn each_tab_draws_as_the_pasted_code_did() {
        for third in EVERY_THIRD {
            let widgets = if third == Third::Close { 4 } else { 3 };
            for active in 0..3 {
                for widget in 0..widgets {
                    assert_draws_like(
                        |ui| component(ui, active, third).swap_remove(widget),
                        |ui| by_hand(ui, active, third).swap_remove(widget),
                    );
                }
            }
        }
    }

    /// The bug: the fade was asked for twice in each frame, first as not
    /// hovered, and never got on.
    #[test]
    fn a_tab_brightens_under_the_pointer() {
        let colours = |active, open| {
            let menu = Third::Menu { open };
            let strip = |ui: &mut egui::Ui| component(ui, active, menu);
            let at = drawn(true, None, |ui| strip(ui).swap_remove(2))
                .rect
                .center();
            let hovered = drawn(true, Some(at), |ui| strip(ui).swap_remove(2));
            let texts = hovered
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => Some(text.galley.job.sections[0].format.color),
                    _ => None,
                });
            let texts: Vec<_> = texts.take(NAMES.len()).collect();
            (texts[1], texts[2])
        };
        let t = theme::active();
        let mut full = None;
        run_ui(&app_context(), egui::RawInput::default(), |ui| {
            full = Some(hovered_tab_text(ui, 1.0));
        });
        let full = full.expect("a frame ran");
        assert_ne!(full, t.fg_muted);
        assert_eq!(colours(0, false), (t.fg_muted, full));
        assert_eq!(colours(2, false).1, t.text, "the tab shown");
        assert_eq!(colours(0, true).1, t.text, "one with its menu open");
    }

    #[test]
    fn a_narrow_strip_draws_its_fades_as_before() {
        const NARROW: f32 = 110.0;
        const FRAMES: usize = 40;
        let frames = |draw: fn(&mut egui::Ui, usize, Third) -> Vec<egui::Response>| {
            let ctx = egui::Context::default();
            let mut seen = Vec::new();
            // The wheel over the strip, once there is one.
            for frame in 0..FRAMES {
                let mut events = vec![egui::Event::PointerMoved(egui::pos2(40.0, 12.0))];
                if frame == FRAMES / 2 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(-30.0, 0.0),
                        modifiers: egui::Modifiers::NONE,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Trackpad,
                    });
                }
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let output = run_ui(&ctx, input, |ui| {
                    ui.set_max_width(NARROW);
                    draw(ui, 0, Third::Close);
                });
                seen.push(output.shapes);
            }
            seen
        };
        let expected = frames(by_hand);
        let got = frames(component);
        assert_eq!(got, expected);
        let glyphs = |shapes: &[egui::epaint::ClippedShape]| {
            let text = format!("{shapes:?}");
            [MORE_LEFT_GLYPH, MORE_RIGHT_GLYPH].map(|glyph| text.contains(glyph))
        };
        assert_eq!(glyphs(&got[FRAMES / 2 - 1]), [false, true]);
        assert_eq!(glyphs(&got[FRAMES - 1]), [true, true]);
    }

    #[test]
    fn a_click_says_which_tab_or_close_button() {
        for (widget, selected, closed) in [
            (0, Some(0), None),
            (1, Some(1), None),
            (2, Some(2), None),
            (CLOSE, None, Some(2)),
        ] {
            let at = drawn(true, None, |ui| {
                component(ui, 0, Third::Close).swap_remove(widget)
            })
            .rect
            .center();
            for enabled in [true, false] {
                let ctx = app_context();
                let mut got = (None, None);
                let mut frame = |input| {
                    run_ui(&ctx, input, |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            let tabs = [
                                Some(Tab::new(tab_id(0), NAMES[0])),
                                Some(Tab::new(tab_id(1), NAMES[1])),
                                Some(Tab::new(tab_id(2), NAMES[2]).trailing(TabTrailing::Close {
                                    tip: CLOSE_TIP.into(),
                                })),
                            ];
                            let strip = TabStrip::new(strip_id(), tabs).show(ui);
                            got.0 = got.0.or(strip.selected());
                            got.1 = got.1.or(strip.closed());
                        });
                    });
                };
                frame(egui::RawInput::default());
                frame(crate::egui_test_frames::click_at(at));
                frame(egui::RawInput::default());
                let expected = if enabled {
                    (selected, closed)
                } else {
                    (None, None)
                };
                assert_eq!(got, expected, "widget {widget}");
            }
        }
    }

    #[test]
    fn each_closable_tab_has_a_close_button_that_answers() {
        const CLOSABLE: [usize; 2] = [0, 2];
        let strip = |ui: &mut egui::Ui| {
            let close = || TabTrailing::Close {
                tip: CLOSE_TIP.into(),
            };
            let tabs = [
                Some(Tab::new(tab_id(0), NAMES[0]).trailing(close())),
                Some(Tab::new(tab_id(1), NAMES[1])),
                Some(Tab::new(tab_id(2), NAMES[2]).trailing(close())),
            ];
            TabStrip::new(strip_id(), tabs).show(ui)
        };
        for clicked in CLOSABLE {
            // The × starts where its tab ends, a gap on.
            let ctx = app_context();
            let mut at = egui::Pos2::ZERO;
            run_ui(&ctx, egui::RawInput::default(), |ui| {
                let tab = strip(ui).tabs[clicked].as_ref().expect("shown").rect;
                let into = theme::SP_1 + theme::HEADER_H / 2.0;
                at = egui::pos2(tab.max.x + into, tab.center().y);
            });
            let mut closed = None;
            run_ui(&ctx, crate::egui_test_frames::click_at(at), |ui| {
                closed = strip(ui).closed();
            });
            assert_eq!(closed, Some(clicked));
        }
    }

    #[test]
    fn a_tab_clicks_with_a_pointing_hand_unless_disabled() {
        let tab = |ui: &mut egui::Ui| component(ui, 0, Third::Close).swap_remove(1);
        assert_eq!(pressed(true, tab), (true, egui::CursorIcon::PointingHand));
        assert_eq!(pressed(false, tab), (false, egui::CursorIcon::Default));
    }

    #[test]
    fn a_hidden_tab_leaves_the_others_their_places() {
        let ctx = egui::Context::default();
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            let tabs = [
                Some(Tab::new(tab_id(0), NAMES[0])),
                None,
                Some(Tab::new(tab_id(2), NAMES[2])),
            ];
            let strip = TabStrip::new(strip_id(), tabs).show(ui);
            let shown = strip.tabs.map(|tab| tab.is_some());
            assert_eq!(shown, [true, false, true]);
            assert!(strip.close.iter().all(Option::is_none));
        });
    }

    #[test]
    fn tab_names_read_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            for (name, colour) in [("shown", t.text), ("other", t.fg_muted)] {
                let ratio = theme::contrast_between(colour, theme::rgb(t.surface0));
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {name} {ratio:.2}:1", t.id));
                }
            }
        }
        assert_eq!(unreadable, Vec::<String>::new());
    }
}
