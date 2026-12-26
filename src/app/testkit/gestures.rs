//! What a person does that takes more than one event, what a scenario asks
//! about the app's answer to it, and watching every frame while it happens.

use egui::{Event, ImeEvent, Key, Modifiers, PointerButton, Pos2, Rect};

use super::harness::{FrameCheck, Harness};
use super::probe::Probe;
use crate::shortcuts::{AppAction, ShortcutRegistry};
use crate::theme::TITLEBAR_H;

/// The session list's place in a window of the usual size.
const LIST_RIGHT: f32 = 180.0;
const LIST_BOTTOM: f32 = 500.0;
/// Where the right panel begins in such a window.
const PANEL_LEFT: f32 = 1100.0;
/// How far apart the middles of two texts of one line may be.
const SAME_LINE: f32 = 6.0;
/// How far a card's gear may be from the line of its name.
const GEAR_REACH: f32 = 10.0;

fn in_session_list(r: &Rect) -> bool {
    r.max.x < LIST_RIGHT && r.max.y < LIST_BOTTOM
}

/// Under the title bar, which off a Mac draws a × of its own above the panel.
fn in_right_panel(r: &Rect) -> bool {
    r.min.x >= PANEL_LEFT && r.min.y >= TITLEBAR_H
}

/// The keys of `action` as it comes, on this system.
fn chord_of(action: AppAction) -> (Modifiers, Key) {
    let registry = ShortcutRegistry::new();
    let chord = registry.find_shortcut(action);
    let chord = chord.unwrap_or_else(|| panic!("no chord for {action:?}"));
    let mut modifiers = Modifiers::NONE;
    for (held, modifier) in [
        (chord.ctrl, Modifiers::COMMAND),
        (chord.shift, Modifiers::SHIFT),
        (chord.alt, Modifiers::ALT),
        (chord.control, Modifiers::CTRL),
    ] {
        if held {
            modifiers |= modifier;
        }
    }
    (modifiers, chord.key)
}

impl Harness {
    /// A workspace named `alpha` and the app started on it: one terminal,
    /// session 1, with the keyboard.
    pub fn start_in_alpha(&mut self) {
        self.start_in_alpha_beside(&[]);
    }

    /// [`Harness::start_in_alpha`] with other workspaces listed after it.
    pub fn start_in_alpha_beside(&mut self, others: &[&str]) {
        self.workspace("alpha");
        for other in others {
            self.workspace(other);
        }
        self.setting("default_workspace_id", 1);
        self.start();
    }

    /// [`Harness::start_in_alpha`], and session 1 shows `output` at the top
    /// of an empty screen.
    pub fn start_showing(&mut self, output: &str) {
        self.start_in_alpha();
        self.show(1, output);
    }

    /// Clears the screen of `session` and prints `output` from its top.
    pub fn show(&mut self, session: u32, output: &str) {
        let cleared = format!("\x1b[H\x1b[2J\x1b[3J{output}");
        self.shell_prints(session, cleared.as_bytes());
    }

    // ── Chords that are others on a Mac ──────────────────────────────────

