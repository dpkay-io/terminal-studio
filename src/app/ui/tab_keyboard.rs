//! Which tab has the keyboard: the one in front, whenever nothing else has it,
//! and how it gets it from the tab that was in front before.
//!
//! A terminal or an editor has egui's focus while its tab is in front. egui
//! leaves it there for one more frame after another tab came to the front, so
//! what is typed in that frame reached neither. So before the tabs are drawn
//! the tab that was left gives the keyboard up (`hand_over`), and the one now
//! in front takes it (`take_handed_over`) before it reads the frame's input.

use egui::{Context, FocusDirection, Id};

/// The widget of the tab in front that the keyboard belongs to: its terminal
/// or its text box, as last drawn.
#[derive(Clone, Copy)]
struct Front {
    pane: u32,
    widget: Id,
}

const FRONT_SLOT: &str = "widget_of_the_tab_in_front";
const HAD_SLOT: &str = "widget_with_the_keyboard_as_the_frame_began";
const HANDED_OVER_SLOT: &str = "keyboard_handed_over";

/// Asked for before `ctx.data`, whose lock `viewport_id` takes too.
fn front_slot(ctx: &Context) -> Id {
    Id::unique(FRONT_SLOT).with(ctx.viewport_id())
}

fn had_slot(ctx: &Context) -> Id {
    Id::unique(HAD_SLOT).with(ctx.viewport_id())
}

/// Has the keyboard between two tabs; no widget has this id.
fn handed_over() -> Id {
    Id::unique(HANDED_OVER_SLOT)
}

fn front(ctx: &Context) -> Option<Front> {
    let slot = front_slot(ctx);
    ctx.data(|data| data.get_temp(slot))
}

/// Whether the keyboard is still with a tab that is no longer the one in
/// front, `active`.
pub(in crate::app) fn is_left_behind(ctx: &Context, active: Option<u32>) -> bool {
    front(ctx).is_some_and(|front| {
        Some(front.pane) != active && ctx.memory(|m| m.focused()) == Some(front.widget)
    })
}

/// Before the tabs are drawn: takes the keyboard from the tab that was left
/// for `active`. `had` is what had it when the frame began, if not a terminal.
pub(super) fn hand_over(ctx: &Context, active: Option<u32>, had: Option<Id>) {
    let slot = had_slot(ctx);
    ctx.data_mut(|data| data.insert_temp(slot, had));
    if is_left_behind(ctx, active) {
        ctx.memory_mut(|m| m.request_focus(handed_over()));
    }
}

/// Before `pane`, the tab in front, reads its input with `widget`: gives it the
/// keyboard of the tab that was left, its own from another split it was in, or
/// the one nobody has. Not that of a box which gave it up in this very frame:
/// the Escape or Enter that did so is no typing.
pub(super) fn take_for_front(ctx: &Context, pane: u32, widget: Id, modal_open: bool) {
    let before = front(ctx).filter(|front| front.pane == pane);
    let slot = front_slot(ctx);
    ctx.data_mut(|data| data.insert_temp(slot, Front { pane, widget }));
    if modal_open {
        return;
    }
    let slot = had_slot(ctx);
    let had: Option<Id> = ctx.data(|data| data.get_temp(slot)).flatten();
    let is_own = |id: Id| id == widget || before.is_some_and(|before| before.widget == id);
    ctx.memory_mut(|m| {
        let is_free = match m.focused() {
            Some(id) => id != widget && (id == handed_over() || is_own(id)),
            None => had.is_none_or(is_own),
        };
        if is_free {
            m.request_focus(widget);
        }
        if m.focused() == Some(widget) {
            // A Tab or an arrow is the tab's, not egui's to move the keyboard
            // on with, as it does until a text box has had it for a frame.
            m.move_focus(FocusDirection::None);
        }
    });
}

/// Once the tabs are drawn: a tab in front that has no use for the keyboard (a
/// diff, a preview) left it with nobody, so the app's shortcuts still work.
pub(super) fn end_hand_over(ctx: &Context) {
    ctx.memory_mut(|m| m.surrender_focus(handed_over()));
}

/// Frame memory slot holding the active pane's text box id, one per viewport.
const ACTIVE_TEXT_BOX_SLOT: &str = "active_text_box";

/// Where this viewport's active pane's text box id is kept for the frame.
/// Take it before `ctx.data` / `ctx.data_mut`: those hold the context's
/// lock while their closure runs, and `viewport_id()` takes it again (a
/// deadlock at once under `data_mut`, and under `data` whenever another
/// thread is waiting to write, as a PTY reader asking for a repaint does).
fn active_text_box_key(ctx: &Context) -> Id {
    Id::unique(ACTIVE_TEXT_BOX_SLOT).with(ctx.viewport_id())
}

