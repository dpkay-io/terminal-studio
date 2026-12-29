//! Fades between two looks, such as at rest and under the pointer.

use crate::theme;

/// How far the fade kept under `id` has got, from 0 (off) to 1 (on).
///
/// Kept per window: egui has one set of fades for the whole app, and what two
/// windows both draw (a workspace's card, the first split's divider) has the
/// same id in each. Ask for it once a frame.
#[expect(clippy::disallowed_methods, reason = "the one place that asks egui")]
pub fn fade(ctx: &egui::Context, id: egui::Id, on: bool) -> f32 {
    ctx.animate_bool_with_time(id.with(ctx.viewport_id()), on, theme::ANIM_FAST)
}

/// [`fade`] for what brightens under the pointer.
pub fn animated_hover(ctx: &egui::Context, id: egui::Id, hovered: bool) -> f32 {
    fade(ctx, id.with("hover_anim"), hovered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;

    #[test]
    fn a_fade_in_one_window_leaves_the_same_thing_in_another_alone() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("card");
        let other = egui::ViewportId::from_hash_of("other window");
        let frame = |viewport_id, time: f64, hovered| {
            let mut input = egui::RawInput {
                viewport_id,
                time: Some(time),
                ..Default::default()
            };
            input.viewports.entry(viewport_id).or_default();
            let mut at = 0.0;
            run_ui(&ctx, input, |ui| at = animated_hover(ui.ctx(), id, hovered));
            at
        };
        let mut hovered = Vec::new();
        for step in 0..10 {
            let time = f64::from(step) * 0.05;
            hovered.push(frame(egui::ViewportId::ROOT, time, true));
            assert_eq!(frame(other, time, false), 0.0, "frame {step}");
        }
        assert_eq!(hovered.last(), Some(&1.0));
        assert!(hovered.is_sorted(), "it only brightens: {hovered:?}");
    }
}
