//! The mouse as a program running in a terminal sees it (`?1000h`, `?1002h`,
//! `?1003h`): presses, releases, drags and movement, one report per cell.
//!
//! A button pressed in a terminal belongs to the program there until it is
//! let go, wherever the pointer goes: the drag and the release are reported
//! to that terminal, at the cell nearest the pointer.

use alacritty_terminal::term::TermMode;

use crate::app::input::{mouse_event_bytes, MouseEncoding};
use crate::app::App;

/// Added to a button's code while the pointer moves.
const MOTION: u8 = 32;
/// The button code of movement with no button held.
const NO_BUTTON: u8 = 3;
/// Added to a button's code while Alt / Option is held.
const WITH_ALT: u8 = 8;
/// Added to a button's code while Ctrl is held.
const WITH_CTRL: u8 = 16;
/// The buttons a terminal can report, by their code.
const BUTTONS: [egui::PointerButton; 3] = [
    egui::PointerButton::Primary,
    egui::PointerButton::Middle,
    egui::PointerButton::Secondary,
];

/// A cell of the view: column, row.
type Cell = (u16, u16);

/// What the program asked to be told about the mouse.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) struct MouseModes {
    clicks: bool,
    drags: bool,
    motion: bool,
    encoding: MouseEncoding,
}

impl MouseModes {
    pub(in crate::app) fn of(mode: &TermMode) -> Self {
        Self {
            clicks: mode.contains(TermMode::MOUSE_REPORT_CLICK),
            drags: mode.contains(TermMode::MOUSE_DRAG),
            motion: mode.contains(TermMode::MOUSE_MOTION),
            encoding: if mode.contains(TermMode::SGR_MOUSE) {
                MouseEncoding::Sgr
            } else if mode.contains(TermMode::UTF8_MOUSE) {
                MouseEncoding::Utf8
            } else {
                MouseEncoding::Bytes
            },
        }
    }

    /// Whether the program takes clicks and the wheel.
    pub(in crate::app) fn takes_clicks(self) -> bool {
        self.clicks || self.drags || self.motion
    }

    /// The bytes that report `button` (a code, modifiers included) at `cell`;
    /// `None` for a cell the program's encoding can't name.
    fn report(self, button: u8, cell: Cell, pressed: bool) -> Option<Vec<u8>> {
        mouse_event_bytes(button, cell.0, cell.1, pressed, self.encoding)
    }

    /// The bytes that report one notch of the wheel at `cell`.
    pub(in crate::app) fn wheel_report(
        self,
        up: bool,
        cell: Cell,
        modifiers: &egui::Modifiers,
    ) -> Option<Vec<u8>> {
        const WHEEL_UP: u8 = 64;
        const WHEEL_DOWN: u8 = 65;
        let button = if up { WHEEL_UP } else { WHEEL_DOWN };
        self.report(button | modifier_bits(modifiers), cell, true)
    }
}

fn modifier_bits(modifiers: &egui::Modifiers) -> u8 {
    let alt = if modifiers.alt { WITH_ALT } else { 0 };
    let ctrl = if modifiers.ctrl { WITH_CTRL } else { 0 };
    alt | ctrl
}

/// The code of a button a terminal can report.
fn button_code(button: egui::PointerButton) -> Option<u8> {
    BUTTONS
        .iter()
        .position(|b| *b == button)
        .map(|code| code as u8)
}

/// The buttons terminals' programs were told are down, and the last cell
/// reported.
#[derive(Debug, Default)]
pub(in crate::app) struct MouseReports {
    /// The terminal each button (by code) was pressed in, while it is held.
    held_in: [Option<u32>; BUTTONS.len()],
    last_cell: Option<(u32, Cell)>,
}

impl MouseReports {
    /// The terminal whose program has a button down: the one that hears of
    /// the pointer's movement.
    pub(in crate::app) fn holding(&self) -> Option<u32> {
        self.held_in.iter().find_map(|sid| *sid)
    }

    /// The terminal whose program was told that `button` is down.
    fn holder(&self, button: u8) -> Option<u32> {
        self.held_in[usize::from(button)]
    }