/// The text box of the active pane (file or note editor) in this viewport,
/// as last drawn. Layout shortcuts typed into it belong to the layout.
pub(in crate::app) fn active_text_box_id(ctx: &Context) -> Option<Id> {
    let key = active_text_box_key(ctx);
    ctx.data(|d| d.get_temp(key))
}

/// Note `id` as this viewport's active pane's text box for the frame.
fn remember_active_text_box(ctx: &Context, id: Id) {
    let key = active_text_box_key(ctx);
    ctx.data_mut(|d| d.insert_temp(key, id));
}

/// Keyboard rule for a pane's text box. The active pane's box takes the
/// keyboard whenever nothing else holds it, like a terminal, so a new or
/// just-opened file is ready for typing. Any other pane's box gives it up:
/// a box in a split the user has left (by the session list, a drag or a
/// shortcut) must not keep taking their keys.
pub(super) fn route_text_focus(
    ui: &egui::Ui,
    text_box: &egui::Response,
    is_active: bool,
    modal_open: bool,
) {
    if is_active {
        remember_active_text_box(ui.ctx(), text_box.id);
    }
    if !is_active {
        if text_box.has_focus() {
            text_box.surrender_focus();
        }
        return;
    }
    if !modal_open && ui.memory(|m| m.focused().is_none()) {
        text_box.request_focus();
        // This frame drew it without its cursor, and nothing else may ask
        // for the next one: the tab before it can have closed by itself.
        ui.ctx().request_repaint();
    }
}

