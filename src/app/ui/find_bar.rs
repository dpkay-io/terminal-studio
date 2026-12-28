//! The find bar over the focused tab, the same for a terminal and for a file,
//! note or diff: the box, ▲ ▼ and "3/12". What it finds in is the caller's.

use crate::theme;
use crate::ui_kit::{self, IconButton, IconSize, TextEditFontHint as _};

const BAR_W: f32 = 320.0;
const BAR_H: f32 = 30.0;
/// In a narrow tab the bar gives way down to this: what the narrowest
/// split has room for.
const BAR_MIN_W: f32 = 56.0;
/// Kept free beside the bar in a narrow tab, both sides together.
const BAR_MARGINS: f32 = 24.0;
/// From the tab's top right corner.
const BAR_INSET: f32 = 8.0;
/// Room for ▲ ▼ and the count.
const CONTROLS_W: f32 = 110.0;
/// First the count, then the buttons give way to a box narrower than this
/// (Enter goes from match to match too).
const INPUT_MIN_W: f32 = 60.0;
const BUTTON_SIZE: f32 = 18.0;
const BUTTONS_INDENT: f32 = 4.0;
const BUTTON_GAP: f32 = 2.0;
const INPUT_INDENT: egui::Vec2 = egui::vec2(6.0, 4.0);

/// The match to go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum FindStep {
    Previous,
    Next,
}

/// What was done in the bar this frame.
pub(in crate::app) struct FindBar {
    /// The text was edited.
    pub(in crate::app) changed: bool,
    pub(in crate::app) step: Option<FindStep>,
    bar: egui::Rect,
    /// `None` in a tab too narrow for the count.
    count_center: Option<egui::Pos2>,
}

/// The find box; one per window.
pub(in crate::app) fn find_box_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique("find_box").with(ctx.viewport_id())
}

/// Where the bar of a tab drawn in `tab` goes.
fn bar_rect(tab: egui::Rect) -> egui::Rect {
    let width = BAR_W.min(tab.width() - BAR_MARGINS).max(BAR_MIN_W);
    egui::Rect::from_min_size(
        egui::pos2(tab.max.x - width - BAR_INSET, tab.min.y + BAR_INSET),
        egui::vec2(width, BAR_H),
    )
}

/// The bar of a tab drawn in `tab` hides what is above this.
pub(in crate::app) fn covered_to(tab: egui::Rect) -> f32 {
    bar_rect(tab).bottom()
}

/// What is beside the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Controls {
    ButtonsAndCount,
    Buttons,
    Nothing,
}

impl Controls {
    fn of_bar(bar_w: f32) -> Self {
        [Self::ButtonsAndCount, Self::Buttons]
            .into_iter()
            .find(|c| bar_w - INPUT_INDENT.x - c.width() >= INPUT_MIN_W)
            .unwrap_or(Self::Nothing)
    }

    fn width(self) -> f32 {
        match self {
            Self::ButtonsAndCount => CONTROLS_W,
            Self::Buttons => 2.0 * (BUTTONS_INDENT + BUTTON_SIZE) + BUTTON_GAP,
            Self::Nothing => INPUT_INDENT.x,
        }
    }
}

