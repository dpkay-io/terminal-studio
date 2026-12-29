//! The person at the keyboard and mouse: input in the form egui-winit gives
//! it to the app, sent to the focused window.
//!
//! Each of these first waits until the app is at rest, so that it meets what
//! was last seen, and returns after the frames it takes. [`Harness::send`]
//! alone does not wait: for input while something is under way.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, Vec2,
};

use super::features;
use super::harness::Harness;
use super::windows::put_pointer_on_screen;

/// How many moves a drag takes: egui wants to see the pointer on its way.
const DRAG_MOVES: u8 = 6;

impl Harness {
    /// Gives `event` to the focused window with the next frame.
    pub fn send(&mut self, event: Event) {
        self.windows().focused().events.push(event);
        self.touch();
    }

    // ── Pointer ──────────────────────────────────────────────────────────

    /// Moves the pointer there and draws a frame.
    pub fn move_to(&mut self, to: Pos2) {
        self.send_move(to);
        self.frame();
    }

    /// The same without drawing.
    pub fn send_move(&mut self, to: Pos2) {
        self.pointer = Some(to);
        let zoom = self.zoom();
        let window = self.windows().focused().rect.min;
        put_pointer_on_screen(Some(window + to.to_vec2() * zoom));
        self.send(Event::PointerMoved(to));
    }

    /// Takes the pointer out of the window, so nothing is hovered.
    pub fn leave(&mut self) {
        self.send_leave();
        self.frame();
    }

    /// The same without drawing: a finger lifted from a touch screen.
    pub fn send_leave(&mut self) {
        self.pointer = None;
        put_pointer_on_screen(None);
        self.send(Event::PointerGone);
    }

    /// Presses or releases a button where the pointer is.
    pub fn button(&mut self, button: PointerButton, pressed: bool) {
        self.send_button(button, pressed);
        self.frame();
    }

    /// The same without drawing: the frame that follows is the first to know
    /// of it, for [`Harness::record_frame`].
    pub fn send_button(&mut self, button: PointerButton, pressed: bool) {
        self.send(Event::PointerButton {
            pos: self.pointer.expect("the pointer is in no window"),
            button,
            pressed,
            modifiers: self.modifiers,
        });
    }

    pub fn click(&mut self, at: Pos2, button: PointerButton) {
        self.rest();
        self.move_to(at);
        self.button(button, true);
        self.button(button, false);
    }

    pub fn double_click(&mut self, at: Pos2) {
        self.click(at, PointerButton::Primary);
        self.button(PointerButton::Primary, true);
        self.button(PointerButton::Primary, false);
    }

    /// Clicks the one place in the focused window where `text` stands.
    pub fn click_text(&mut self, text: &str) {
        let at = self.find_text(text).center();
        self.click(at, PointerButton::Primary);
    }

    /// The place of the only text in the focused window that is `text`, but
    /// for blanks around it. Fails, saying what there is, when there is none
    /// or more than one: then pick one of [`Harness::texts`].
    pub fn find_text(&mut self, text: &str) -> Rect {
        let found = self.texts(text);
        match found.as_slice() {
            [one] => *one,
            [] => {
                let all = self.probe().texts;
                panic!("{text:?} is not on screen, but:\n{all:#?}")
            }
            several => panic!("{text:?} is on screen more than once: {several:#?}"),
        }
    }

    /// Every place in the focused window where `text` stands, in the order
    /// they are painted.
    pub fn texts(&mut self, text: &str) -> Vec<Rect> {
        self.rest();
        let at = self.windows().focused_index();
        let texts = &self.rest().texts[at];
        texts
            .iter()
            .filter(|t| t.text.trim() == text)
            .map(|t| t.rect)
            .collect()
    }

    /// Every text of the focused window that begins above `height`, with its
    /// place, from left to right.
    pub fn texts_above(&mut self, height: f32) -> Vec<(String, Rect)> {
        self.rest();
        let at = self.windows().focused_index();
        let texts = &self.rest().texts[at];
        let mut above: Vec<_> = texts
            .iter()
            .filter(|t| t.rect.min.y < height)
            .map(|t| (t.text.clone(), t.rect))
            .collect();
        above.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
        above
    }

