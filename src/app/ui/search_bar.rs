use crate::theme;
use crate::ui_kit::TextEditFontHint as _;

/// Outcome returned by [`search_bar_persistent`] so the caller can react to user actions.
pub(crate) struct SearchBarResponse {
    /// The inner [`egui::Response`] of the text input.
    pub response: egui::Response,
    /// `true` when the user pressed Escape while the input was focused.
    pub escaped: bool,
}

/// A search box; `request_focus` gives it the keyboard.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 12")]
pub(crate) fn search_bar_persistent(
    ui: &mut egui::Ui,
    query: &mut String,
    icon: &str,
    hint: &str,
    id: egui::Id,
    request_focus: bool,
) -> SearchBarResponse {
    let mut escaped = false;
    let mut inner_resp: Option<egui::Response> = None;
    let t = theme::active();

    let container_w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(container_w, theme::SEARCH_BAR_H),
        egui::Sense::hover(),
    );

    let has_focus = ui.memory(|m| m.has_focus(id));
    let border_color = if has_focus {
        t.border_focus
    } else {
        t.border_subtle
    };

    ui.painter().rect_filled(rect, theme::R_SM, t.bg_input);
    ui.painter().rect_stroke(
        rect,
        theme::R_SM,
        egui::Stroke::new(theme::STROKE_THIN, border_color),
        egui::StrokeKind::Middle,
    );

    let inner_rect = rect.shrink2(egui::vec2(theme::SP_3, theme::SP_0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = theme::SP_2;
            ui.label(
                egui::RichText::new(icon)
                    .size(theme::FONT_UI_SM)
                    .color(t.fg_muted),
            );
            let te = egui::TextEdit::singleline(query)
                .desired_width(ui.available_width())
                .font_with_hint(egui::FontId::proportional(theme::FONT_UI_SM), hint)
                .frame(crate::theme::frameless_text_edit())
                .id(id);
            let r = ui.add(te);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                escaped = true;
            }
            if request_focus {
                r.request_focus();
            }
            inner_resp = Some(r);
        });
    });

    SearchBarResponse {
        response: inner_resp.unwrap(),
        escaped,
    }
}
