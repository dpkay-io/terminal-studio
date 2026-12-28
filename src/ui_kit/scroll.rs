//! The scroll areas the app has more than one of.

use egui::AsIdSalt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollKind {
    /// A list of a side panel: down, with a bar that takes no room and is
    /// not seen. This is set on the `Ui` it is in, not only inside it.
    Panel,
    /// Down, and keeps all its room however little is in it.
    Page,
    /// Down and across, and keeps all its room.
    Document,
}

/// The area for a `kind`; `id` keeps how far it is scrolled.
pub fn scroll_area(ui: &mut egui::Ui, id: impl AsIdSalt, kind: ScrollKind) -> egui::ScrollArea {
    let area = match kind {
        ScrollKind::Panel => {
            let scroll = &mut ui.spacing_mut().scroll;
            scroll.bar_width = 0.0;
            scroll.floating_allocated_width = 0.0;
            scroll.floating_width = 0.0;
            return egui::ScrollArea::vertical().id_salt(id);
        }
        ScrollKind::Page => egui::ScrollArea::vertical(),
        ScrollKind::Document => egui::ScrollArea::both(),
    };
    area.id_salt(id).auto_shrink([false; 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_ui;
    use crate::ui_kit::testing::app_context;

    const ID: (&str, u32) = ("scroll", 7);
    const ROWS: usize = 60;
    const JUMP_AT: usize = 15;
    const LONG: &str = "a line much wider than the area it is scrolled in, so that it goes across";

    fn by_hand(ui: &mut egui::Ui, kind: ScrollKind) -> egui::ScrollArea {
        match kind {
            ScrollKind::Panel => {
                ui.spacing_mut().scroll.bar_width = 0.0;
                ui.spacing_mut().scroll.floating_allocated_width = 0.0;
                ui.spacing_mut().scroll.floating_width = 0.0;
                egui::ScrollArea::vertical().id_salt(ID)
            }
            ScrollKind::Page => egui::ScrollArea::vertical()
                .id_salt(ID)
                .auto_shrink([false; 2]),
            ScrollKind::Document => egui::ScrollArea::both().id_salt(ID).auto_shrink([false; 2]),
        }
    }

    type Make = fn(&mut egui::Ui, ScrollKind) -> egui::ScrollArea;

    /// Each frame's drawing and the area's place, id and offset, while the
    /// wheel goes over it: few rows, then more than fit.
    fn frames(make: Make, kind: ScrollKind, rows: usize) -> Vec<String> {
        let ctx = app_context();
        (0..30)
            .map(|frame| {
                let mut events = vec![egui::Event::PointerMoved(egui::pos2(20.0, 20.0))];
                if frame == 5 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(-40.0, -40.0),
                        modifiers: egui::Modifiers::NONE,
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Trackpad,
                    });
                }
                let input = egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(200.0, 150.0),
                    )),
                    ..Default::default()
                };
                let mut area = String::new();
                let output = run_ui(&ctx, input, |ui| {
                    let out = make(ui, kind).show(ui, |ui| {
                        for row in 0..rows {
                            let line = egui::Label::new(format!("{row} {LONG}")).extend();
                            let line = ui.add(line);
                            // Asked for from inside: what animating changes.
                            if frame == JUMP_AT && row + 1 == rows {
                                line.scroll_to_me(Some(egui::Align::BOTTOM));
                            }
                        }
                    });
                    let after = ui.available_rect_before_wrap();
                    let bar = ui.spacing().scroll.bar_width;
                    area = format!(
                        "{:?} {:?} {:?} {after:?} {bar}",
                        out.id,
                        out.inner_rect,
                        out.state.clamped_offset()
                    );
                });
                format!("{area} {:?}", output.shapes)
            })
            .collect()
    }

    #[test]
    fn each_kind_scrolls_and_draws_as_the_area_it_replaces() {
        for kind in [ScrollKind::Panel, ScrollKind::Page, ScrollKind::Document] {
            for rows in [2, ROWS] {
                let make: Make = |ui, kind| scroll_area(ui, ID, kind);
                assert_eq!(
                    frames(make, kind, rows),
                    frames(by_hand, kind, rows),
                    "{kind:?} with {rows} rows"
                );
            }
        }
    }

    /// Editors and diffs turn the animation off on what they are given.
    #[test]
    fn an_area_told_not_to_animate_does_not() {
        for kind in [ScrollKind::Page, ScrollKind::Document] {
            let still: Make = |ui, kind| scroll_area(ui, ID, kind).animated(false);
            let still_by_hand: Make = |ui, kind| by_hand(ui, kind).animated(false);
            let got = frames(still, kind, ROWS);
            assert_eq!(got, frames(still_by_hand, kind, ROWS), "{kind:?}");
            assert_ne!(got, frames(by_hand, kind, ROWS), "{kind:?} animated");
        }
    }
}