    /// `button` went down over `cell` of terminal `sid`: the report. A press
    /// that can't be reported leaves the button up for the program.
    fn press(
        &mut self,
        sid: u32,
        button: u8,
        cell: Cell,
        modifiers: &egui::Modifiers,
        modes: MouseModes,
    ) -> Option<Vec<u8>> {
        let report = modes.report(button | modifier_bits(modifiers), cell, true)?;
        self.held_in[usize::from(button)] = Some(sid);
        self.last_cell = Some((sid, cell));
        Some(report)
    }

    /// `button` was let go at `cell` of the terminal it was pressed in: the
    /// report, unless the program stopped listening meanwhile.
    fn release(
        &mut self,
        button: u8,
        cell: Cell,
        modifiers: &egui::Modifiers,
        modes: MouseModes,
    ) -> Option<Vec<u8>> {
        let sid = self.held_in[usize::from(button)].take()?;
        self.last_cell = Some((sid, cell));
        if !modes.takes_clicks() {
            return None;
        }
        // Let go past the last cell that can be named, it is let go there.
        let last = modes.encoding.last_place();
        let cell = (cell.0.min(last), cell.1.min(last));
        modes.report(button | modifier_bits(modifiers), cell, false)
    }

    /// The pointer is over `cell` of `sid`: the report, when the program
    /// wants it and the cell is another one than the last reported.
    fn moved(
        &mut self,
        sid: u32,
        cell: Cell,
        modifiers: &egui::Modifiers,
        modes: MouseModes,
    ) -> Option<Vec<u8>> {
        let held = self.held_in.iter().position(|holder| *holder == Some(sid));
        let button = match held {
            Some(button) if modes.drags || modes.motion => button as u8,
            None if modes.motion => NO_BUTTON,
            _ => return None,
        };
        if self.last_cell == Some((sid, cell)) {
            return None;
        }
        self.last_cell = Some((sid, cell));
        modes.report(button | MOTION | modifier_bits(modifiers), cell, true)
    }
}

impl App {
    /// What the program in terminal `sid` asked to be told about the mouse.
    pub(in crate::app) fn mouse_modes(&self, sid: u32) -> MouseModes {
        self.session_state
            .find(sid)
            .map_or_else(MouseModes::default, |entry| {
                MouseModes::of(entry.session.read().term.mode())
            })
    }

    fn send_mouse_report(&self, sid: u32, bytes: Vec<u8>) {
        if let Some(entry) = self.session_state.find(sid) {
            let _ = entry.pty_tx.try_send(bytes);
        }
    }

    /// Reports a press in terminal `sid` or the release of a button held
    /// there to the program. False when it is not the program's: it asked
    /// for no mouse, Shift or the link key is held, or the button went down
    /// elsewhere.
    pub(in crate::app) fn report_mouse_button(
        &mut self,
        sid: u32,
        pos: egui::Pos2,
        button: egui::PointerButton,
        pressed: bool,
        modifiers: &egui::Modifiers,
    ) -> bool {
        let Some(code) = button_code(button) else {
            return false;
        };
        if !pressed {
            return self.report_mouse_release(code, pos, modifiers);
        }
        let modes = self.mouse_modes(sid);
        if modifiers.shift || modifiers.command || !modes.takes_clicks() {
            return false;
        }
        if let Some(cell) = self
            .terminal
            .window
            .geo
            .as_ref()
            .and_then(|g| g.to_cell(pos))
        {
            if let Some(report) = self
                .terminal
                .window
                .mouse_reports
                .press(sid, code, cell, modifiers, modes)
            {
                self.send_mouse_report(sid, report);
            }
        }
        true
    }

    /// Reports the release of the button `code`. False when no program was
    /// told that it is down.
    fn report_mouse_release(
        &mut self,
        code: u8,
        pos: egui::Pos2,
        modifiers: &egui::Modifiers,
    ) -> bool {
        let Some(sid) = self.terminal.window.mouse_reports.holder(code) else {
            return false;
        };
        let last_cell = self
            .terminal
            .window
            .mouse_reports
            .last_cell
            .filter(|(last_sid, _)| *last_sid == sid)
            .map(|(_, cell)| cell);
        let cell = self
            .drawn_terminal(sid)
            .and_then(|geo| geo.nearest_cell(pos))
            .or(last_cell)
            .unwrap_or_default();
        let modes = self.mouse_modes(sid);
        if let Some(report) = self
            .terminal
            .window
            .mouse_reports
            .release(code, cell, modifiers, modes)
        {
            self.send_mouse_report(sid, report);
        }
        true
    }

