//! What was typed goes where the keyboard was at that moment, also when a
//! frame's input holds more than one step.
//!
//! egui takes the keyboard from a text box as soon as a frame's input holds
//! a click elsewhere, before the box has read what was typed ahead of that
//! click in the same frame. Shortcuts are read apart from typing, some before
//! the panels are drawn and some after. And a tab that was clicked, or that a
//! shortcut led to, has the keyboard in the next frame only. So a frame gets
//! typing, one shortcut or clicks: where one follows another, it waits for the
//! next frame, as does all after it. What follows a shortcut or a click waits
//! one more: a tab, a dialog or a box that one opened has to be drawn before it
//! can take the keyboard, and some, such as New File or a split's button, ask
//! the next frame to do their work. The same goes for a key that answers or
//! closes what has the keyboard, such as Enter in a picker: it is no typing
//! there.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{Event, Key, Modifiers, ViewportId};

use super::held_keys::HeldKeys;
use super::key_capture;
use super::ui::tab_keyboard;
use super::window_state;
use crate::shortcuts::ShortcutRegistry;

/// Splits each window's input between typing, shortcuts and clicks.
struct TypingOrder {
    shortcuts: Arc<ShortcutRegistry>,
    windows: HashMap<ViewportId, Waiting>,
    /// The windows whose coming frame's input is in order already.
    ordered: HashSet<ViewportId>,
}

/// A window's input between two of its frames.
#[derive(Default)]
struct Waiting {
    /// Held back for the next frame.
    held: Vec<Event>,
    /// What this frame was given.
    given: Given,
    /// What keys do in it, as last drawn.
    keys: Keys,
    /// What had the keyboard then.
    keyboard: Option<egui::Id>,
    /// Whether the last pass drew nothing: egui took the keyboard from the
    /// widgets it missed.
    is_away: bool,
}

/// What the keys do where the keyboard is.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Keys {
    /// They type: in the tab in front.
    #[default]
    Type,
    /// Enter and Escape answer or close it, Tab leaves it, the others type: a
    /// box elsewhere.
    TypeAndAnswer,
    /// Each does something: in a dialog or a picker with no box, on a button.
    Act,
}

impl Keys {
    fn now(ctx: &egui::Context) -> Self {
        let focused = ctx.memory(|m| m.focused());
        let elsewhere = focused.filter(|id| !tab_keyboard::is_of_the_tab_in_front(ctx, *id));
        if key_capture::text_box_focused(ctx, elsewhere) {
            Self::TypeAndAnswer
        } else if elsewhere.is_some() || crate::ui_kit::any_overlay_drawn(ctx) {
            Self::Act
        } else {
            Self::Type
        }
    }

    /// Whether `key` does something other than type.
    fn acts(self, key: Key) -> bool {
        match self {
            Self::Type => false,
            Self::TypeAndAnswer => is_an_answer(key),
            Self::Act => true,
        }
    }
}

/// Whether `key` answers, closes or leaves what has the keyboard. It types
/// no character.
fn is_an_answer(key: Key) -> bool {
    matches!(key, Key::Enter | Key::Escape | Key::Tab)
}

/// The input a frame was given, which it may never read: eframe draws none for
/// a hidden window and brings the input back, with what came since behind it.
#[derive(Default)]
struct Given {
    /// egui's pass that is to read it.
    pass: u64,
    /// How many events.
    count: usize,
    /// The pass the first of them came in.
    came: u64,
    /// The step the frame before got.
    after: Option<Step>,
    /// The one this frame got.
    step: Option<Step>,
}

/// What a frame has one kind of.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Typing,
    /// A key for the picker, the dialog or the box that has the keyboard.
    Answer,
    Shortcut,
    /// A mouse button pressed or let go, and where.
    Click(egui::Pos2),
}

impl Step {
    /// Whether it can't be read in the frame right after `before`: what that
    /// asked for, or who has the keyboard then, takes a frame to settle.
    fn waits_after(self, before: Self) -> bool {
        match before {
            Self::Typing => false,
            // egui looks for a click in what the frame before drew. That must
            // be what was on screen: a tab that closed would let others move
            // up under the pointer.
            Self::Shortcut | Self::Click(_) => !matches!(self, Self::Click(_)),
            // What a command does comes a frame late, after the lists were
            // drawn as they were.
            Self::Answer => true,
        }
    }
}

/// Reads the shortcuts, and puts each window's input in order by them from now
/// on.
pub(super) fn keep_order(ctx: &egui::Context) -> Arc<ShortcutRegistry> {
    let shortcuts = Arc::new(ShortcutRegistry::new());
    ctx.add_plugin(TypingOrder::new(Arc::clone(&shortcuts)));
    shortcuts
}

