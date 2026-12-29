//! A mouse button in a terminal: its program's, or the menu's, or a
//! selection's.

use crate::app::App;

/// What a button does in a terminal when its program takes no mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnUse {
    Menu,
    Select,
    EndSelection,
}

fn own_use(button: egui::PointerButton, pressed: bool) -> Option<OwnUse> {
    match (button, pressed) {
        (egui::PointerButton::Secondary, true) => Some(OwnUse::Menu),
        (egui::PointerButton::Primary, true) => Some(OwnUse::Select),
        (egui::PointerButton::Primary, false) => Some(OwnUse::EndSelection),
        _ => None,
    }
}

/// `pos` kept off the last point of `rect`, which belongs to no cell.
fn within_cells(rect: egui::Rect, pos: egui::Pos2) -> egui::Pos2 {
    egui::pos2(
        pos.x.clamp(rect.min.x, rect.max.x - 1.0),
        pos.y.clamp(rect.min.y, rect.max.y - 1.0),
    )
}

impl App {
    /// Whether a widget's drag, such as a panel's resize, goes on: the
    /// terminal then gets no clicks and no scrolling.
    pub(super) fn widget_drags_over_terminal(&self, ctx: &egui::Context) -> bool {
        ctx.input(|i| i.pointer.any_down() && i.pointer.is_decidedly_dragging())
            && !self.terminal.selection.dragging
            && self.terminal.window.mouse_reports.holding().is_none()
            && !self.terminal.scrollbar_in_use()
    }

    pub(super) fn terminal_button(
        &mut self,
        ctx: &egui::Context,
        focused: Option<u32>,
        pos: egui::Pos2,
        button: egui::PointerButton,
        pressed: bool,
        modifiers: &egui::Modifiers,
    ) {
        if self.terminal.scrollbar_in_use() {
            return;
        }
        let Some(sid) = self.terminal.pointed_at(focused) else {
            return;
        };
        if self.session_state.find(sid).is_none() {
            return;
        }
        // Shift keeps the mouse for selecting text, the link modifier for
        // opening a URL or path.
        if self.report_mouse_button(sid, pos, button, pressed, modifiers) {
            return;
        }
        let geo = self.terminal.window.geo.as_ref();
        let Some(geo) = geo.filter(|geo| geo.rect.contains(pos)) else {
            return;
        };
        let own = own_use(button, pressed);
        // Only a selection goes by the cell.
        let cell = match own {
            Some(OwnUse::Select | OwnUse::EndSelection) => geo.to_cell(within_cells(geo.rect, pos)),
            Some(OwnUse::Menu) | None => None,
        };
        match (own, cell) {
            (Some(OwnUse::Menu), _) => self.open_terminal_context_menu(ctx, pos),
            (Some(OwnUse::Select), Some(cell)) => self.select_by_press(ctx, sid, cell),
            (Some(OwnUse::EndSelection), Some(_)) => self.end_selection_press(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::PointerButton::{Extra1, Middle, Primary, Secondary};

    #[test]
    fn what_each_button_does_without_a_program() {
        assert_eq!(own_use(Secondary, true), Some(OwnUse::Menu));
        assert_eq!(own_use(Secondary, false), None);
        assert_eq!(own_use(Primary, true), Some(OwnUse::Select));
        assert_eq!(own_use(Primary, false), Some(OwnUse::EndSelection));
        assert_eq!(own_use(Middle, true), None);
        assert_eq!(own_use(Extra1, true), None);
    }

    #[test]
    fn a_press_on_the_last_point_counts_for_the_last_cell() {
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(110.0, 60.0));
        let within = within_cells(rect, egui::pos2(110.0, 60.0));
        assert_eq!(within, egui::pos2(109.0, 59.0));
        assert_eq!(
            within_cells(rect, egui::pos2(50.0, 20.0)),
            egui::pos2(50.0, 20.0)
        );
    }
}
