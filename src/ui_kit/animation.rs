use crate::theme;

/// How far the hover fade kept under `id` has got, from 0 to 1.
pub fn animated_hover(ctx: &egui::Context, id: egui::Id, hovered: bool) -> f32 {
    ctx.animate_bool_with_time(id.with("hover_anim"), hovered, theme::ANIM_FAST)
}