/// Puts a window's input in order before keys are taken out of it. `taken` is
/// left empty: the keys taken out before belong to a frame that is over, or go
/// back to where they were if none has read the rest.
pub(super) fn order_now(ctx: &egui::Context, input: &mut egui::RawInput, taken: &mut HeldKeys) {
    let pass = ctx.cumulative_pass_nr_for(input.viewport_id);
    ctx.with_plugin(|order: &mut TypingOrder| {
        let waiting = order.windows.get(&input.viewport_id);
        if waiting.is_some_and(|waiting| waiting.given.pass == pass) {
            input.events = taken.put_back(std::mem::take(&mut input.events));
        }
        taken.clear();
        order.prepare(ctx, input);
        order.ordered.insert(input.viewport_id);
    });
}

/// Whether a window that is drawn has input left for its next frame.
#[cfg(feature = "testkit")]
pub(super) fn holds_input(ctx: &egui::Context) -> bool {
    ctx.with_plugin(|order: &mut TypingOrder| {
        let mut windows = order.windows.values();
        windows.any(|waiting| !waiting.is_away && !waiting.held.is_empty())
    })
    .unwrap_or_default()
}

/// The kind of step a frame begins with, and where in `events` the next step
/// begins: another kind, or another shortcut. A frame has room for one, such
/// as the tab to switch to. A key held down, which sends itself again and
/// again, stays one shortcut, until another modifier is held with it: a slow
/// frame would fall ever further behind it.
fn first_step(
    events: &[Event],
    shortcuts: &ShortcutRegistry,
    keys: Keys,
) -> (Option<Begun>, Option<usize>) {
    let mut typing = None;
    // The key before did something, and types a character too.
    let mut acted = false;
    let mut begun: Option<Begun> = None;
    let next = events.iter().enumerate().position(|(at, event)| {
        if let (Some(begun), Event::PointerMoved(to)) = (&begun, event) {
            // egui takes a click to be where the pointer is at the end.
            return matches!(begun.step, Step::Click(at) if at != *to);
        }
        let chord = match event {
            Event::Key { key, modifiers, .. } => Some((*key, *modifiers)),
            _ => None,
        };
        let key = chord.map(|(key, _)| key);
        let shortcut = shortcuts.chord_of(event, &mut typing);
        if let Event::Key { pressed: false, .. } = event {
            acted = false;
            if let Some(begun) = begun
                .as_mut()
                .filter(|begun| begun.down.map(|(key, _)| key) == key)
            {
                begun.down = None;
            }
            return false;
        }
        let is_its_character = acted && matches!(event, Event::Text(_));
        let acts = key.is_some_and(|key| keys.acts(key));
        acted = acts && !key.is_some_and(is_an_answer);
        let answers = acts || is_its_character;
        let Some(step) = step(event, shortcut.is_some(), answers) else {
            return false;
        };
        let Some(begun) = &begun else {
            begun = Some(Begun {
                at,
                step,
                down: chord,
            });
            return false;
        };
        let pressed_anew = chord.is_some() && chord != begun.down;
        begun.step != step || (step != Step::Typing && pressed_anew)
    });
    (begun, next)
}

/// The step a frame begins with.
struct Begun {
    /// Where among the frame's events.
    at: usize,
    step: Step,
    /// The key that began it, while it is down, and what was held with it.
    down: Option<(Key, Modifiers)>,
}

/// The kind of step `event`, no key let go, is, if it belongs to a shortcut or
/// to a key that answers.
fn step(event: &Event, is_shortcut: bool, answers: bool) -> Option<Step> {
    match event {
        // Also when it is let go: that is when it clicks.
        Event::PointerButton { pos, .. } => Some(Step::Click(*pos)),
        _ if is_shortcut || moves_between_splits(event) => Some(Step::Shortcut),
        _ if answers => Some(Step::Answer),
        _ if key_capture::is_typed(event) => Some(Step::Typing),
        _ => None,
    }
}

fn moves_between_splits(event: &Event) -> bool {
    matches!(event, Event::Key { key, modifiers, .. }
        if key_capture::split_direction(*key, *modifiers).is_some())
}

impl TypingOrder {
    fn new(shortcuts: Arc<ShortcutRegistry>) -> Self {
        Self {
            shortcuts,
            windows: HashMap::new(),
            ordered: HashSet::new(),
        }
    }