    /// Reports the pointer at `pos` to the program that has a button down,
    /// else to the one in the terminal under it (`hovered`).
    pub(in crate::app) fn report_mouse_move(
        &mut self,
        ctx: &egui::Context,
        pos: egui::Pos2,
        hovered: Option<u32>,
    ) {
        let (modifiers, any_down) = ctx.input(|i| (i.modifiers, i.pointer.any_down()));
        let holding = self.terminal.window.mouse_reports.holding();
        let (sid, cell) = if let Some(sid) = holding {
            if ctx.dragged_id().is_some() {
                // The press also took hold of a divider or a side panel's
                // edge: the drag is that widget's.
                return;
            }
            (
                sid,
                self.drawn_terminal(sid).and_then(|g| g.nearest_cell(pos)),
            )
        } else {
            if any_down || modifiers.shift {
                return;
            }
            let Some(sid) = hovered else {
                return;
            };
            (
                sid,
                self.terminal
                    .window
                    .geo
                    .as_ref()
                    .and_then(|g| g.to_cell(pos)),
            )
        };
        let Some(cell) = cell else {
            return;
        };
        let modes = self.mouse_modes(sid);
        if let Some(report) = self
            .terminal
            .window
            .mouse_reports
            .moved(sid, cell, &modifiers, modes)
        {
            self.send_mouse_report(sid, report);
        }
    }

