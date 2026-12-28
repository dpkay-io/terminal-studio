//! Checkboxes, radio choices and drop-downs that show the pointing hand. egui
//! gives it to its buttons only (`interact_cursor`, set in the theme).

use egui::{CursorIcon, IntoAtoms, Response, Ui, WidgetText};

pub fn checkbox<'a>(ui: &mut Ui, checked: &'a mut bool, label: impl IntoAtoms<'a>) -> Response {
    ui.checkbox(checked, label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

pub fn radio<'a>(ui: &mut Ui, selected: bool, label: impl IntoAtoms<'a>) -> Response {
    ui.radio(selected, label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// A drop-down that shows `selected`, with `entries` in its list.
pub fn drop_down(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: impl Into<WidgetText>,
    entries: impl FnOnce(&mut Ui),
) -> Response {
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(selected)
        .show_ui(ui, entries)
        .response
        .on_hover_cursor(CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pointer over what `add` draws first, with the app's own style.
    fn pointer_over(enabled: bool, add: impl Fn(&mut Ui) -> Response) -> CursorIcon {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(crate::theme::apply_widget_metrics);
        let mut at = None;
        let mut pointer = CursorIcon::Default;
        // egui finds what is under the pointer from the frame before.
        for _ in 0..3 {
            let mut input = egui::RawInput::default();
            input.events.extend(at.map(egui::Event::PointerMoved));
            let output = crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                ui.add_enabled_ui(enabled, |ui| at = Some(add(ui).rect.center()));
            });
            pointer = output.platform_output.cursor_icon;
        }
        pointer
    }

    type Control = (&'static str, fn(&mut Ui) -> Response);
    const CONTROLS: [Control; 7] = [
        ("checkbox", |ui| checkbox(ui, &mut false, "Save")),
        ("radio choice", |ui| radio(ui, false, "Name")),
        ("drop-down", |ui| drop_down(ui, "level", "Info", |_| {})),
        ("button, menu entry", |ui| ui.button("Copy")),
        ("list entry", |ui| ui.selectable_label(false, "All")),
        ("menu", |ui| ui.menu_button("New", |_| {}).response),
        ("submenu", |ui| {
            egui::containers::menu::SubMenuButton::new("Labels")
                .ui(ui, |_| {})
                .0
        }),
    ];

    #[test]
    fn everything_to_click_shows_the_pointing_hand() {
        for (name, control) in CONTROLS {
            assert_eq!(
                pointer_over(true, control),
                CursorIcon::PointingHand,
                "{name}"
            );
        }
    }

    #[test]
    fn what_cannot_be_clicked_now_keeps_the_arrow() {
        for (name, control) in CONTROLS {
            assert_eq!(pointer_over(false, control), CursorIcon::Default, "{name}");
        }
    }

    #[test]
    fn plain_text_keeps_the_arrow_or_the_text_cursor() {
        let pointer = pointer_over(true, |ui| ui.label("Saved"));
        assert_ne!(pointer, CursorIcon::PointingHand);
    }
}
