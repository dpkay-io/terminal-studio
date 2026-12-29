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
//! the next frame to do their work.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{Event, Key, ViewportId};

use super::held_keys::HeldKeys;
use super::key_capture;
use crate::shortcuts::{Shortcut, ShortcutRegistry};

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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Typing,
    Shortcut,
    Click,
}

impl Step {
    /// Whether it can't be read in the frame right after `before`: what that
    /// asked for, or who has the keyboard then, takes a frame to settle.
    fn waits_after(self, before: Self) -> bool {
        match before {
            Self::Typing => false,
            // egui looks for a click in what the frame before drew. After a
            // shortcut that must be what was on screen: a tab it closed would
            // let others move up under the pointer. After a click, one that
            // waits would make double clicks and drags lag.
            Self::Shortcut | Self::Click => self != Self::Click,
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

/// The kind of step a frame begins with, and where in `events` the next step
/// begins: another kind, or another shortcut. A frame has room for one, such
/// as the tab to switch to. A key held down, which sends itself again and
/// again, stays one shortcut: a slow frame would fall ever further behind it.
fn first_step(events: &[Event], shortcuts: &ShortcutRegistry) -> (Option<Begun>, Option<usize>) {
    let mut typing = None;
    let mut begun: Option<Begun> = None;
    let next = events.iter().enumerate().position(|(at, event)| {
        let key = match event {
            Event::Key { key, .. } => Some(*key),
            _ => None,
        };
        let shortcut = shortcuts.chord_of(event, &mut typing);
        if let Event::Key { pressed: false, .. } = event {
            if let Some(begun) = begun.as_mut().filter(|begun| begun.down == key) {
                begun.down = None;
            }
            return false;
        }
        let Some(step) = step(event, shortcut) else {
            return false;
        };
        let Some(begun) = &begun else {
            begun = Some(Begun {
                at,
                step,
                down: key,
            });
            return false;
        };
        let pressed_anew = key.is_some() && key != begun.down;
        begun.step != step || (step == Step::Shortcut && pressed_anew)
    });
    (begun, next)
}

/// The step a frame begins with.
struct Begun {
    /// Where among the frame's events.
    at: usize,
    step: Step,
    /// The key that began it, while it is down.
    down: Option<Key>,
}

/// The kind of step `event`, no key let go, is, `shortcut` being the one it belongs to.
fn step(event: &Event, shortcut: Option<&Shortcut>) -> Option<Step> {
    match event {
        // Also when it is let go: that is when it clicks.
        Event::PointerButton { .. } => Some(Step::Click),
        _ if shortcut.is_some() || moves_between_splits(event) => Some(Step::Shortcut),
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
    /// held back before. Returns the pass the first of them came in.
    fn order(&mut self, window: ViewportId, events: &mut Vec<Event>, now: u64) -> u64 {
        let Waiting { held, given } = self.windows.entry(window).or_default();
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
        let (begun, next) = first_step(events, &self.shortcuts);
        let waits = |begun: &&Begun| after.is_some_and(|after| begun.step.waits_after(after));
        let (split, step) = match begun.as_ref().filter(waits) {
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
        let came = self.order(window, &mut input.events, now);
        crate::ui_kit::note_when_input_came(ctx, window, came);
        self.windows
            .retain(|id, _| input.viewports.contains_key(id));
    }
}

impl egui::Plugin for TypingOrder {
    fn debug_name(&self) -> &'static str {
        "typing, shortcuts and clicks one after the other"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let window = input.viewport_id;
        if !self.ordered.remove(&window) {
            self.prepare(ctx, input);
        }
        // Only here, where a frame is drawn: asked for with a hidden window's
        // input, it would be asked for again and again.
        let waiting = self.windows.get(&window);
        if waiting.is_some_and(|waiting| !waiting.held.is_empty()) {
            ctx.request_repaint_of(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Key, Modifiers};

    use super::*;
    use crate::shortcuts::AppAction;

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

    /// The frames `events`, all come at once, are read in.
    fn frames(events: Vec<Event>) -> Vec<Vec<Event>> {
        let mut order = order();
        let mut frames = Vec::new();
        let mut events = events;
        for frame in 0.. {
            order.order(WINDOW, &mut events, frame);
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
        order.order(WINDOW, &mut click.to_vec(), 0);
        let mut next = vec![switcher.clone()];
        order.order(WINDOW, &mut next, 1);
        assert_eq!(next, []);
        order.order(WINDOW, &mut next, 2);
        assert_eq!(next, [switcher]);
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
        assert_eq!(order.order(WINDOW, &mut events, 7), 7);
        assert_eq!(events, [typed("a")]);
        let mut events = vec![typed("c")];
        assert_eq!(order.order(WINDOW, &mut events, 8), 7);
        assert_eq!(events, [button(true)]);
        let mut events = vec![];
        assert_eq!(order.order(WINDOW, &mut events, 9), 7);
        assert_eq!(events, []);
        assert_eq!(order.order(WINDOW, &mut events, 10), 7);
        assert_eq!(events, [typed("b"), typed("c")]);
        assert_eq!(order.order(WINDOW, &mut vec![], 11), 11);
    }

    /// The bug: the first letters typed after the shortcut that opened the
    /// switcher were lost, its box not having the keyboard yet.
    #[test]
    fn typing_waits_until_what_was_opened_is_drawn() {
        let mut order = order();
        for opened in [command(Key::K), button(false)] {
            order.order(WINDOW, &mut vec![opened], 0);
            let mut events = vec![typed("a")];
            assert_eq!(order.order(WINDOW, &mut events, 1), 1);
            assert_eq!(events, [], "one frame later");
            assert_eq!(order.order(WINDOW, &mut events, 2), 1);
            assert_eq!(events, [typed("a")]);
            let mut events = vec![typed("b")];
            assert_eq!(order.order(WINDOW, &mut events, 3), 3);
            assert_eq!(events, [typed("b")], "and no later than that");
        }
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

    #[test]
    fn letting_a_key_go_is_not_typing() {
        let events = vec![let_go(Key::A), button(true)];
        assert_eq!(frames(events.clone()), [events]);
    }

    #[test]
    fn each_window_keeps_its_own() {
        let mut order = order();
        let other = ViewportId::from_hash_of("other");
        order.order(WINDOW, &mut vec![typed("a"), button(true)], 0);
        let mut events = vec![typed("b")];
        assert_eq!(order.order(other, &mut events, 0), 0);
        assert_eq!(events, [typed("b")]);
    }

    /// The bug: an arrow key is taken out before egui sees the input, so the
    /// click after it no longer waited and the arrow went to the wrong tab.
    #[test]
    fn input_put_in_order_early_is_not_put_in_order_twice() {
        let ctx = egui::Context::default();
        ctx.add_plugin(order());
        let mut input = egui::RawInput {
            events: vec![typed("a"), button(true), button(false)],
            ..Default::default()
        };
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
        assert_eq!(
            seen(egui::RawInput::default()),
            vec![button(true), button(false)]
        );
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
                kept: egui::RawInput::default(),
                taken: HeldKeys::default(),
            }
        }

        fn take_in(&mut self, events: Vec<Event>) -> egui::RawInput {
            let mut input = std::mem::take(&mut self.kept);
            input.append(egui::RawInput {
                events,
                ..Default::default()
            });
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
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                ..Default::default()
            };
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