    /// The whole of each dialog, menu or the like in front of the main
    /// window's panels, and of what dims behind it.
    pub fn areas_in_front(&mut self) -> Vec<Rect> {
        self.rest();
        self.ctx().memory(|memory| {
            let layers = memory.areas().visible_layer_ids();
            let in_front = layers.iter().filter(|l| l.order >= egui::Order::Foreground);
            in_front.filter_map(|l| memory.area_rect(l.id)).collect()
        })
    }

    /// Drags with the left button from one place to another and lets go.
    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.drag_and_hold(from, to);
        self.button(PointerButton::Primary, false);
    }

    /// A drag that has not let go yet. `button(Primary, false)` does.
    pub fn drag_and_hold(&mut self, from: Pos2, to: Pos2) {
        self.rest();
        self.move_to(from);
        self.button(PointerButton::Primary, true);
        for step in 1..=DRAG_MOVES {
            let way = f32::from(step) / f32::from(DRAG_MOVES);
            self.move_to(from + (to - from) * way);
        }
    }

    /// Turns the wheel (lines) or moves two fingers (points) over a place.
    pub fn scroll(&mut self, at: Pos2, delta: Vec2, unit: MouseWheelUnit) {
        self.rest();
        self.scroll_now(at, delta, unit);
    }

    /// [`Harness::scroll`] without waiting first.
    pub fn scroll_now(&mut self, at: Pos2, delta: Vec2, unit: MouseWheelUnit) {
        self.move_to(at);
        self.send(Event::MouseWheel {
            unit,
            delta,
            phase: egui::TouchPhase::Move,
            source: match unit {
                MouseWheelUnit::Point => MouseWheelSource::Trackpad,
                MouseWheelUnit::Line | MouseWheelUnit::Page => MouseWheelSource::Wheel,
            },
            modifiers: self.modifiers,
        });
        self.frame();
    }

    // ── Keyboard ─────────────────────────────────────────────────────────

    /// Holds these modifiers from now on.
    pub fn hold(&mut self, modifiers: Modifiers) {
        if self.modifiers != modifiers {
            self.modifiers = modifiers;
            self.send(Event::ModifiersChanged(modifiers));
        }
    }

    /// Presses and releases `key` with `modifiers`. Use
    /// `Modifiers::COMMAND` for what is ⌘ on a Mac and Ctrl elsewhere.
    pub fn key(&mut self, modifiers: Modifiers, key: Key) {
        let held = self.press_key(modifiers, key);
        self.frame();
        self.release_key(held, key);
    }

    /// The first half of [`Harness::key`], without drawing: the frame that
    /// follows is the first to know of it, for [`Harness::record_frame`].
    /// Gives what was held before, for [`Harness::release_key`].
    pub fn press_key(&mut self, modifiers: Modifiers, key: Key) -> Modifiers {
        self.rest();
        self.press_now(modifiers, key)
    }

    /// [`Harness::key`] without waiting for anything first: for keys while
    /// something is under way.
    pub fn key_now(&mut self, modifiers: Modifiers, key: Key) {
        let held = self.press_down_now(modifiers, key);
        self.release_key(held, key);
    }

    /// The first half of [`Harness::key_now`]: one frame with `key` down.
    /// Give what it returns to [`Harness::release_key`].
    pub fn press_down_now(&mut self, modifiers: Modifiers, key: Key) -> Modifiers {
        let held = self.press_now(modifiers, key);
        self.frame();
        held
    }

    fn press_now(&mut self, modifiers: Modifiers, key: Key) -> Modifiers {
        let held = self.modifiers;
        self.hold(as_pressed(modifiers));
        self.press(key, None);
        held
    }

    /// The second half: lets go of `key`, and holds `held` again.
    pub fn release_key(&mut self, held: Modifiers, key: Key) {
        self.release(key);
        self.hold(held);
        self.frame();
    }

    /// Presses several chords before one frame, so that it gets them all, and
    /// lets go of them. Like [`Harness::key_now`] it waits for nothing first.
    pub fn keys_at_once(&mut self, chords: &[(Modifiers, Key)]) {
        self.send_keys(chords);
        self.frame();
    }

    /// [`Harness::keys_at_once`] with the frame left to come, for what else
    /// it is to bring.
    pub fn send_keys(&mut self, chords: &[(Modifiers, Key)]) {
        for &(modifiers, key) in chords {
            let held = self.press_now(modifiers, key);
            self.release(key);
            self.hold(held);
        }
    }

    /// `key`, which is down, sends itself again, as a key held down does.
    /// The frame is left to come.
    pub fn repeat_key(&mut self, key: Key) {
        self.press(key, None);
    }

    /// A press of `key` for the window `number` (1 is the main one), whichever
    /// has the focus, given with that window's next frame: what another window
    /// gets in the same frame as the focused one.
    pub fn press_in_window(&mut self, number: usize, modifiers: Modifiers, key: Key) {
        let modifiers = as_pressed(modifiers);
        self.windows().open[number - 1].events.push(Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        });
        self.touch();
    }

    /// Minimizes the focused window, or brings it back.
    pub fn minimize(&mut self, minimized: bool) {
        self.rest();
        self.minimize_now(minimized);
        self.frame();
    }

    /// [`Harness::minimize`] before a frame has read what was sent. The frame
    /// is left to come.
    pub fn minimize_now(&mut self, minimized: bool) {
        self.windows().focused().info.minimized = Some(minimized);
        self.touch();
    }

    /// Types `text`, a key and a frame per character.
    pub fn type_text(&mut self, text: &str) {
        self.rest();
        text.chars().for_each(|char| self.type_now(char));
    }

    /// One character of [`Harness::type_text`], without waiting first.
    pub fn type_now(&mut self, char: char) {
        if let Some(key) = self.press_char(char) {
            self.frame();
            self.release(key);
        }
        self.frame();
    }

    /// Gives the next frame the typing of `char`: its key going down, with
    /// its text, or the text alone when it has no key. The key to release.
    pub(super) fn press_char(&mut self, char: char) -> Option<Key> {
        let typed = char.to_string();
        let key = match char {
            ' ' => Some(Key::Space),
            _ => Key::from_name(&typed.to_uppercase()),
        };
        match key {
            Some(key) => self.press(key, Some(typed)),
            None => self.send(Event::Text(typed)),
        }
        key
    }

    fn press(&mut self, key: Key, text: Option<String>) {
        if let Some(app) = &self.app {
            if let Some(action) = app.shortcut_registry.match_event(&key, &self.modifiers) {
                features::action(action);
            }
        }
        if let Some(event) = clipboard_event(self.modifiers, key) {
            match event {
                Event::Paste(_) => {
                    let text = self.desktop.text().replace("\r\n", "\n");
                    if !text.is_empty() {
                        self.send(Event::Paste(text));
                    }
                }
                event => self.send(event),
            }
            return;
        }
        self.send_key(key, true);
        if let Some(text) = text {
            self.send(Event::Text(text));
        }
    }

    pub(super) fn release(&mut self, key: Key) {
        self.send_key(key, false);
    }

    fn send_key(&mut self, key: Key, pressed: bool) {
        self.send(Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers: self.modifiers,
        });
    }

    // ── Files dragged in, windows, pickers ───────────────────────────────

    /// Files held over a place, dragged in from the system's file manager.
    /// The window learns of the files but, as on a real desktop, gets no
    /// pointer moves.
    pub fn hold_files(&mut self, at: Pos2, paths: &[PathBuf]) {
        self.rest();
        self.leave();
        let zoom = self.zoom();
        {
            let mut windows = self.windows();
            let window = windows.focused();
            put_pointer_on_screen(Some(window.rect.min + at.to_vec2() * zoom));
            window.hovered_files = paths
                .iter()
                .map(|path| egui::HoveredFile {
                    path: Some(path.clone()),
                    ..Default::default()
                })
                .collect();
        }
        self.frame();
    }

    /// Drops files on a place. What they open comes from another thread:
    /// follow it with [`Harness::wait_for`].
    pub fn drop_files(&mut self, at: Pos2, paths: &[PathBuf]) {
        self.hold_files(at, paths);
        {
            let mut windows = self.windows();
            let window = windows.focused();
            window.hovered_files.clear();
            for path in paths {
                window
                    .dropped_files
                    .push(Arc::new(DroppedFile(path.clone())));
            }
        }
        self.frame();
    }

    /// What the next file or folder picker answers; it is cancelled without.
    /// Follow what opens it with [`Harness::wait_for`].
    pub fn answer_picker(&mut self, paths: &[PathBuf]) {
        self.desktop.answer_picker(paths.to_vec());
    }

    /// What is on the clipboard, put there by the app or by [`Harness::copy`].
    pub fn clipboard(&mut self) -> String {
        self.rest();
        self.desktop.text()
    }

    /// Another program copies `text`.
    pub fn copy(&mut self, text: &str) {
        self.desktop.copy(text.into());
    }

    /// Brings a window to the front: input goes there from now on. 1 is the
    /// main window; the others are numbered as in the recording.
    pub fn focus_window(&mut self, number: usize) {
        self.rest();
        {
            let mut windows = self.windows();
            let found = number.checked_sub(1).and_then(|at| windows.open.get(at));
            let id = found.unwrap_or_else(|| panic!("no window {number}")).id;
            windows.focus(id);
        }
        self.pointer = None;
        self.touch();
        self.frame();
    }

    /// The system asks the focused window to close.
    pub fn close_window(&mut self) {
        self.rest();
        let close = egui::ViewportEvent::Close;
        self.windows().focused().info.events.push(close);
        self.touch();
        self.frame();
    }

    /// The window manager gives the focused window this size and keeps it
    /// there, whatever the app asks for.
    pub fn tile_window(&mut self, size: Vec2) {
        self.rest();
        self.windows().focused().tiled = true;
        self.resize_window(size);
    }

    /// Resizes the focused window by its edge.
    pub fn resize_window(&mut self, size: Vec2) {
        self.rest();
        self.windows().focused().resize(size);
        self.touch();
        self.frame();
    }
}

