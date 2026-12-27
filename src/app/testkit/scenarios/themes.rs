//! A main screen (a terminal in every colour beside the diff of a file) and
//! a dialog, in every theme. The first theme is recorded whole; each other
//! one as the colours that differ from it, which also fails on anything else
//! that differs. What is drawn is checked for being readable.

use egui::{Key, Modifiers, MouseWheelUnit, Vec2};

use super::git_steps::{open_diff, open_git};
use crate::app::testkit::{Area, Harness, Scenario, Shown};
use crate::shortcuts::AppAction;
use crate::theme::{self, ThemeId};

/// Five themes a scenario, so each takes seconds.
const EACH: usize = 5;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Themes,
        &[
            ("zz_contrast_a", |h| contrast(h, 0)),
            ("zz_contrast_b", |h| contrast(h, 4)),
            ("zz_contrast_c", |h| contrast(h, 8)),
            ("zz_contrast_d", |h| contrast(h, 12)),
            ("themes_from_catppuccin_mocha", |h| themes(h, 0)),
            ("themes_from_tokyo_night", |h| themes(h, EACH)),
            ("themes_from_github_dark", |h| themes(h, 2 * EACH)),
        ],
    )
}

/// What `theme.rs` promises: WCAG AA on the title bar and the info bars, an
/// icon's ratio on a greyed-out button and at least as much in a terminal.
const TEXT: f32 = theme::CONTRAST_AA;
const FAINT: f32 = theme::CONTRAST_NON_TEXT;
const TITLE_BAR: f32 = 28.0;
/// How tall the strip under a pane is that names it.
const INFO_BAR: f32 = 22.0;
const HISTORY_ARROWS: [&str; 2] = ["\u{2190}", "\u{2192}"];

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
        check_bars_and_terminal(h, &main, name);
        ask_to_quit(h);
        match &firsts {
            None => h.record(&format!("{name}: a dialog")),
            Some((_, dialog)) => h.record_colours(&format!("{name}: a dialog"), dialog),
        }
        let dialog = h.shown();
        h.key(Modifiers::NONE, Key::Escape);
        firsts.get_or_insert((main, dialog));
    }
}

fn check_bars_and_terminal(h: &mut Harness, shown: &Shown, theme: &str) {
    let panes = h.probe().panes;
    let shown_panes: Vec<_> = panes
        .iter()
        .filter_map(|p| Some((p.kind, p.rect?)))
        .collect();
    let mut checked = [0; 3];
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
            let greyed = HISTORY_ARROWS.contains(&read.text.as_str());
            (0, if greyed { FAINT } else { TEXT })
        } else if in_bar {
            (1, TEXT)
        } else if in_terminal {
            (2, FAINT)
        } else {
            continue;
        };
        checked[part] += 1;
        assert!(read.contrast >= at_least, "{theme}: {read:?}");
    }
    assert!(checked.iter().all(|&n| n > 3), "{theme}: {checked:?}");
}

fn say(h: &mut Harness, theme: &str, what: &str) {
    if theme == "Catppuccin Latte" && ["main", "switcher"].contains(&what) {
        println!("DUMP {what}\n{:#?}\nEND", h.shown());
    }
    for read in h.shown().readability() {
        if read.contrast < TEXT {
            println!("LOW|{theme}|{what}|{:?}|{:.1}", read.text, read.contrast);
        }
    }
}

fn contrast(h: &mut Harness, from: usize) {
    screen(h);
    for (at, &theme) in ThemeId::ALL.iter().enumerate().skip(from).take(4) {
        let name = theme.name();
        if at > 0 {
            pick_theme(h, theme);
        }
        say(h, name, "main");
        for (action, what) in [
            (AppAction::OpenSettings, "settings"),
            (AppAction::ToggleShortcutHelp, "shortcuts"),
            (AppAction::CommandPalette, "palette"),
            (AppAction::OpenQuickSwitcher, "switcher"),
            (AppAction::ReopenClosedSession, "closed"),
        ] {
            h.press_shortcut(action);
            say(h, name, what);
            h.key(Modifiers::NONE, Key::Escape);
        }
        ask_to_quit(h);
        say(h, name, "quit");
        h.key(Modifiers::NONE, Key::Escape);
    }
}
