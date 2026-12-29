/// Room for a row of a list whose rows come and go, and what paints it. `id`
/// tells what the row stands for. egui would number it by its place, and
/// remembers a press and an open menu by that: as a row above went, they
/// were the next row's.
pub fn allocate_row(
    ui: &mut egui::Ui,
    id: egui::Id,
    size: egui::Vec2,
    sense: egui::Sense,
) -> (egui::Response, egui::Painter) {
    let (_, rect) = ui.allocate_space(size);
    (ui.interact(rect, id, sense), ui.painter_at(rect))
}

/// Moves the selection of a list of `count` rows, not empty, by the arrow
/// keys, and into it when it got shorter.
pub fn step_selection(selected: &mut usize, count: usize, up: bool, down: bool) {
    let last = count.saturating_sub(1);
    let from = (*selected).min(last);
    *selected = match (up, down) {
        (true, false) => from.saturating_sub(1),
        (false, true) => (from + 1).min(last),
        _ => from,
    };
}

/// Selects `row` when the mouse is moved to it. One that only rests there
/// does not: the keys would not get away from it. When `by_keys`, the
/// selected row is scrolled into view; the mouse is on a row in view.
pub fn select_row(response: &egui::Response, row: usize, selected: &mut usize, by_keys: bool) {
    let is_moved = response
        .ctx
        .input(|i| i.pointer.delta() != egui::Vec2::ZERO);
    if response.hovered() && is_moved {
        if *selected != row {
            *selected = row;
            response.ctx.request_repaint();
        }
    } else if by_keys && *selected == row {
        response.scroll_to_me(Some(egui::Align::Center));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::ListRow;

    #[test]
    fn the_arrow_keys_stay_in_the_list() {
        let step = |from, count, up, down| {
            let mut selected = from;
            step_selection(&mut selected, count, up, down);
            selected
        };
        assert_eq!(step(1, 3, false, true), 2);
        assert_eq!(step(2, 3, false, true), 2);
        assert_eq!(step(1, 3, true, false), 0);
        assert_eq!(step(0, 3, true, false), 0);
        assert_eq!(step(1, 3, true, true), 1);
        assert_eq!(step(9, 3, false, false), 2, "it got shorter");
        assert_eq!(step(9, 3, true, false), 1);
    }

    /// The bug: a tab that closed by itself while the mouse was down on
    /// another made the click choose the one below that.
    #[test]
    fn a_row_pressed_is_the_one_clicked_though_one_above_it_goes() {
        let ctx = egui::Context::default();
        let size = egui::vec2(100.0, 20.0);
        let mut frame = |rows: &[&'static str], pressed: Option<bool>| {
            let pos = egui::pos2(50.0, 30.0);
            let button = pressed.map(|pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size * 5.0)),
                events: [Some(egui::Event::PointerMoved(pos)), button]
                    .into_iter()
                    .flatten()
                    .collect(),
                ..Default::default()
            };
            let mut clicked = None;
            run_ui(&ctx, input, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for &row in rows {
                    let id = egui::Id::unique(row);
                    let (response, _) = allocate_row(ui, id, size, egui::Sense::click());
                    if response.clicked() {
                        clicked = Some(row);
                    }
                }
            });
            clicked
        };
        frame(&["a", "b", "c"], None);
        frame(&["a", "b", "c"], Some(true));
        frame(&["b", "c"], None);
        assert_eq!(frame(&["b", "c"], Some(false)), Some("b"));
    }

    /// The bug: with the mouse resting on the palette's list, the row under
    /// it was selected again in each frame, so that the arrow keys moved
    /// nothing and Enter ran whatever was there.
    #[test]
    fn only_a_moving_mouse_selects() {
        const ROWS: usize = 40;
        let ctx = egui::Context::default();
        let mut selected = 0;
        let mut rows = vec![egui::Rect::NOTHING; ROWS];
        let mut frame = |events: Vec<egui::Event>, down: bool, selected: &mut usize| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                events,
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                step_selection(selected, ROWS, false, down);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (row, rect) in rows.iter_mut().enumerate() {
                        let id = egui::Id::unique(("row", row));
                        let response = ListRow::new(id)
                            .width(200.0)
                            .selected(*selected == row)
                            .show(ui);
                        *rect = response.rect;
                        select_row(&response, row, selected, down);
                    }
                });
            });
            rows.clone()
        };
        let drawn = frame(Vec::new(), false, &mut selected);
        let to = |row: usize| vec![egui::Event::PointerMoved(drawn[row].center())];
        frame(to(1), false, &mut selected);
        frame(to(2), false, &mut selected);
        assert_eq!(selected, 2, "moved there");
        for expected in 3..ROWS {
            frame(Vec::new(), true, &mut selected);
            frame(Vec::new(), false, &mut selected);
            assert_eq!(selected, expected, "at rest on another row");
        }
        for _ in 0..60 {
            frame(Vec::new(), false, &mut selected);
        }
        let last = frame(Vec::new(), false, &mut selected)[ROWS - 1];
        assert!(last.max.y <= 200.0, "scrolled into view: {last:?}");
    }
}
