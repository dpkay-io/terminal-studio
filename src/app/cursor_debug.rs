//! TEMPORARY (issue #76 investigation): with `TS_DEBUG_CURSOR=1`, prints to
//! stderr each window frame whose pointer position (as egui sees it) or
//! asked-for cursor differs from the last, with the window's position, so
//! the X server's pointer can be compared with egui's.

use std::sync::Mutex;

type FrameState = (Option<(i32, i32)>, String, Option<(i32, i32)>);

static LAST: Mutex<Option<FrameState>> = Mutex::new(None);

pub(super) fn log_frame(ctx: &egui::Context) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("TS_DEBUG_CURSOR").is_some()) {
        return;
    }
    let round = |p: egui::Pos2| (p.x.round() as i32, p.y.round() as i32);
    let (pointer, outer) = ctx.input(|i| {
        (
            i.pointer.latest_pos().map(round),
            i.viewport().outer_rect.map(|r| round(r.min)),
        )
    });
    let cursor = format!("{:?}", ctx.output(|o| o.cursor_icon));
    let state = (pointer, cursor, outer);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref() != Some(&state) {
        eprintln!(
            "cursor_debug frame={} pointer={:?} cursor={} window_at={:?}",
            ctx.cumulative_pass_nr(),
            state.0,
            state.1,
            state.2
        );
        *last = Some(state);
    }
}
