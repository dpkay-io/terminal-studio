use crate::theme;

// ── Drag divider ───────────────────────────────────────────────────────────

pub fn drag_divider(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    idle_color: egui::Color32,
    active_color: egui::Color32,
) -> f32 {
    let resp = ui.interact(rect, id, egui::Sense::DRAG);
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let is_active = resp.hovered() || resp.dragged();
    let anim_t = ui
        .ctx()
        .animate_bool_with_time(id.with("div_anim"), is_active, theme::ANIM_FAST);
    let color = theme::lerp_color(idle_color, active_color, anim_t);

    let line_w = rect.width() * 0.6;
    let line_x = rect.center().x - line_w * 0.5;
    let line_y = rect.center().y;
    ui.painter().line_segment(
        [
            egui::pos2(line_x, line_y),
            egui::pos2(line_x + line_w, line_y),
        ],
        egui::Stroke::new(theme::STROKE_THIN, color),
    );
    resp.drag_delta().y
}