/// `COMMAND` stands for a key that is a different one on each system.
fn as_pressed(modifiers: Modifiers) -> Modifiers {
    let mut pressed = modifiers;
    if cfg!(target_os = "macos") {
        pressed.mac_cmd = modifiers.command || modifiers.mac_cmd;
        pressed.command = pressed.mac_cmd;
    } else {
        pressed.ctrl = modifiers.command || modifiers.ctrl;
        pressed.command = pressed.ctrl;
        pressed.mac_cmd = false;
    }
    pressed
}

/// The chords egui-winit turns into clipboard events instead of keys.
fn clipboard_event(modifiers: Modifiers, key: Key) -> Option<Event> {
    let windows = cfg!(target_os = "windows");
    match key {
        Key::X if modifiers.command_only() => Some(Event::Cut),
        Key::C if modifiers.command_only() => Some(Event::Copy),
        Key::V if modifiers.command_only() => Some(Event::Paste(String::new())),
        Key::Delete if windows && modifiers.shift => Some(Event::Cut),
        Key::Insert if windows && modifiers.ctrl => Some(Event::Copy),
        Key::Insert if windows && modifiers.shift => Some(Event::Paste(String::new())),
        _ => None,
    }
}

/// A file dropped on the window, read when the app asks for its bytes.
#[derive(Debug)]
struct DroppedFile(PathBuf);

impl egui::DroppedFile for DroppedFile {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_key_is_the_systems_own() {
        let pressed = as_pressed(Modifiers::COMMAND);
        assert!(pressed.command);
        assert_eq!(pressed.mac_cmd, cfg!(target_os = "macos"));
        assert_eq!(pressed.ctrl, !cfg!(target_os = "macos"));
        assert_eq!(as_pressed(Modifiers::NONE), Modifiers::NONE);
    }

    #[test]
    fn copy_and_paste_chords_are_clipboard_events() {
        let command = as_pressed(Modifiers::COMMAND);
        assert_eq!(clipboard_event(command, Key::C), Some(Event::Copy));
        let with_shift = command | Modifiers::SHIFT;
        assert_eq!(clipboard_event(with_shift, Key::C), None);
        assert_eq!(clipboard_event(Modifiers::NONE, Key::C), None);
    }
}
