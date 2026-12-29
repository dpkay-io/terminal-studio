//! When a frame's input came. Input can wait a few frames for its turn
//! (`typing_order`); a question that opened meanwhile was not on screen yet
//! when it was typed.

fn slot(window: egui::ViewportId) -> egui::Id {
    egui::Id::unique("when_input_came").with(window)
}

/// Before `window`'s frame: its input came in that window's pass `pass`.
pub fn note_when_input_came(ctx: &egui::Context, window: egui::ViewportId, pass: u64) {
    ctx.data_mut(|data| data.insert_temp(slot(window), pass));
}

/// The pass of this window its input came in: this one, unless it waited.
pub fn input_came_in(ctx: &egui::Context) -> u64 {
    let (slot, pass) = (slot(ctx.viewport_id()), ctx.cumulative_pass_nr());
    ctx.data(|data| data.get_temp(slot)).unwrap_or(pass)
}
