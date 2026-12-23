//! The left and right side panels' one show path: resizable, and dragged
//! past their minimum width they snap shut; shown and hidden at once.

/// Shows `panel` while `*open`, `*width` wide (its outer width, which egui
/// falls back to whenever it has no state of its own for the panel), and
/// returns the width it was shown at (`None` while it is closed).
///
/// Dragging its edge below the panel's minimum width closes it (`*open`
/// turns false). `*width` follows the panel only while no button is held,
/// so a drag that ends in a snap leaves it at the width from before the
/// drag, never at the minimum the drag passed through: the panel reopens as
/// it was, by whatever opened it before (a title bar button, a shortcut, the
/// View menu).
///
/// egui's collapsible panel also slides open and shut and closes on a
/// double-click on its edge. Neither is wanted: a toggle shows or hides the
/// panel at once, as before, so the panes beside it resize once rather than
/// on every frame of a slide, and only a drag closes it. The panel is drawn
/// only while open, so egui's slide never starts (its animation is only
/// ever asked for "open", from the first frame), and a double-click is
/// undone in the frame it happens.
///
/// A closed panel can't be dragged back open (egui's `drag_to_open`): its
/// grab strip would sit on the window's edge, where the frameless window's
/// own resize edge is on Linux and Windows.
pub(in crate::app) fn show_snap_to_hide(
    ui: &mut egui::Ui,
    panel: egui::Panel,
    open: &mut bool,
    width: &mut f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> Option<f32> {
    if !*open {
        // The ids of the widgets after the panel stay the same either way,
        // as egui keeps them for a hidden collapsible panel.
        ui.skip_ahead_auto_ids(1);
        return None;
    }
    let shown = panel
        .default_size(*width)
        .drag_to_open(false)
        .show_collapsible(ui, open, add_contents)
        .map(|shown| shown.response.rect.width());
    if ui.input(|i| {
        i.pointer
            .button_double_clicked(egui::PointerButton::Primary)
    }) {
        *open = true;
    }
    let settled = !ui.input(|i| i.pointer.any_down());
    if let (Some(shown), true, true) = (shown, *open, settled) {
        *width = shown;
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: egui::Rect =
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1200.0, 800.0));
    const MIN_W: f32 = 80.0;
    const START_W: f32 = 200.0;
    /// Mid-height, where nothing but the panel's edge is.
    const EDGE_Y: f32 = 400.0;

    #[derive(Clone, Copy)]
    enum Side {
        Left,
        Right,
    }

    impl Side {
        fn panel(self) -> egui::Panel {
            let id = egui::Id::unique("side panel");
            let panel = match self {
                Side::Left => egui::Panel::left(id),
                Side::Right => egui::Panel::right(id),
            };
            panel.size_range(MIN_W..=600.0).resizable(true)
        }

        /// Where the panel's resizable edge is when it is `width` wide.
        fn edge_x(self, width: f32) -> f32 {
            match self {
                Side::Left => width,
                Side::Right => SCREEN.max.x - width,
            }
        }

        /// `width` from the panel's fixed edge, on screen.
        fn at_width(self, width: f32) -> egui::Pos2 {
            egui::pos2(self.edge_x(width), EDGE_Y)
        }
    }

    struct Harness {
        ctx: egui::Context,
        side: Side,
        open: bool,
        /// The width the app keeps (and saves) for the panel.
        width: f32,
        /// Every width kept while dragging.
        kept: Vec<f32>,
        shown: Option<f32>,
        time: f64,
    }

    impl Harness {
        fn new(side: Side) -> Self {
            let mut h = Harness {
                ctx: egui::Context::default(),
                side,
                open: true,
                width: START_W,
                kept: Vec::new(),
                shown: None,
                time: 0.0,
            };
            h.frame(Vec::new());
            h
        }

        /// A frame a second after the last: past any animation.
        fn frame(&mut self, events: Vec<egui::Event>) {
            self.frame_after(1.0, events);
        }

        fn frame_after(&mut self, seconds: f64, events: Vec<egui::Event>) {
            self.time += seconds;
            let input = egui::RawInput {
                screen_rect: Some(SCREEN),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let (side, open, width) = (self.side, &mut self.open, &mut self.width);
            let mut shown = None;
            crate::egui_test_frames::run_ui(&self.ctx, input, |ui| {
                shown = show_snap_to_hide(ui, side.panel(), open, width, |ui| {
                    ui.allocate_rect(ui.max_rect(), egui::Sense::hover());
                });
            });
            self.shown = shown;
            self.kept.push(self.width);
        }

        fn button(at: egui::Pos2, pressed: bool) -> egui::Event {
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }
        }

        /// Drags the panel's edge from where it is to `width` from its fixed
        /// edge, in steps, and lets go.
        fn drag_edge_to(&mut self, width: f32) {
            let from = self.side.at_width(self.shown.expect("open"));
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.frame(vec![Self::button(from, true)]);
            const STEPS: usize = 8;
            let to = self.side.at_width(width);
            for i in 1..=STEPS {
                let at = from.lerp(to, i as f32 / STEPS as f32);
                self.frame(vec![egui::Event::PointerMoved(at)]);
            }
            self.frame(vec![Self::button(to, false)]);
            for _ in 0..3 {
                self.frame(Vec::new());
            }
        }
    }

    const SIDES: [Side; 2] = [Side::Left, Side::Right];
    /// One frame at 60 Hz: an animation would still be under way.
    const ONE_FRAME: f64 = 1.0 / 60.0;

    #[test]
    fn dragging_a_panel_past_its_minimum_closes_it() {
        for side in SIDES {
            let mut h = Harness::new(side);
            assert_eq!(h.shown, Some(START_W));
            h.drag_edge_to(MIN_W / 4.0);
            assert!(!h.open, "the panel stays open");
            assert_eq!(h.shown, None);
        }
    }

    #[test]
    fn dragging_inside_the_range_only_resizes() {
        for side in SIDES {
            let mut h = Harness::new(side);
            h.drag_edge_to(300.0);
            assert!(h.open);
            assert_eq!(h.shown, Some(300.0));
            assert_eq!(h.width, 300.0);
        }
    }

    /// The width is saved with the session: a snap must not leave it at the
    /// minimum the drag passed through, or the panel would reopen that
    /// narrow after egui forgets its own state (a restart, a memory trim).
    #[test]
    fn a_snap_keeps_the_width_from_before_the_drag() {
        for side in SIDES {
            let mut h = Harness::new(side);
            h.drag_edge_to(MIN_W / 4.0);
            assert!(!h.open);
            assert!(h.kept.iter().all(|&w| w == START_W), "{:?}", h.kept);
        }
    }

    #[test]
    fn a_snapped_panel_reopens_at_its_old_width() {
        for side in SIDES {
            let mut h = Harness::new(side);
            h.drag_edge_to(MIN_W / 4.0);
            assert!(!h.open);
            h.open = true;
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            assert_eq!(h.shown, Some(START_W));
        }
    }

    /// ≡ / ⊞ and their shortcuts show or hide a panel at once, as they
    /// always did: a slide would resize the panes beside it over several
    /// frames (and each terminal with them).
    #[test]
    fn a_toggle_shows_and_hides_the_panel_at_once() {
        for side in SIDES {
            let mut h = Harness::new(side);
            h.open = false;
            h.frame_after(ONE_FRAME, Vec::new());
            assert_eq!(h.shown, None, "still sliding shut");
            h.open = true;
            h.frame_after(ONE_FRAME, Vec::new());
            assert_eq!(h.shown, Some(START_W), "still sliding open");
        }
    }

    /// Only a drag past the minimum closes a panel: a double-click on its
    /// edge (egui's own toggle) does nothing.
    #[test]
    fn a_double_click_on_the_edge_keeps_the_panel_open() {
        for side in SIDES {
            let mut h = Harness::new(side);
            let edge = h.side.at_width(START_W);
            h.frame_after(ONE_FRAME, vec![egui::Event::PointerMoved(edge)]);
            for _ in 0..2 {
                h.frame_after(ONE_FRAME, vec![Harness::button(edge, true)]);
                h.frame_after(ONE_FRAME, vec![Harness::button(edge, false)]);
            }
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            assert!(h.open, "a double-click closed it");
            assert_eq!(h.shown, Some(START_W));
        }
    }
}