    /// The events `window` gets in its pass `now` out of `events`, after those
    /// held back before: none if it is not `drawn`. Returns the pass the first
    /// of them came in.
    fn order(&mut self, window: ViewportId, events: &mut Vec<Event>, now: u64, drawn: bool) -> u64 {
        let waiting = self.windows.entry(window).or_default();
        let Waiting { held, given, .. } = waiting;
        let is_unread = given.pass == now;
        // What waits goes behind what comes back unread, before what is new.
        let back = if is_unread { given.count } else { 0 };
        let new = events.split_off(back.min(events.len()));
        let came = if is_unread || !held.is_empty() {
            given.came
        } else {
            now
        };
        events.append(held);
        events.extend(new);

        let after = if is_unread { given.after } else { given.step };
        let (begun, next) = first_step(events, &self.shortcuts, waiting.keys);
        let waits = |begun: &&Begun| after.is_some_and(|after| begun.step.waits_after(after));
        let (split, step) = match begun.as_ref().filter(waits) {
            // What the frame before asked for is still to be done once the
            // window is drawn again, and the keyboard may move then.
            _ if !drawn => (Some(0), Some(Step::Shortcut)),
            Some(begun) => (Some(begun.at), None),
            None => (next, begun.map(|begun| begun.step)),
        };
        if let Some(split) = split {
            *held = events.split_off(split);
        }
        *given = Given {
            pass: now,
            count: events.len(),
            came,
            after,
            step,
        };
        came
    }

    fn prepare(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let window = input.viewport_id;
        let now = ctx.cumulative_pass_nr_for(window);
        let drawn = is_drawn(input);
        let came = self.order(window, &mut input.events, now, drawn);
        crate::ui_kit::note_when_input_came(ctx, window, came);
        self.windows
            .retain(|id, _| input.viewports.contains_key(id));
    }
}

/// Whether the app draws the window of `input`, which reads it only then:
/// egui goes on with a minimized window beside one that is not.
fn is_drawn(input: &egui::RawInput) -> bool {
    !window_state::is_minimized(input.viewport())
}