    /// Reports the release of buttons let go while the terminals' input
    /// stood down (a dialog or menu opened meanwhile), so a program never
    /// goes on believing one is held.
    pub(in crate::app) fn settle_mouse_reports(&mut self, ctx: &egui::Context) {
        if self.terminal.window.mouse_reports.holding().is_none() {
            return;
        }
        for (code, button) in BUTTONS.iter().enumerate() {
            let code = code as u8;
            let let_go = ctx
                .input(|i| !i.pointer.button_down(*button) && !i.pointer.button_released(*button));
            if let_go {
                let pos = ctx.input(|i| i.pointer.latest_pos());
                self.report_mouse_release(
                    code,
                    pos.unwrap_or(egui::Pos2::new(f32::NAN, f32::NAN)),
                    &egui::Modifiers::NONE,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: u32 = 7;
    const OTHER: u32 = 8;
    const NONE: egui::Modifiers = egui::Modifiers::NONE;

    fn modes(drags: bool, motion: bool) -> MouseModes {
        MouseModes {
            clicks: true,
            drags,
            motion,
            encoding: MouseEncoding::Sgr,
        }
    }

    fn text(bytes: Option<Vec<u8>>) -> Option<String> {
        bytes.map(|b| String::from_utf8(b).expect("SGR reports are text"))
    }

    #[test]
    fn a_drag_is_reported_cell_by_cell_until_the_button_is_let_go() {
        let mut mouse = MouseReports::default();
        let drags = modes(true, false);
        assert_eq!(
            text(mouse.press(SID, 0, (2, 1), &NONE, drags)).as_deref(),
            Some("\x1b[<0;3;2M")
        );
        assert_eq!(mouse.holding(), Some(SID));
        assert_eq!(mouse.moved(SID, (2, 1), &NONE, drags), None);
        assert_eq!(
            text(mouse.moved(SID, (3, 1), &NONE, drags)).as_deref(),
            Some("\x1b[<32;4;2M")
        );
        assert_eq!(mouse.moved(SID, (3, 1), &NONE, drags), None);
        assert_eq!(
            text(mouse.release(0, (3, 1), &NONE, drags)).as_deref(),
            Some("\x1b[<0;4;2m")
        );
        assert_eq!(mouse.holding(), None);
        assert_eq!(mouse.moved(SID, (4, 1), &NONE, drags), None);
    }

    #[test]
    fn movement_without_a_button_is_reported_only_when_asked_for() {
        let mut mouse = MouseReports::default();
        assert_eq!(mouse.moved(SID, (0, 0), &NONE, modes(true, false)), None);
        assert_eq!(
            text(mouse.moved(SID, (0, 0), &NONE, modes(false, true))).as_deref(),
            Some("\x1b[<35;1;1M")
        );
        assert_eq!(mouse.moved(SID, (0, 0), &NONE, modes(false, true)), None);
        // The same cell of another terminal is another place.
        assert!(mouse
            .moved(OTHER, (0, 0), &NONE, modes(false, true))
            .is_some());
    }

    #[test]
    fn a_program_that_wants_clicks_only_hears_nothing_of_a_drag() {
        let mut mouse = MouseReports::default();
        let clicks = modes(false, false);
        mouse.press(SID, 2, (0, 0), &NONE, clicks);
        assert_eq!(mouse.moved(SID, (5, 5), &NONE, clicks), None);
        assert!(mouse.release(2, (5, 5), &NONE, clicks).is_some());
    }

    #[test]
    fn two_buttons_are_let_go_one_by_one() {
        let mut mouse = MouseReports::default();
        let drags = modes(true, false);
        mouse.press(SID, 0, (0, 0), &NONE, drags);
        mouse.press(SID, 2, (0, 0), &NONE, drags);
        mouse.release(0, (0, 0), &NONE, drags);
        assert_eq!((mouse.holder(0), mouse.holder(2)), (None, Some(SID)));
        assert_eq!(
            text(mouse.moved(SID, (1, 0), &NONE, drags)).as_deref(),
            Some("\x1b[<34;2;1M")
        );
        mouse.release(2, (1, 0), &NONE, drags);
        assert_eq!(mouse.holding(), None);
    }

    #[test]
    fn a_press_elsewhere_leaves_the_first_terminals_button_down() {
        let mut mouse = MouseReports::default();
        let drags = modes(true, false);
        mouse.press(SID, 1, (0, 0), &NONE, drags);
        mouse.press(OTHER, 0, (4, 0), &NONE, drags);
        assert!(mouse.release(0, (4, 0), &NONE, drags).is_some());
        assert_eq!(mouse.holding(), Some(SID));
        assert_eq!(
            text(mouse.release(1, (0, 0), &NONE, drags)).as_deref(),
            Some("\x1b[<1;1;1m")
        );
        assert_eq!(mouse.release(1, (0, 0), &NONE, drags), None);
    }

    #[test]
    fn a_program_that_stopped_listening_is_not_told_of_the_release() {
        let mut mouse = MouseReports::default();
        mouse.press(SID, 0, (0, 0), &NONE, modes(false, false));
        assert_eq!(mouse.release(0, (0, 0), &NONE, MouseModes::default()), None);
        assert_eq!(mouse.holding(), None);
    }

    #[test]
    fn alt_and_ctrl_are_part_of_the_report() {
        let mut mouse = MouseReports::default();
        let alt = egui::Modifiers::ALT;
        let ctrl = egui::Modifiers {
            ctrl: true,
            ..Default::default()
        };
        let drags = modes(true, false);
        let press = text(mouse.press(SID, 0, (0, 0), &alt, drags));
        assert_eq!(press.as_deref(), Some("\x1b[<8;1;1M"));
        let wheel = |up, modifiers| text(drags.wheel_report(up, (0, 0), modifiers));
        assert_eq!(wheel(true, &NONE).as_deref(), Some("\x1b[<64;1;1M"));
        assert_eq!(wheel(false, &ctrl).as_deref(), Some("\x1b[<81;1;1M"));
    }

    #[test]
    fn a_button_is_never_left_down_past_the_last_cell_with_a_name() {
        let mut mouse = MouseReports::default();
        let bytes = MouseModes {
            encoding: MouseEncoding::Bytes,
            ..modes(true, false)
        };
        assert_eq!(mouse.press(SID, 0, (300, 0), &NONE, bytes), None);
        assert_eq!(mouse.holding(), None);
        assert!(mouse.press(SID, 0, (9, 0), &NONE, bytes).is_some());
        assert_eq!(mouse.moved(SID, (300, 0), &NONE, bytes), None);
        assert_eq!(
            mouse.release(0, (300, 0), &NONE, bytes).as_deref(),
            Some(b"\x1b[M#\xff!".as_slice())
        );
        assert_eq!(mouse.holding(), None);
    }

    #[test]
    fn only_the_three_buttons_have_a_code() {
        assert_eq!(button_code(egui::PointerButton::Primary), Some(0));
        assert_eq!(button_code(egui::PointerButton::Middle), Some(1));
        assert_eq!(button_code(egui::PointerButton::Secondary), Some(2));
        assert_eq!(button_code(egui::PointerButton::Extra1), None);
    }
}
