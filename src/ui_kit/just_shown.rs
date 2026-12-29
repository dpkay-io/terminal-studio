//! Whether something drawn each frame while it is open has just opened: when
//! its text box takes the keyboard.

/// Whether `id` was not drawn in this window's previous frame, not counting
/// those it drew nothing in ([`nothing_drawn`]). Called once in each frame it
/// is drawn.
///
/// Kept per window: a dialog all windows draw takes the keyboard in each of
/// them, not only in the one that drew it first.
pub fn just_shown(ctx: &egui::Context, id: egui::Id) -> bool {
    let slot = id.with("last_shown").with(ctx.viewport_id());
    let pass = drawn_pass_nr(ctx);
    let last = ctx.data_mut(|data| {
        let last = data.get_temp::<u64>(slot);
        data.insert_temp(slot, pass);
        last
    });
    last.is_none_or(|last| last + 1 < pass)
}

/// This window draws nothing in this frame, as it is minimized. What was open
/// in it still is, and doesn't take the keyboard again once it is back.
pub fn nothing_drawn(ctx: &egui::Context) {
    let slot = not_drawn_slot(ctx);
    ctx.data_mut(|data| *data.get_temp_mut_or_default::<u64>(slot) += 1);
}

/// The number of this pass among those the window drew something in. While it
/// draws nothing, that of the last one.
pub(super) fn drawn_pass_nr(ctx: &egui::Context) -> u64 {
    let slot = not_drawn_slot(ctx);
    let not_drawn = ctx.data(|data| data.get_temp::<u64>(slot));
    ctx.cumulative_pass_nr() - not_drawn.unwrap_or_default()
}

/// How many frames this window drew nothing in.
fn not_drawn_slot(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique("frames_not_drawn").with(ctx.viewport_id())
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

    /// The bug: a find bar left open took the keyboard from the notes when a
    /// minimized window was back.
    #[test]
    fn frames_that_draw_nothing_close_nothing() {
        let ctx = egui::Context::default();
        let main = egui::ViewportId::ROOT;
        let away = || {
            for _ in 0..3 {
                run_pass(&ctx, egui::RawInput::default(), nothing_drawn);
            }
        };
        frame(&ctx, main, true);
        away();
        assert!(!frame(&ctx, main, true), "still open");
        away();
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