    /// ⌘1–9 on a Mac, Ctrl+Shift+1–9 elsewhere.
    pub fn numbered_tab_modifiers() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers::COMMAND
        } else {
            Modifiers::COMMAND | Modifiers::SHIFT
        }
    }

    /// ⌘[ / ⌘] on a Mac, Ctrl+Alt+[ / ] elsewhere: Back and Forward.
    pub fn history_modifiers() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers::COMMAND
        } else {
            Modifiers::COMMAND | Modifiers::ALT
        }
    }

    /// The middle of the `index`th character of the one text on screen that
    /// is `text`: in a terminal, a cell. `text` begins with no blank.
    pub fn at_char(&mut self, text: &str, index: usize) -> Pos2 {
        let rect = self.find_text(text);
        let each = rect.width() / text.chars().count() as f32;
        Pos2::new(rect.min.x + each * (index as f32 + 0.5), rect.center().y)
    }

    /// The name the tab of `session` goes by. Scenarios ask rather than
    /// say it: it is the shell's title, and that is another on each system.
    pub fn name_of(&mut self, session: u32) -> String {
        let p = self.probe();
        let pane = p.panes.iter().find(|pane| pane.session == Some(session));
        pane.expect("a tab for the session").label.clone()
    }

    /// Picks `entry` in the menu of the card of the workspace `name`.
    pub fn card_menu(&mut self, name: &str, entry: &str) {
        let card = self.in_cards(name);
        self.click(card, PointerButton::Secondary);
        self.click_text(entry);
    }

    /// The first place `text` stands in the session list.
    pub fn in_list(&mut self, text: &str) -> Pos2 {
        let found = self.texts(text);
        let in_list = found.iter().find(|r| in_session_list(r));
        let rect = in_list.unwrap_or_else(|| panic!("{text:?} is not in the list: {found:#?}"));
        rect.center()
    }

    /// [`Harness::in_list`] for a name cut off with …: the row whose text
    /// begins with `start`.
    pub fn in_list_starting(&mut self, start: &str) -> Pos2 {
        self.starting(start, in_session_list)
    }

    /// The same for an entry of the right panel.
    pub fn in_panel_starting(&mut self, start: &str) -> Pos2 {
        self.starting(start, in_right_panel)
    }

    /// The same anywhere on screen: for a text that ends with a chord, which
    /// is written another way on each system.
    pub fn on_screen_starting(&mut self, start: &str) -> Pos2 {
        self.starting(start, |_| true)
    }

    fn starting(&mut self, start: &str, within: fn(&Rect) -> bool) -> Pos2 {
        self.rest();
        let window = self.windows().focused_index();
        let texts = &self.rest().texts[window];
        let found = texts
            .iter()
            .filter(|t| t.text.starts_with(start))
            .find(|t| within(&t.rect));
        match found {
            Some(text) => text.rect.center(),
            None => panic!("nothing there begins with {start:?}: {texts:#?}"),
        }
    }

    /// Opens the menu of the button at `button` and picks `entry`.
    pub fn choose(&mut self, button: Pos2, entry: &str) {
        self.click(button, PointerButton::Primary);
        self.click_text(entry);
    }

    /// Presses the chord the app has for `action`.
    pub fn press_shortcut(&mut self, action: AppAction) {
        let (modifiers, key) = chord_of(action);
        self.key(modifiers, key);
    }

    /// The chords of `actions`, all pressed before one frame.
    pub fn shortcuts_at_once(&mut self, actions: &[AppAction]) {
        let chords: Vec<_> = actions.iter().map(|&action| chord_of(action)).collect();
        self.keys_at_once(&chords);
    }

    pub fn escape(&mut self) {
        self.key(Modifiers::NONE, Key::Escape);
    }

    /// Closes the main window and answers that the app is to quit.
    pub fn quit(&mut self) {
        self.close_window();
        self.click_text("Quit");
        self.settle("gone", |p| !p.running);
    }

    pub fn enter(&mut self) {
        self.key(Modifiers::NONE, Key::Enter);
    }

    /// The name of the tab in front.
    pub fn front(&mut self) -> String {
        let p = self.probe();
        let pane = p.focused_pane.and_then(|id| p.pane(id));
        pane.expect("a tab in front").label.clone()
    }

    /// The last place `text` stands in the session list: of two rows of one
    /// name, the one listed later.
    pub fn last_in_list(&mut self, text: &str) -> Pos2 {
        let found = self.texts(text);
        let in_list = found.iter().rev().find(|r| in_session_list(r));
        let rect = in_list.unwrap_or_else(|| panic!("{text:?} is not in the list: {found:#?}"));
        rect.center()
    }

    /// Whether the dialog `name` is up ([`Probe::dialogs`]).
    pub fn dialog_open(&mut self, name: &str) -> bool {
        self.probe().dialog(name)
    }

    /// The gear on the card of the workspace `name`.
    pub fn gear(&mut self, name: &str) -> Pos2 {
        let card = self.in_cards(name);
        let found = self.texts("\u{2699}");
        let on_card = found
            .iter()
            .find(|r| (r.center().y - card.y).abs() < GEAR_REACH);
        on_card.expect("a gear on the card").center()
    }

    /// Where a dialog says `text`: what is behind it says it too, under the
    /// dim. Its own is the one drawn last.
    pub fn in_dialog(&mut self, text: &str) -> Pos2 {
        let found = self.texts(text);
        let last = found.last();
        let last = last.unwrap_or_else(|| panic!("no {text:?} on screen"));
        last.center()
    }

    /// The card of the workspace `name`, under the session list.
    pub fn in_cards(&mut self, name: &str) -> Pos2 {
        let found = self.texts(name);
        let card = found
            .iter()
            .find(|r| r.max.x < LIST_RIGHT && r.min.y > LIST_BOTTOM);
        let card = card.unwrap_or_else(|| panic!("no card {name:?}: {found:#?}"));
        card.center()
    }

    /// The names of `names` that the session list shows, from the top. Each
    /// counts where it is drawn first: a tooltip says it again, on top.
    pub fn rows_of(&mut self, names: &[&str]) -> Vec<String> {
        self.top_to_bottom(names, in_session_list, 1)
    }

    /// [`Harness::rows_of`] for a sort that shows a tab under several
    /// headings: a name counts every time. The pointer must rest where it
    /// brings up no tooltip.
    pub fn every_row_of(&mut self, names: &[&str]) -> Vec<String> {
        self.top_to_bottom(names, in_session_list, usize::MAX)
    }

    /// [`Harness::rows_of`] for the workspace cards under the list.
    pub fn cards_of(&mut self, names: &[&str]) -> Vec<String> {
        self.top_to_bottom(names, |r| r.max.x < LIST_RIGHT && r.min.y > LIST_BOTTOM, 1)
    }

    fn top_to_bottom(
        &mut self,
        names: &[&str],
        within: fn(&Rect) -> bool,
        times: usize,
    ) -> Vec<String> {
        let mut found: Vec<(f32, &str)> = Vec::new();
        for &name in names {
            let at = self.texts(name).into_iter().filter(within).take(times);
            found.extend(at.map(|r| (r.min.y, name)));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, name)| name.to_owned()).collect()
    }

    /// The first place `text` stands in the right panel.
    pub fn in_panel(&mut self, text: &str) -> Pos2 {
        let found = self.texts(text);
        let entry = found.iter().find(|r| in_right_panel(r));
        match entry {
            Some(rect) => rect.center(),
            None => panic!(
                "{text:?} is not in the right panel: {:#?}",
                self.probe().texts
            ),
        }
    }

    /// The `symbol` in the right panel on the line that reads `of`: one of
    /// the buttons of that line.
    pub fn on_line(&mut self, of: &str, symbol: &str) -> Pos2 {
        let line = self.in_panel(of);
        let found = self.texts(symbol);
        let there = found
            .iter()
            .find(|r| in_right_panel(r) && (r.center().y - line.y).abs() < SAME_LINE);
        let there = there.unwrap_or_else(|| panic!("no {symbol:?} beside {of:?}: {found:#?}"));
        there.center()
    }

    /// Before the start: makes `folder` under [`Harness::work`] a repository
    /// with `files` in its first commit.
    pub fn repository(&mut self, folder: &str, files: &[(&str, &str)]) {
        for (name, text) in files {
            self.write_file(&format!("{folder}/{name}"), text);
        }
        self.git(folder, &["init", "-q"]);
        self.git(folder, &["add", "."]);
        self.git(folder, &["commit", "-qm", "first"]);
    }

    /// Renames the tab whose row is found by `current`.
    pub fn rename_tab(&mut self, current: &str, to: &str) {
        let row = self.in_list(current);
        self.rename_row(row, to);
    }

    /// Renames the tab of the session list's row at `row`.
    pub fn rename_row(&mut self, row: Pos2, to: &str) {
        self.click(row, PointerButton::Secondary);
        self.click_text("Rename");
        self.key(Modifiers::COMMAND, Key::A);
        self.type_text(to);
        self.key(Modifiers::NONE, Key::Enter);
    }

    /// Another terminal in the focused split, by key.
    pub fn open_terminal(&mut self) {
        let before = self.probe().sessions.len();
        self.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
        self.settle("another terminal", |p| p.sessions.len() == before + 1);
    }

    /// Three quick clicks: a double click and another.
    pub fn triple_click(&mut self, at: Pos2) {
        self.double_click(at);
        self.button(PointerButton::Primary, true);
        self.button(PointerButton::Primary, false);
    }

    /// An input method composes `commit`, showing each of `preedits` on the
    /// way, a frame each.
    pub fn compose(&mut self, preedits: &[&str], commit: &str) {
        self.rest();
        for preedit in preedits {
            self.send(Event::Ime(ImeEvent::Preedit {
                text: (*preedit).into(),
                active_range_chars: None,
            }));
            self.frame();
        }
        self.send(Event::Ime(ImeEvent::Commit(commit.into())));
        self.frame();
    }

    /// The app as it is, without waiting for anything.
    pub(super) fn now(&mut self) -> Probe {
        self.look().probe
    }

    /// What the app has asked of the desktop since the last recorded step.
    pub fn asked(&mut self) -> Vec<String> {
        self.rest();
        self.desktop.asked()
    }

    /// From now on every frame of the main window must pass `check`; `None`
    /// ends it. Gives how many frames were checked since it began.
    pub(super) fn watch_frames(&mut self, check: Option<FrameCheck>) -> u32 {
        self.watch = check;
        std::mem::take(&mut self.watched)
    }
}