/// Gives the terminal drawn in `ui` egui's keyboard focus: at a press in it,
/// and whenever nothing else has it.
///
/// Asked for only when the terminal lacks it, as each request ends the
/// composition of an input method. And egui drops the focus of what it did
/// not see drawn, so the terminal, which is no widget, says that it is.
pub(super) fn hold_keyboard(ui: &egui::Ui, id: Id) {
    let area = ui.max_rect();
    ui.ctx().check_for_id_clash(id, area, "terminal");
    let pressed_here = ui.input(|i| {
        i.pointer.any_pressed() && i.pointer.latest_pos().is_some_and(|p| area.contains(p))
    });
    ui.memory_mut(|m| {
        let focused = m.focused();
        if focused != Some(id) && (pressed_here || focused.is_none()) {
            m.request_focus(id);
        }
    });
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{key_pressed, run_ui};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::{Duration, Instant};

    const EDITORS: [u32; 2] = [1, 2];
    const TERMINAL: u32 = 3;
    const DIFF: u32 = 4;

    /// A button, two editors side by side and a terminal, drawn as the panes
    /// are: the tab in front has the keyboard.
    struct Tabs {
        ctx: Context,
        texts: [String; 2],
        terminal_has_keyboard: bool,
    }

    fn box_of(pane: u32) -> Id {
        Id::unique(("box", pane))
    }

    fn terminal() -> Id {
        Id::unique("terminal")
    }

    impl Tabs {
        fn new(front: u32) -> Self {
            let mut tabs = Self {
                ctx: Context::default(),
                texts: Default::default(),
                terminal_has_keyboard: false,
            };
            for _ in 0..3 {
                tabs.frame(front, Vec::new());
            }
            tabs
        }

        fn frame(&mut self, front: u32, events: Vec<egui::Event>) {
            let Self {
                ctx,
                texts,
                terminal_has_keyboard,
            } = self;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            run_ui(ctx, input, |ui| {
                let had = ui.memory(|m| m.focused());
                let _ = ui.button("a button");
                hand_over(ui.ctx(), Some(front), had);
                for (pane, text) in EDITORS.into_iter().zip(texts.iter_mut()) {
                    let is_front = pane == front;
                    if is_front {
                        take_for_front(ui.ctx(), pane, box_of(pane), false);
                    }
                    let text_box = egui::TextEdit::multiline(text)
                        .id(box_of(pane))
                        .lock_focus(true)
                        .show(ui);
                    if is_front && ui.memory(|m| m.focused().is_none()) {
                        text_box.response.response.request_focus();
                    }
                }
                if front == TERMINAL {
                    take_for_front(ui.ctx(), front, terminal(), false);
                    ui.ctx()
                        .check_for_id_clash(terminal(), ui.max_rect(), "terminal");
                    ui.memory_mut(|m| {
                        if m.focused().is_none() {
                            m.request_focus(terminal());
                        }
                    });
                }
                end_hand_over(ui.ctx());
                *terminal_has_keyboard = ui.memory(|m| m.focused()) == Some(terminal());
            });
        }
    }

    fn typed(text: &str) -> egui::Event {
        egui::Event::Text(text.to_owned())
    }

    /// The bug: what was typed in the frame after a switch went nowhere, or
    /// into the file that was left.
    #[test]
    fn an_editor_reads_what_is_typed_as_soon_as_it_is_in_front() {
        for left in [EDITORS[0], TERMINAL] {
            let mut tabs = Tabs::new(left);
            tabs.frame(EDITORS[1], vec![typed("a")]);
            tabs.frame(EDITORS[1], vec![typed("b")]);
            assert_eq!(tabs.texts, ["", "ab"], "from {left}");
        }
        // The other way round: the box in front is drawn before the one left.
        let mut tabs = Tabs::new(EDITORS[1]);
        tabs.frame(EDITORS[0], vec![typed("a")]);
        assert_eq!(tabs.texts, ["a", ""]);
    }

    #[test]
    fn a_terminal_has_the_keyboard_as_soon_as_it_is_in_front() {
        let mut tabs = Tabs::new(EDITORS[0]);
        tabs.frame(TERMINAL, vec![typed("a")]);
        assert!(tabs.terminal_has_keyboard);
        assert_eq!(tabs.texts, ["", ""]);
    }

    /// Whatever has the keyboard then would keep the app's shortcuts from
    /// working in that frame.
    #[test]
    fn nobody_has_the_keyboard_when_the_tab_in_front_takes_none() {
        for left in [EDITORS[0], TERMINAL] {
            let mut tabs = Tabs::new(left);
            tabs.frame(DIFF, vec![typed("a")]);
            assert_eq!(tabs.ctx.memory(|m| m.focused()), None);
            assert_eq!(tabs.texts, ["", ""]);
        }
    }

    #[test]
    fn tab_and_arrows_of_the_first_frames_do_not_move_the_keyboard_on() {
        for key in [egui::Key::Tab, egui::Key::ArrowUp, egui::Key::ArrowDown] {
            for frames_before in 0..3 {
                let mut tabs = Tabs::new(TERMINAL);
                (0..frames_before).for_each(|_| tabs.frame(EDITORS[0], Vec::new()));
                tabs.frame(EDITORS[0], vec![key_pressed(key)]);
                tabs.frame(EDITORS[0], vec![typed("x")]);
                let focused = tabs.ctx.memory(|m| m.focused());
                let front = Some(box_of(EDITORS[0]));
                assert_eq!(focused, front, "{key:?} after {frames_before}");
            }
        }
    }

    #[test]
    fn the_keyboard_is_left_behind_only_by_the_tab_that_had_it() {
        let tabs = Tabs::new(TERMINAL);
        assert!(!is_left_behind(&tabs.ctx, Some(TERMINAL)));
        assert!(is_left_behind(&tabs.ctx, Some(EDITORS[0])));
        assert!(is_left_behind(&tabs.ctx, None));

        // A box of a panel keeps the keyboard whatever tab is in front.
        let filter = Id::unique("filter");
        tabs.ctx.memory_mut(|m| m.request_focus(filter));
        assert!(!is_left_behind(&tabs.ctx, Some(EDITORS[0])));
        hand_over(&tabs.ctx, Some(EDITORS[0]), Some(filter));
        take_for_front(&tabs.ctx, EDITORS[0], box_of(EDITORS[0]), false);
        assert_eq!(tabs.ctx.memory(|m| m.focused()), Some(filter));
    }

    /// Longer than any of these calls takes; still running then means the
    /// call deadlocked on egui's context lock.
    const DEADLOCK_LIMIT: Duration = Duration::from_secs(5);
    /// How long the context-lock race below runs.
    const RACE_FOR: Duration = Duration::from_millis(500);

    /// Runs `f` on its own thread; false if it hasn't returned within
    /// `DEADLOCK_LIMIT`.
    fn returns(f: impl FnOnce() + Send + 'static) -> bool {
        let (done_tx, done_rx) = mpsc::channel();
        #[expect(clippy::disallowed_methods, reason = "a test's own thread")]
        std::thread::spawn(move || {
            f();
            let _ = done_tx.send(());
        });
        done_rx.recv_timeout(DEADLOCK_LIMIT).is_ok()
    }

    #[test]
    fn active_text_box_round_trip_never_locks_the_context_twice() {
        assert!(returns(|| {
            let ctx = egui::Context::default();
            let id = egui::Id::unique("text box");
            remember_active_text_box(&ctx, id);
            assert_eq!(active_text_box_id(&ctx), Some(id));
        }));
    }

    #[test]
    fn reading_the_active_text_box_survives_a_thread_asking_for_repaints() {
        // A PTY reader asks for a repaint (the context's write lock) after
        // every read of shell output, while the UI reads the text box id.
        assert!(returns(|| {
            let ctx = egui::Context::default();
            let stop = Arc::new(AtomicBool::new(false));
            let repainter = {
                let (ctx, stop) = (ctx.clone(), Arc::clone(&stop));
                #[expect(clippy::disallowed_methods, reason = "a test's own thread")]
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        ctx.request_repaint();
                    }
                })
            };
            let end = Instant::now() + RACE_FOR;
            while Instant::now() < end {
                let _ = active_text_box_id(&ctx);
            }
            stop.store(true, Ordering::Relaxed);
            repainter.join().unwrap();
        }));
    }

    #[test]
    fn a_text_box_that_takes_the_keyboard_shows_its_cursor_at_once() {
        let ctx = egui::Context::default();
        let mut text = String::from("new");
        let mut frame = |is_active: bool| {
            crate::egui_test_frames::run_ui(&ctx, Default::default(), |ui| {
                let text_box = ui.add(egui::TextEdit::multiline(&mut text));
                route_text_focus(ui, &text_box, is_active, false);
            })
            .viewport_output[&egui::ViewportId::ROOT]
                .repaint_delay
                .is_zero()
        };
        while frame(false) {}
        assert!(frame(true), "the cursor is only drawn by the next frame");
        let another_ten = (0..10).filter(|_| frame(true)).count();
        assert!(another_ten < 10, "and then it is at rest");
    }

    /// The bug: the terminal asked for the keyboard in every frame, and each
    /// request ends what an input method is composing.
    #[test]
    fn a_terminal_with_the_keyboard_never_ends_a_composition() {
        let ctx = egui::Context::default();
        let terminal = egui::Id::unique("terminal");
        let interrupts: Vec<bool> = (0..6)
            .map(|_| {
                let drawn = crate::egui_test_frames::run_ui(&ctx, Default::default(), |ui| {
                    hold_keyboard(ui, terminal);
                    ui.output_mut(|out| {
                        out.ime = Some(egui::output::IMEOutput {
                            purpose: egui::IMEPurpose::Terminal,
                            rect: ui.max_rect(),
                            cursor_rect: egui::Rect::ZERO,
                            should_interrupt_composition: false,
                        });
                    });
                });
                assert_eq!(ctx.memory(|m| m.focused()), Some(terminal));
                let ime = drawn.platform_output.ime.expect("the terminal listens");
                ime.should_interrupt_composition
            })
            .collect();
        assert_eq!(interrupts, [true, false, false, false, false, false]);
    }

    /// Who has the keyboard after an editor is drawn, that `had` it and
    /// `has` it now.
    fn after_drawing_an_editor(had: Option<Id>, has: Option<Id>, modal_open: bool) -> Option<Id> {
        let tabs = Tabs::new(EDITORS[0]);
        tabs.ctx.memory_mut(|m| match has {
            Some(id) => m.request_focus(id),
            None => m.surrender_focus(box_of(EDITORS[0])),
        });
        let widget = Id::unique("its box in another split");
        hand_over(&tabs.ctx, Some(EDITORS[0]), had);
        take_for_front(&tabs.ctx, EDITORS[0], widget, modal_open);
        let now = tabs.ctx.memory(|m| m.focused());
        (now != Some(widget)).then_some(now).flatten()
    }

    /// The bug: what was typed right after a diff, or after Escape in the
    /// file itself, went nowhere.
    #[test]
    fn the_tab_in_front_takes_the_keyboard_nobody_has() {
        let own = Some(box_of(EDITORS[0]));
        assert_eq!(after_drawing_an_editor(None, None, false), None);
        assert_eq!(after_drawing_an_editor(own, None, false), None);
        let mut tabs = Tabs::new(DIFF);
        tabs.frame(EDITORS[0], vec![typed("a")]);
        assert_eq!(tabs.texts, ["a", ""]);
    }

    /// The bug: a tab moved to another split has another widget there, and
    /// what was typed right after the move went nowhere.
    #[test]
    fn a_tab_keeps_the_keyboard_in_another_split() {
        let own = Some(box_of(EDITORS[0]));
        assert_eq!(after_drawing_an_editor(own, own, false), None);
        assert_eq!(
            after_drawing_an_editor(own, own, true),
            own,
            "a dialog is open"
        );
    }
}
