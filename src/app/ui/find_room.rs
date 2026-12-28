//! Room above a file, note or diff while its find bar is open, so the bar
//! does not cover the first lines. A view that is scrolled down moves with
//! the room, and what is on screen stays where it is.

use std::hash::Hash;

use egui::scroll_area::State;

/// What a view had in the last frame.
#[derive(Clone, Copy)]
struct Room {
    scroll_area: egui::Id,
    height: f32,
}

/// Shows `area` with room above its content for what the find bar hides,
/// down to `covered_to` on screen; none while find is closed. `view` tells
/// the views apart.
pub(in crate::app) fn show_with_room(
    ui: &mut egui::Ui,
    mut area: egui::ScrollArea,
    view: impl Hash + std::fmt::Debug,
    covered_to: Option<f32>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let key = egui::Id::unique(("find_room", view));
    let height = covered_to.map_or(0.0, |y| (y - ui.cursor().top()).max(0.0));
    let before = ui.data(|d| d.get_temp::<Room>(key));
    if let Some(before) = before.filter(|before| before.height != height) {
        let offset =
            State::load(ui.ctx(), before.scroll_area).map_or(0.0, |state| state.clamped_offset().y);
        // At the top the content moves down, out from under the bar.
        if offset > 0.0 {
            area = area.vertical_scroll_offset((offset + height - before.height).max(0.0));
        }
    }
    let shown = area.show(ui, |ui| {
        ui.add_space(height);
        add_contents(ui);
    });
    let now = Room {
        scroll_area: shown.id,
        height,
    };
    ui.data_mut(|d| d.insert_temp(key, now));
}