impl egui::Plugin for TypingOrder {
    fn debug_name(&self) -> &'static str {
        "typing, shortcuts and clicks one after the other"
    }

    /// Gives a window that is back the keyboard it had. What waits for it is
    /// read a pass later.
    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        if let Some(waiting) = self.windows.get_mut(&ctx.viewport_id()) {
            let is_away = ctx.input(|i| window_state::is_minimized(i.viewport()));
            let was_away = std::mem::replace(&mut waiting.is_away, is_away);
            if let Some(widget) = waiting.keyboard.filter(|_| was_away && !is_away) {
                ctx.memory_mut(|m| m.request_focus(widget));
            }
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        let waiting = self.windows.get_mut(&ctx.viewport_id());
        if let Some(waiting) = waiting.filter(|waiting| !waiting.is_away) {
            waiting.keys = Keys::now(ctx);
            let focused = ctx.memory(|m| m.focused());
            let is_drawn = |id: &egui::Id| ctx.viewport(|v| v.this_pass.used_ids.contains_key(id));
            // Given back to a box that closed as the window went away: whoever
            // needs the keyboard next would stand down for it.
            let gone = focused.filter(|id| focused == waiting.keyboard && !is_drawn(id));
            if let Some(gone) = gone {
                ctx.memory_mut(|m| m.surrender_focus(gone));
            }
            // Also one that asked for it and is drawn from the next pass on.
            waiting.keyboard = focused.filter(|_| gone.is_none());
        }
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let window = input.viewport_id;
        if !self.ordered.remove(&window) {
            self.prepare(ctx, input);
        }
        // Only here, where a frame is drawn: asked for with a hidden window's
        // input, it would be asked for again and again.
        let waiting = self.windows.get(&window);
        if is_drawn(input) && waiting.is_some_and(|waiting| !waiting.held.is_empty()) {
            ctx.request_repaint_of(window);
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use egui::Key;

    use super::*;
    use crate::shortcuts::{AppAction, Shortcut};

    const WINDOW: ViewportId = ViewportId::ROOT;

    fn button(pressed: bool) -> Event {
        Event::PointerButton {
            pos: egui::pos2(5.0, 5.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn typed(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    fn order() -> TypingOrder {
        TypingOrder::new(Arc::new(ShortcutRegistry::for_tests(vec![
            (Shortcut::primary(Key::K), AppAction::OpenQuickSwitcher),
            (Shortcut::primary(Key::W), AppAction::CloseCurrentPane),
            // Types its character too, as Option and a letter do.
            (Shortcut::key(Key::T).with_alt(), AppAction::ToggleTabBar),
        ])))
    }

    fn press(modifiers: Modifiers, key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn command(key: Key) -> Event {
        let is_mac = cfg!(target_os = "macos");
        let modifiers = Modifiers {
            mac_cmd: is_mac,
            ctrl: !is_mac,
            ..Modifiers::COMMAND
        };
        press(modifiers, key)
    }

    /// Of a window on screen.
    fn on_screen(events: Vec<Event>) -> egui::RawInput {
        let mut input = egui::RawInput {
            events,
            ..Default::default()
        };
        let window = input.viewports.entry(WINDOW).or_default();
        window.inner_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(400.0, 300.0),
        ));
        input
    }

    /// The frames `events`, all come at once, are read in.
    fn frames(events: Vec<Event>) -> Vec<Vec<Event>> {
        frames_with(Keys::Type, events)
    }

    fn frames_with(keys: Keys, events: Vec<Event>) -> Vec<Vec<Event>> {
        let mut order = order();
        order.windows.entry(WINDOW).or_default().keys = keys;
        let mut frames = Vec::new();
        let mut events = events;
        for frame in 0.. {
            order.order(WINDOW, &mut events, frame, true);
            frames.push(std::mem::take(&mut events));
            if order.windows[&WINDOW].held.is_empty() {
                break;
            }
        }
        frames
    }

    /// The bugs: typed right before a click elsewhere, it was lost; typed
    /// right after one on another tab, it went to the tab in front before.
    #[test]
    fn typing_and_clicks_take_turns() {
        let click = [button(true), button(false)];
        let all = [&[typed("a")], &click[..], &[typed("b"), typed("c")]].concat();
        assert_eq!(
            frames(all),
            [
                vec![typed("a")],
                click.to_vec(),
                vec![],
                vec![typed("b"), typed("c")]
            ]
        );
    }

    /// The bug: a split's button asks the next frame for the split. A shortcut
    /// for another split was read there too, and only one was made. New File
    /// does the same, so a shortcut for a terminal came before it.
    #[test]
    fn a_shortcut_waits_until_a_click_has_done_its_work() {
        let click = [button(true), button(false)];
        let (switcher, close) = (command(Key::K), command(Key::W));
        let all = [&click[..], &[switcher.clone(), close.clone()]].concat();
        assert_eq!(
            frames(all),
            [
                click.to_vec(),
                vec![],
                vec![switcher.clone()],
                vec![],
                vec![close]
            ]
        );
        // Also one that came only in the frame after the click's.
        let mut order = order();
        order.order(WINDOW, &mut click.to_vec(), 0, true);
        let mut next = vec![switcher.clone()];
        order.order(WINDOW, &mut next, 1, true);
        assert_eq!(next, []);
        order.order(WINDOW, &mut next, 2, true);
        assert_eq!(next, [switcher]);
    }

    /// The same for a command picked in the palette, such as one for a split.
    #[test]
    fn what_follows_waits_until_an_answer_has_done_its_work() {
        let enter = press(Modifiers::NONE, Key::Enter);
        let close = command(Key::W);
        let click = [button(true), button(false)];
        assert_eq!(
            frames_with(Keys::TypeAndAnswer, vec![enter.clone(), close.clone()]),
            [vec![enter.clone()], vec![], vec![close]]
        );
        // The bug: a tab clicked right after a command was picked did not come
        // to the front, the click was lost.
        let all = [std::slice::from_ref(&enter), &click[..]].concat();
        assert_eq!(
            frames_with(Keys::TypeAndAnswer, all),
            [vec![enter], vec![], click.to_vec()]
        );
    }

    /// A minimized window has not done yet what the click before asked for.
    #[test]
    fn a_shortcut_waits_for_a_click_from_before_the_window_was_minimized() {
        let mut order = order();
        let switcher = command(Key::K);
        order.order(WINDOW, &mut vec![button(true), button(false)], 0, true);
        let mut next = vec![switcher.clone()];
        for (pass, drawn) in [(1, false), (2, false), (3, true)] {
            order.order(WINDOW, &mut next, pass, drawn);
            assert_eq!(next, [], "pass {pass}");
        }
        order.order(WINDOW, &mut next, 4, true);
        assert_eq!(next, [switcher]);
    }

    fn button_at(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: egui::pos2(x, 5.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn moved_to(x: f32) -> Event {
        Event::PointerMoved(egui::pos2(x, 5.0))
    }

    /// The bug: egui takes a click to be where the pointer is as the frame
    /// ends. Moved on in the same frame, it clicked what it had moved to.
    #[test]
    fn a_click_is_done_before_the_pointer_moves_on() {
        let ctx = egui::Context::default();
        ctx.add_plugin(order());
        let mut frame = |events: Vec<Event>| {
            let mut input = on_screen(events);
            input.screen_rect = input.viewport().inner_rect;
            let mut clicked = Vec::new();
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                for (name, x) in [("left", 0.0), ("right", 100.0)] {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(50.0, 20.0));
                    let id = egui::Id::unique(name);
                    if ui.interact(rect, id, egui::Sense::click()).clicked() {
                        clicked.push(name);
                    }
                }
            });
            clicked
        };
        frame(vec![]);
        frame(vec![]);
        let both = vec![
            moved_to(25.0),
            button_at(25.0, true),
            button_at(25.0, false),
            moved_to(125.0),
            button_at(125.0, true),
            button_at(125.0, false),
        ];
        let clicked = [both, vec![], vec![], vec![]].map(&mut frame).concat();
        assert_eq!(clicked, ["left", "right"]);
    }

    #[test]
    fn a_click_elsewhere_has_a_frame_of_its_own_and_a_double_click_one() {
        let twice = vec![button(true), button(false), button(true), button(false)];
        assert_eq!(frames(twice.clone()), [twice]);
        let there = [button_at(90.0, true), button_at(90.0, false)];
        let all = [&[button(true), button(false), moved_to(90.0)], &there[..]].concat();
        assert_eq!(
            frames(all),
            [
                vec![button(true), button(false)],
                [&[moved_to(90.0)], &there[..]].concat()
            ]
        );
    }

    /// Waiting, a click on a tab would hit the one that moved into its place
    /// as the shortcut closed another.
    #[test]
    fn a_click_does_not_wait_after_a_shortcut() {
        let (close, click) = (command(Key::W), [button(true), button(false)]);
        let all = [std::slice::from_ref(&close), &click[..]].concat();
        assert_eq!(frames(all), [vec![close], click.to_vec()]);
    }

    /// The bugs: typed after the shortcut that closed a tab, it went to that
    /// tab; typed before the one that started a terminal, to the new one.
    #[test]
    fn typing_and_shortcuts_take_turns() {
        let (switcher, close) = (command(Key::K), command(Key::W));
        let all = vec![
            typed("a"),
            switcher.clone(),
            close.clone(),
            typed("b"),
            press(Modifiers::NONE, Key::Enter),
        ];
        assert_eq!(
            frames(all),
            [
                vec![typed("a")],
                vec![switcher],
                vec![],
                vec![close],
                vec![],
                vec![typed("b"), press(Modifiers::NONE, Key::Enter)],
            ]
        );
    }

    #[test]
    fn the_character_a_shortcut_types_stays_with_it() {
        let both = [press(Modifiers::ALT, Key::T), typed("\u{2020}")];
        let all = [&[typed("a")], &both[..], &[typed("b")]].concat();
        assert_eq!(
            frames(all),
            [vec![typed("a")], both.to_vec(), vec![], vec![typed("b")]]
        );
    }

    /// A chord that types nothing on this keyboard: what follows is typed.
    #[test]
    fn typing_after_a_shortcut_was_let_go_is_not_its_character() {
        let both = [press(Modifiers::ALT, Key::T), let_go(Key::T)];
        let all = [&both[..], &[typed("b")]].concat();
        assert_eq!(frames(all), [both.to_vec(), vec![], vec![typed("b")]]);
    }

    /// Alt and an arrow move the focus to another split.
    #[test]
    fn moving_between_splits_is_no_typing() {
        let all = [
            typed("a"),
            press(Modifiers::ALT, Key::ArrowLeft),
            typed("b"),
        ];
        let [before, arrow, after] = all.clone().map(|event| vec![event]);
        assert_eq!(frames(all.to_vec()), [before, arrow, vec![], after]);
    }

    #[test]
    fn what_comes_meanwhile_goes_behind_what_waits() {
        let mut order = order();
        let mut events = vec![typed("a"), button(true), typed("b")];
        assert_eq!(order.order(WINDOW, &mut events, 7, true), 7);
        assert_eq!(events, [typed("a")]);
        let mut events = vec![typed("c")];
        assert_eq!(order.order(WINDOW, &mut events, 8, true), 7);
        assert_eq!(events, [button(true)]);
        let mut events = vec![];
        assert_eq!(order.order(WINDOW, &mut events, 9, true), 7);
        assert_eq!(events, []);
        assert_eq!(order.order(WINDOW, &mut events, 10, true), 7);
        assert_eq!(events, [typed("b"), typed("c")]);
        assert_eq!(order.order(WINDOW, &mut vec![], 11, true), 11);
    }

    /// The bug: the first letters typed after the shortcut that opened the
    /// switcher were lost, its box not having the keyboard yet.
    #[test]
    fn typing_waits_until_what_was_opened_is_drawn() {
        let mut order = order();
        for opened in [command(Key::K), button(false)] {
            order.order(WINDOW, &mut vec![opened], 0, true);
            let mut events = vec![typed("a")];
            assert_eq!(order.order(WINDOW, &mut events, 1, true), 1);
            assert_eq!(events, [], "one frame later");
            assert_eq!(order.order(WINDOW, &mut events, 2, true), 1);
            assert_eq!(events, [typed("a")]);
            let mut events = vec![typed("b")];
            assert_eq!(order.order(WINDOW, &mut events, 3, true), 3);
            assert_eq!(events, [typed("b")], "and no later than that");
        }
    }

    /// The bug: Enter in the command palette and what was typed for the
    /// terminal it opened came in one frame; the letters were lost.
    #[test]
    fn an_answer_is_no_typing_in_a_box_elsewhere() {
        for key in [Key::Enter, Key::Escape] {
            let answer = press(Modifiers::NONE, key);
            let all = vec![typed("a"), answer.clone(), typed("b")];
            assert_eq!(
                frames_with(Keys::TypeAndAnswer, all.clone()),
                [vec![typed("a")], vec![answer], vec![], vec![typed("b")]]
            );
            assert_eq!(frames(all.clone()), [all], "a terminal reads them at once");
        }
    }

    /// The bug: the letters after the slash that opens the switcher's search
    /// were lost with the slash's own character.
    #[test]
    fn a_key_that_does_something_takes_its_character_along() {
        let key = |key, text| [press(Modifiers::NONE, key), typed(text), let_go(key)];
        let (slash, z) = (key(Key::Slash, "/"), key(Key::Z, "z"));
        assert_eq!(
            frames_with(Keys::Act, [&slash[..], &z[..]].concat()),
            [slash.to_vec(), vec![], z.to_vec()],
            "what it opened is drawn first"
        );
    }

    /// The bug: the first key after the one that closed a picker still counted
    /// as the picker's and was read before the keyboard was given back.
    #[test]
    fn every_key_waits_until_the_keyboard_is_settled() {
        let enter = press(Modifiers::NONE, Key::Enter);
        let twice = vec![enter.clone(), let_go(Key::Enter), enter.clone()];
        for keys in [Keys::TypeAndAnswer, Keys::Act] {
            assert_eq!(
                frames_with(keys, twice.clone()),
                [twice[..2].to_vec(), vec![], vec![enter.clone()]]
            );
        }
    }

    /// The bug: `a`, Tab, `b` in one frame went into the same field.
    #[test]
    fn tab_leaves_a_box_before_what_follows_is_typed() {
        let tab = press(Modifiers::NONE, Key::Tab);
        let all = vec![typed("a"), tab.clone(), typed("b")];
        assert_eq!(
            frames_with(Keys::TypeAndAnswer, all),
            [vec![typed("a")], vec![tab], vec![], vec![typed("b")]]
        );
    }

    /// A window with one text box, or without it.
    #[derive(Clone, Copy, PartialEq)]
    enum Shown {
        WithBox,
        WithoutBox,
        Minimized,
    }

    fn box_id() -> egui::Id {
        egui::Id::unique("box")
    }

    /// Draws one frame and returns what has the keyboard after it.
    fn box_frame(
        ctx: &egui::Context,
        text: &mut String,
        events: Vec<Event>,
        shown: Shown,
    ) -> Option<egui::Id> {
        let mut input = on_screen(events);
        input.screen_rect = input.viewport().inner_rect;
        if shown == Shown::Minimized {
            let window = input.viewports.entry(WINDOW).or_default();
            (window.inner_rect, window.minimized) = (None, Some(true));
        }
        crate::egui_test_frames::run_ui(ctx, input, |ui| {
            if shown == Shown::WithBox {
                ui.add(egui::TextEdit::singleline(text).id(box_id()));
            }
        });
        ctx.memory(|m| m.focused())
    }

    /// The box has the keyboard.
    fn in_the_box(text: &mut String) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.add_plugin(order());
        box_frame(&ctx, text, vec![], Shown::WithBox);
        ctx.memory_mut(|m| m.request_focus(box_id()));
        box_frame(&ctx, text, vec![], Shown::WithBox);
        ctx
    }

    /// egui takes the keyboard from a box that is not drawn: what waited for
    /// the box would run in the terminal in front.
    #[test]
    fn a_window_that_is_back_has_the_keyboard_where_it_was() {
        let text = &mut String::new();
        let ctx = in_the_box(text);
        box_frame(&ctx, text, vec![typed("a")], Shown::Minimized);
        assert_eq!(box_frame(&ctx, text, vec![], Shown::Minimized), None);
        let back = box_frame(&ctx, text, vec![], Shown::WithBox);
        assert_eq!((back, text.as_str()), (Some(box_id()), ""));
        box_frame(&ctx, text, vec![], Shown::WithBox);
        assert_eq!(text, "a");
    }

    /// The notes' chord for their preview gives the keyboard to the box that
    /// is drawn from the next pass on.
    #[test]
    fn a_box_not_drawn_yet_has_the_keyboard_once_the_window_is_back() {
        let text = &mut String::new();
        let ctx = in_the_box(text);
        ctx.memory_mut(|m| m.surrender_focus(box_id()));
        box_frame(&ctx, text, vec![], Shown::WithoutBox);
        ctx.memory_mut(|m| m.request_focus(box_id()));
        box_frame(&ctx, text, vec![], Shown::WithoutBox);
        box_frame(&ctx, text, vec![], Shown::Minimized);
        assert_eq!(box_frame(&ctx, text, vec![], Shown::Minimized), None);
        let back = box_frame(&ctx, text, vec![], Shown::WithBox);
        assert_eq!(back, Some(box_id()));
    }

    #[test]
    fn a_box_that_closed_as_the_window_went_away_does_not_keep_the_keyboard() {
        let text = &mut String::new();
        let ctx = in_the_box(text);
        box_frame(&ctx, text, vec![], Shown::Minimized);
        box_frame(&ctx, text, vec![], Shown::Minimized);
        assert_eq!(box_frame(&ctx, text, vec![], Shown::WithoutBox), None);
    }

    /// The bug: egui went on with a minimized window, which nothing was drawn
    /// in, and what waited for it was gone.
    #[test]
    fn a_minimized_window_gets_its_input_once_it_is_back() {
        let mut order = order();
        let chord = command(Key::K);
        let mut events = vec![chord.clone(), typed("a")];
        order.order(WINDOW, &mut events, 0, true);
        assert_eq!(events, [chord]);
        for pass in 1..4 {
            let mut events = vec![typed("b")];
            assert_eq!(order.order(WINDOW, &mut events, pass, false), 0);
            assert_eq!(events, []);
        }
        let mut events = vec![];
        order.order(WINDOW, &mut events, 4, true);
        assert_eq!(events, [], "what the chord opened is drawn first");
        order.order(WINDOW, &mut events, 5, true);
        assert_eq!(events, [typed("a"), typed("b"), typed("b"), typed("b")]);
    }

    #[test]
    fn one_kind_alone_is_left_as_it_is() {
        for events in [
            vec![typed("a"), typed("b")],
            vec![button(true), button(false)],
            vec![],
        ] {
            assert_eq!(frames(events.clone()), [events]);
        }
    }

    fn let_go(key: Key) -> Event {
        let mut event = press(Modifiers::NONE, key);
        if let Event::Key { pressed, .. } = &mut event {
            *pressed = false;
        }
        event
    }

    /// The bug: Ctrl+Tab twice in one frame switched once.
    #[test]
    fn a_shortcut_pressed_twice_is_done_twice() {
        let both = [command(Key::K), let_go(Key::K), command(Key::K)];
        let [first, up, second] = both.clone();
        assert_eq!(
            frames(both.to_vec()),
            [vec![first, up], vec![], vec![second]]
        );
    }

    /// Or a slow frame would fall ever further behind the key.
    #[test]
    fn a_shortcut_held_down_stays_one() {
        let held = vec![command(Key::K); 3];
        assert_eq!(frames(held.clone()), [held]);
    }

    /// The bug: Split and Unsplit share their key, and one frame got both when
    /// ⌥ was added to it.
    #[test]
    fn a_key_held_down_with_another_modifier_is_another_shortcut() {
        let split = Shortcut::primary(Key::Backslash).with_shift();
        let unsplit = Shortcut::primary(Key::Backslash).with_shift().with_alt();
        let mut order = TypingOrder::new(Arc::new(ShortcutRegistry::for_tests(vec![
            (split, AppAction::SplitHorizontal),
            (unsplit, AppAction::Unsplit),
        ])));
        let Event::Key { modifiers, .. } = command(Key::Backslash) else {
            unreachable!("a key press");
        };
        let split = press(modifiers.plus(Modifiers::SHIFT), Key::Backslash);
        let unsplit = press(
            modifiers.plus(Modifiers::SHIFT).plus(Modifiers::ALT),
            Key::Backslash,
        );
        let mut events = vec![split.clone(), split.clone(), unsplit];
        order.order(WINDOW, &mut events, 0, true);
        assert_eq!(events, [split.clone(), split]);
    }

    #[test]
    fn letting_a_key_go_is_not_typing() {
        let events = vec![let_go(Key::A), button(true)];
        assert_eq!(frames(events.clone()), [events]);
    }

    #[test]
    fn each_window_keeps_its_own() {
        let mut order = order();
        let other = ViewportId::from_hash_of("other");
        order.order(WINDOW, &mut vec![typed("a"), button(true)], 0, true);
        let mut events = vec![typed("b")];
        assert_eq!(order.order(other, &mut events, 0, true), 0);
        assert_eq!(events, [typed("b")]);
    }

    /// The bug: an arrow key is taken out before egui sees the input, so the
    /// click after it no longer waited and the arrow went to the wrong tab.
    #[test]
    fn input_put_in_order_early_is_not_put_in_order_twice() {
        let ctx = egui::Context::default();
        ctx.add_plugin(order());
        let mut input = on_screen(vec![typed("a"), button(true), button(false)]);
        order_now(&ctx, &mut input, &mut HeldKeys::default());
        assert_eq!(input.events, vec![typed("a")]);
        input.events.clear();
        let seen = |input| {
            let mut seen = Vec::new();
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                seen = ui.input(|i| i.events.clone());
            });
            seen
        };
        assert_eq!(seen(input), vec![], "the click still waits");
        assert_eq!(seen(on_screen(vec![])), vec![button(true), button(false)]);
    }

    /// What eframe does with the main window's input: a hidden window gets no
    /// frame, and its input is kept for the next.
    struct Window {
        ctx: egui::Context,
        kept: egui::RawInput,
        taken: HeldKeys,
    }

    impl Window {
        fn new() -> Self {
            let ctx = egui::Context::default();
            ctx.add_plugin(order());
            Self {
                ctx,
                kept: on_screen(vec![]),
                taken: HeldKeys::default(),
            }
        }

        fn take_in(&mut self, events: Vec<Event>) -> egui::RawInput {
            let mut input = std::mem::take(&mut self.kept);
            input.append(on_screen(events));
            order_now(&self.ctx, &mut input, &mut self.taken);
            self.taken.take_from(&mut input.events, is_arrow);
            input
        }

        /// Whether it asks to be drawn again.
        fn hidden(&mut self, events: Vec<Event>) -> bool {
            self.kept = self.take_in(events);
            _ = self.ctx.run_logic(&self.kept, |_| {});
            self.ctx.has_requested_repaint_for(&WINDOW)
        }

        /// The input its frame reads, with the arrows taken out of it.
        fn shown(&mut self) -> Vec<Event> {
            let input = self.take_in(vec![]);
            let mut seen = Vec::new();
            crate::egui_test_frames::run_ui(&self.ctx, input, |ui| {
                seen = ui.input(|i| i.events.clone());
            });
            self.taken.put_back(seen)
        }
    }

    fn is_arrow(event: &Event) -> bool {
        matches!(event, Event::Key { key, .. } if *key == Key::ArrowLeft)
    }

    /// The bug: while the window was hidden, what waited changed places with
    /// what it had been given and not read, over and over, so a command ran in
    /// the terminal that the shortcut led away from.
    #[test]
    fn a_hidden_window_keeps_its_input_in_order() {
        let (typing, chord) = (vec![typed("make")], vec![command(Key::K)]);
        for hidden in 0..5 {
            let mut window = Window::new();
            for _ in 0..3 {
                window.shown();
            }
            window.hidden([typing.clone(), chord.clone(), typing.clone()].concat());
            for _ in 0..hidden {
                window.hidden(vec![]);
            }
            window.hidden(vec![typed("s")]);
            assert_eq!(window.shown(), typing, "hidden for {hidden} more");
            assert_eq!(window.shown(), chord);
            assert_eq!(window.shown(), []);
            assert_eq!(window.shown(), [typed("make"), typed("s")]);
        }
    }

    /// The bug: the keys taken out for a terminal were lost with every frame
    /// that was not drawn.
    #[test]
    fn a_hidden_window_keeps_the_keys_taken_out() {
        let events = vec![
            typed("a"),
            press(Modifiers::NONE, Key::ArrowLeft),
            typed("b"),
        ];
        let mut window = Window::new();
        window.shown();
        window.hidden(events.clone());
        window.hidden(vec![]);
        assert_eq!(window.shown(), events);
        assert_eq!(window.shown(), []);
    }

    /// Nor does it ask for frame after frame, none of which is drawn.
    #[test]
    fn a_hidden_window_with_input_that_waits_is_at_rest() {
        let mut window = Window::new();
        for _ in 0..3 {
            window.shown();
        }
        window.hidden(vec![typed("a"), command(Key::K)]);
        assert!(!window.hidden(vec![]));
        assert_eq!(window.shown(), [typed("a")]);
        assert!(window.ctx.has_requested_repaint_for(&WINDOW), "shown again");
    }

    /// The bug: a text box lost what was typed right before a click elsewhere.
    #[test]
    fn a_text_box_reads_what_was_typed_before_a_click_elsewhere() {
        let ctx = egui::Context::default();
        ctx.add_plugin(order());
        let mut text = String::new();
        let mut focused = true;
        let mut frame = |events: Vec<Event>, text: &mut String| {
            let mut input = on_screen(events);
            input.screen_rect = input.viewport().inner_rect;
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                ui.add_space(100.0);
                let id = egui::Id::unique("box");
                ui.add(egui::TextEdit::singleline(text).id(id));
                if std::mem::take(&mut focused) {
                    ui.memory_mut(|m| m.request_focus(id));
                }
            });
            ctx.memory(|m| m.focused())
        };
        frame(vec![], &mut text);
        frame(vec![], &mut text);
        let elsewhere = egui::Event::PointerMoved(egui::pos2(5.0, 5.0));
        frame(
            vec![typed("hi"), elsewhere, button(true), button(false)],
            &mut text,
        );
        let focus = frame(vec![], &mut text);
        assert_eq!(text, "hi");
        assert_eq!(focus, None, "the click took the keyboard, a frame later");
    }
}
