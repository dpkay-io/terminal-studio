//! A main screen (a terminal in every colour beside the diff of a file) and
//! a dialog, in every theme. The first theme is recorded whole; each other
//! one as the colours that differ from it, which also fails on anything else
//! that differs. What is drawn is checked for being readable.

use egui::{Key, Modifiers, MouseWheelUnit, Vec2};

use super::git_steps::{open_diff, open_git};
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Readability, Scenario, Shown};
use crate::shortcuts::AppAction;
use crate::theme::{self, ThemeId};

/// Five themes a scenario, so each takes seconds.
const EACH: usize = 5;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Themes,
        &[
            ("themes_from_catppuccin_mocha", |h| themes(h, 0)),
            ("themes_from_tokyo_night", |h| themes(h, EACH)),
            ("themes_from_github_dark", |h| themes(h, 2 * EACH)),
            ("a_light_theme_saved", light_theme_saved),
            ("a_second_window_in_a_light_theme", light_second_window),
        ],
    )
}

/// What `theme.rs` promises: WCAG AA for every text, an icon's ratio for the
/// quiet ones and at least as much in a terminal, whose colours the program
/// in it picks.
const TEXT: f32 = theme::CONTRAST_AA;
const FAINT: f32 = theme::CONTRAST_NON_TEXT;
const TITLE_BAR: f32 = 28.0;
/// How tall the strip under a pane is that names it.
const INFO_BAR: f32 = 22.0;
/// Icons that are quiet on purpose, or greyed out while they do nothing.
const QUIET_ICONS: [&str; 3] = ["\u{2190}", "\u{2192}", "\u{2699}"];
/// The change arrows of a diff with one change: egui fades them further.
const GREYED_OUT: [&str; 2] = ["\u{2191}", "\u{2193}"];

/// What opens over the main screen.
const OVERLAYS: [(&str, AppAction); 5] = [
    ("the settings", AppAction::OpenSettings),
    ("the shortcuts", AppAction::ToggleShortcutHelp),
    ("the palette", AppAction::CommandPalette),
    ("the switcher", AppAction::OpenQuickSwitcher),
    ("closed sessions", AppAction::ReopenClosedSession),
];

/// The sixteen colours as text and as background, bold, faint and reversed.
fn palette() -> String {
    let mut out = String::new();
    for first in [30, 90, 40, 100] {
        for colour in first..first + 8 {
            out += &format!("\x1b[{colour}m {colour:>3} \x1b[0m");
        }
        out += "\r\n";
    }
    out + "\x1b[1mbold\x1b[0m \x1b[2mfaint\x1b[0m \x1b[7mreversed\x1b[0m\r\nts$ "
}

fn screen(h: &mut Harness) {
    let text = "one\ntwo\nthree\n";
    h.repository("alpha", &[("kept.txt", text)]);
    h.write_file("alpha/kept.txt", "one\n2\nthree\n");
    open_git(h);
    open_diff(h, "kept.txt");
    h.settle("its diff", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::SplitVertical);
    h.settle("beside a terminal", |p| p.sessions.len() == 2);
    h.show(2, &palette());
}

fn pick_theme(h: &mut Harness, theme: ThemeId) {
    h.press_shortcut(AppAction::OpenSettings);
    // One of the last, in a list that shows a few rows.
    if h.texts(theme.name()).is_empty() {
        let list = h.find_text(ThemeId::ALL[0].name()).center();
        h.scroll(list, Vec2::new(0.0, -100.0), MouseWheelUnit::Line);
    }
    h.click_text(theme.name());
    h.key(Modifiers::NONE, Key::Escape);
    let saved = h.data_file_text("settings.json").expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    let id = serde_json::to_value(theme).expect("a name");
    assert_eq!(saved["theme_id"], id);
}

/// The dialog that asks before quitting, on screen.
fn ask_to_quit(h: &mut Harness) {
    h.close_window();
    assert!(h.probe().dialog("quit"));
}

/// The themes from the `from`th on, the first of them recorded whole.
fn themes(h: &mut Harness, from: usize) {
    screen(h);
    let mut firsts: Option<(Shown, Shown)> = None;
    for (at, &theme) in ThemeId::ALL.iter().enumerate().skip(from).take(EACH) {
        let name = theme.name();
        // The app starts in the first theme of all.
        if at > 0 {
            pick_theme(h, theme);
        }
        match &firsts {
            None => h.record(&format!("{name}: a terminal and a diff")),
            Some((main, _)) => h.record_colours(name, main),
        }
        let main = h.shown();
        check_readable(h, &main, name);
        ask_to_quit(h);
        match &firsts {
            None => h.record(&format!("{name}: a dialog")),
            Some((_, dialog)) => h.record_colours(&format!("{name}: a dialog"), dialog),
        }
        let dialog = h.shown();
        check_readable(h, &dialog, name);
        h.key(Modifiers::NONE, Key::Escape);
        for (what, action) in OVERLAYS {
            h.press_shortcut(action);
            let shown = h.shown();
            assert_ne!(shown, main, "{name}: {what} opened");
            check_readable(h, &shown, &format!("{name}: {what}"));
            h.key(Modifiers::NONE, Key::Escape);
        }
        firsts.get_or_insert((main, dialog));
    }
}

/// The bug: egui's own texts kept the dark theme's pale colour until a theme
/// was picked again.
fn light_theme_saved(h: &mut Harness) {
    let light = serde_json::to_value(ThemeId::SolarizedLight).expect("a name");
    h.setting("theme_id", light);
    screen(h);
    h.record("in the theme that was saved");
    let shown = h.shown();
    check_readable(h, &shown, "as saved");
}

/// How much `read` has to stand out where it isn't in a terminal.
fn floor(read: &Readability) -> f32 {
    if QUIET_ICONS.contains(&read.text.as_str()) {
        FAINT
    } else {
        TEXT
    }
}

/// The bug: a second window had black behind its panels, and a light theme's
/// dark text on it.
fn light_second_window(h: &mut Harness) {
    two_windows(h);
    pick_theme(h, ThemeId::SolarizedLight);
    h.record("two windows in a light theme");
    let shown = h.shown_in_window(2);
    let texts = shown.readability();
    assert!(texts.len() > 20, "{}", texts.len());
    for read in texts {
        assert!(read.contrast >= FAINT, "{read:?}");
    }
}

/// Every text on screen can be read.
fn check_readable(h: &mut Harness, shown: &Shown, theme: &str) {
    let panes = h.probe().panes;
    let shown_panes: Vec<_> = panes
        .iter()
        .filter_map(|p| Some((p.kind, p.rect?)))
        .collect();
    let mut checked = [0; 4];
    for read in shown.readability() {
        let at = read.rect.center();
        let in_bar = shown_panes.iter().any(|(_, pane)| {
            let under = pane.max.y..pane.max.y + INFO_BAR;
            under.contains(&at.y) && (pane.min.x..pane.max.x).contains(&at.x)
        });
        let in_terminal = shown_panes
            .iter()
            .any(|(kind, pane)| *kind == "terminal" && pane.contains(at));
        let (part, at_least) = if at.y < TITLE_BAR {
            (0, floor(&read))
        } else if in_bar {
            (1, floor(&read))
        } else if in_terminal {
            (2, FAINT)
        } else if GREYED_OUT.contains(&read.text.as_str()) {
            continue;
        } else {
            (3, floor(&read))
        };
        checked[part] += 1;
        assert!(read.contrast >= at_least, "{theme}: {read:?}");
    }
    assert!(checked.iter().all(|&n| n > 3), "{theme}: {checked:?}");
}