impl FindBar {
    /// Draws the bar at the top right of `tab`. `own_box` is the tab's own
    /// text box, which the bar takes the keyboard from while it is open.
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
    pub(in crate::app) fn show(
        ui: &mut egui::Ui,
        tab: egui::Rect,
        query: &mut String,
        own_box: Option<egui::Id>,
        modal_open: bool,
    ) -> Self {
        let t = theme::active();
        let bar = bar_rect(tab);
        ui.painter().rect_filled(bar, theme::R_MD, t.surface0);
        ui.painter().rect_stroke(
            bar,
            theme::R_MD,
            egui::Stroke::new(theme::STROKE_THIN, t.overlay0),
            egui::StrokeKind::Middle,
        );

        let controls = Controls::of_bar(bar.width());
        let controls_x = bar.max.x - controls.width();
        let input = egui::Rect::from_min_max(
            bar.min + INPUT_INDENT,
            egui::pos2(controls_x, bar.max.y - INPUT_INDENT.y),
        );
        let field = ui.put(
            input,
            egui::TextEdit::singleline(query)
                .id(find_box_id(ui.ctx()))
                .desired_width(input.width())
                .font_with_hint(egui::FontId::monospace(theme::FONT_UI_MD), "Search\u{2026}"),
        );
        // Enter takes the keyboard from the box, which gets it back below.
        let has_keys = field.has_focus() || field.lost_focus();
        keep_keyboard(&field, own_box, modal_open);

        let mut clicked = None;
        let mut count_center = None;
        if controls != Controls::Nothing {
            ui.painter().line_segment(
                [
                    egui::pos2(controls_x, bar.min.y + theme::SP_2),
                    egui::pos2(controls_x, bar.max.y - theme::SP_2),
                ],
                egui::Stroke::new(theme::STROKE_THIN, t.border_subtle),
            );
            let previous = egui::Rect::from_min_size(
                egui::pos2(
                    controls_x + BUTTONS_INDENT,
                    bar.center().y - BUTTON_SIZE / 2.0,
                ),
                egui::Vec2::splat(BUTTON_SIZE),
            );
            let next = previous.translate(egui::vec2(BUTTON_SIZE + BUTTON_GAP, 0.0));
            let mut button = |name: &str, rect: egui::Rect, icon: &str, step: FindStep| {
                let id = find_box_id(ui.ctx()).with(name);
                let button = IconButton::new(icon)
                    .size(IconSize::Find)
                    .colour(t.subtext0);
                if button.show_at(ui, id, rect).clicked() {
                    clicked = Some(step);
                }
            };
            button("previous", previous, "\u{25B2}", FindStep::Previous);
            button("next", next, "\u{25BC}", FindStep::Next);
            count_center = (controls == Controls::ButtonsAndCount)
                .then(|| egui::pos2((next.max.x + bar.max.x) / 2.0, bar.center().y));
        }
        let by_key = has_keys.then(|| step_by_key(ui)).flatten();

        Self {
            changed: field.changed(),
            step: clicked.or(by_key),
            bar,
            count_center,
        }
    }

    /// Draws "3/12" once the caller has searched: the `current` of `found`
    /// matches for `query`. Without room for it, a red edge says "none".
    #[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
    pub(in crate::app) fn show_count(
        &self,
        ui: &egui::Ui,
        query: &str,
        current: Option<usize>,
        found: usize,
    ) {
        if query.is_empty() {
            return;
        }
        let Some(center) = self.count_center else {
            if found == 0 {
                let edge = egui::Stroke::new(theme::STROKE_THIN, theme::active().error);
                let inside = egui::StrokeKind::Middle;
                ui.painter()
                    .rect_stroke(self.bar, theme::R_MD, edge, inside);
            }
            return;
        };
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            count_text(current, found),
            egui::FontId::monospace(theme::FONT_UI_SM),
            theme::active().subtext0,
        );
    }
}

fn count_text(current: Option<usize>, found: usize) -> String {
    match found {
        0 => "0/0".to_owned(),
        _ => format!("{}/{found}", current.unwrap_or(0) + 1),
    }
}

/// Enter or F3: on, with Shift: back.
fn step_by_key(ui: &egui::Ui) -> Option<FindStep> {
    ui.input(|i| {
        let pressed = i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::F3);
        pressed.then_some(if i.modifiers.shift {
            FindStep::Previous
        } else {
            FindStep::Next
        })
    })
}

