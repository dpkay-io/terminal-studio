//! Whether something drawn each frame while it is open has just opened: when
//! its text box takes the keyboard.

/// Whether `id` was not drawn in this window's previous frame. Called once in
/// each frame it is drawn.
///
/// Kept per window: a dialog all windows draw takes the keyboard in each of
/// them, not only in the one that drew it first.
pub fn just_shown(ctx: &egui::Context, id: egui::Id) -> bool {
    let slot = id.with("last_shown").with(ctx.viewport_id());
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data_mut(|data| {
        let last = data.get_temp::<u64>(slot);
        data.insert_temp(slot, pass);
        last
    });
    last.is_none_or(|last| last + 1 < pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_pass;

    fn frame(ctx: &egui::Context, window: egui::ViewportId, drawn: bool) -> bool {
        let mut shown = false;
        let input = egui::RawInput {
            viewport_id: window,
            viewports: std::iter::once((window, Default::default())).collect(),
            ..Default::default()
        };
        run_pass(ctx, input, |ctx| {
            shown = drawn && just_shown(ctx, egui::Id::unique("dialog"));
        });
        shown
    }

    #[test]
    fn only_the_first_frame_of_each_opening_counts() {
        let ctx = egui::Context::default();
        let main = egui::ViewportId::ROOT;
        assert!(frame(&ctx, main, true));
        assert!(!frame(&ctx, main, true));
        assert!(!frame(&ctx, main, false));
        assert!(frame(&ctx, main, true), "opened again");
    }

    #[test]
    fn each_window_has_its_own_first_frame() {
        let ctx = egui::Context::default();
        let other = egui::ViewportId::from_hash_of("other");
        assert!(frame(&ctx, egui::ViewportId::ROOT, true));
        assert!(frame(&ctx, other, true));
        assert!(!frame(&ctx, other, true));
    }
}