/// The box takes the keyboard as the bar opens and keeps it from the tab
/// under it (`own_box`, a terminal, a button) — never from a dialog or from
/// another text box the user went to: a search, a rename, the notes.
fn keep_keyboard(field: &egui::Response, own_box: Option<egui::Id>, modal_open: bool) {
    let ctx = &field.ctx;
    let opened = ui_kit::just_shown(ctx, field.id);
    if modal_open {
        return;
    }
    let focused = ctx.memory(|m| m.focused());
    let typing_elsewhere = focused != Some(field.id)
        && focused != own_box
        && crate::app::key_capture::text_box_focused(ctx, focused);
    if opened || !typing_elsewhere {
        field.request_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    /// A tab with a text box and the bar, and another box in a panel.
    #[derive(Default)]
    struct Screen {
        ctx: egui::Context,
        query: String,
        tab_text: String,
        other_text: String,
    }

    #[derive(Default, Clone, Copy)]
    struct Frame {
        other_takes_keyboard: bool,
        modal_open: bool,
        bar_closed: bool,
    }

    impl Screen {
        #[expect(
            clippy::disallowed_methods,
            reason = "plain boxes to move the keyboard between"
        )]
        fn frame(&mut self, frame: Frame, typed: &str) {
            let ctx = self.ctx.clone();
            let input = egui::RawInput {
                events: (!typed.is_empty())
                    .then(|| egui::Event::Text(typed.to_owned()))
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let _ = run_ui(&ctx, input, |ui| {
                let other = ui.text_edit_singleline(&mut self.other_text);
                if frame.other_takes_keyboard {
                    other.request_focus();
                }
                let own = ui.text_edit_singleline(&mut self.tab_text);
                if frame.bar_closed {
                    own.request_focus();
                    return;
                }
                let tab = ui.max_rect();
                FindBar::show(ui, tab, &mut self.query, Some(own.id), frame.modal_open);
            });
        }
    }

    #[test]
    fn it_counts_from_one_and_fits_a_narrow_tab() {
        assert_eq!(count_text(None, 0), "0/0");
        assert_eq!(count_text(Some(2), 12), "3/12");
        let tab = |width| egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 400.0));
        assert_eq!(bar_rect(tab(900.0)).width(), BAR_W);
        assert!(tab(200.0).contains_rect(bar_rect(tab(200.0))));
        assert_eq!(bar_rect(tab(50.0)).width(), BAR_MIN_W);
        assert!(
            tab(80.0).contains_rect(bar_rect(tab(80.0))),
            "the narrowest"
        );
        for (width, beside) in [
            (BAR_W, Controls::ButtonsAndCount),
            (176.0, Controls::ButtonsAndCount),
            // The bug: the box was four points wide.
            (120.0, Controls::Buttons),
            (100.0, Controls::Nothing),
        ] {
            assert_eq!(Controls::of_bar(width), beside, "{width}");
            assert!(width - INPUT_INDENT.x - beside.width() >= INPUT_MIN_W);
        }
    }

    #[test]
    fn it_takes_the_keyboard_from_its_tab_as_it_opens() {
        let mut screen = Screen::default();
        let closed = Frame {
            bar_closed: true,
            ..Default::default()
        };
        screen.frame(closed, "");
        screen.frame(closed, "tab");
        screen.frame(Frame::default(), "");
        screen.frame(Frame::default(), "find");
        assert_eq!(
            (screen.tab_text.as_str(), screen.query.as_str()),
            ("tab", "find")
        );
    }

    #[test]
    fn it_leaves_the_keyboard_to_another_box_the_user_went_to() {
        let mut screen = Screen::default();
        screen.frame(Frame::default(), "");
        let went_there = Frame {
            other_takes_keyboard: true,
            ..Default::default()
        };
        screen.frame(went_there, "");
        screen.frame(Frame::default(), "a");
        screen.frame(Frame::default(), "b");
        assert_eq!(
            (screen.other_text.as_str(), screen.query.as_str()),
            ("ab", "")
        );
    }

    #[test]
    fn it_never_takes_the_keyboard_while_a_dialog_is_open() {
        let mut screen = Screen::default();
        let dialog = Frame {
            modal_open: true,
            ..Default::default()
        };
        screen.frame(dialog, "");
        screen.frame(dialog, "x");
        assert_eq!(screen.query, "");
        screen.frame(Frame::default(), "");
        screen.frame(Frame::default(), "y");
        assert_eq!(screen.query, "y", "it has it once the dialog is gone");
    }
}
