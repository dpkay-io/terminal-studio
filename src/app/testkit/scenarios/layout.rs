//! The same work in windows of different widths: the title bar, the panels,
//! the splits and the dialogs.

use egui::{vec2, Modifiers, PointerButton, Rect};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::{AppAction, ShortcutRegistry};
use crate::theme::TITLEBAR_H;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Layout,
        &[
            ("427_points_wide", narrowest),
            // Settings is 1054 points wide whatever the window: see
            // docs/restructure/bugs.md.
            ("800_points_wide", |h| at_width(h, 800.0, &["settings"])),
            ("1280_points_wide", |h| at_width(h, 1280.0, &[])),
            ("2560_points_wide", |h| at_width(h, 2560.0, &[])),
        ],
    )
}

const HEIGHT: f32 = 700.0;
/// A name too long for a narrow title bar.
const LONG_NAME: &str = "a terminal with a name far too long for any narrow window";

/// Two splits, a long name in front, an editor beside it, a note.
fn busy(h: &mut Harness) {
    h.write_file(
        "alpha/plan.txt",
        "a line that is long enough to meet the edge of a narrow split\n",
    );
    h.start_in_alpha_beside(&["beta"]);
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("meet the edge"));
    h.press_shortcut(AppAction::SplitVertical);
    h.settle("a split", |p| p.splits.len() == 2);
    let current = h.name_of(2);
    let row = h.last_in_list(&current);
    h.rename_row(row, LONG_NAME);
}

/// What the title bar says is inside the window, in order, none over another.
/// A title too long for its place is cut off there by clipping, which leaves
/// its rectangle as long as the name (no "…": docs/restructure/bugs.md), so
/// only where it begins is checked.
fn assert_title_bar(h: &mut Harness, width: f32) -> Vec<String> {
    let mut bar = h.texts_above(TITLEBAR_H);
    let front = h.front();
    let title = bar.iter().position(|(text, _)| *text == front);
    let (_, title) = bar.remove(title.expect("the title is there"));
    let arrow = bar.iter().find(|(text, _)| text == "\u{2192}");
    assert!(arrow.expect("Forward is there").1.max.x <= title.min.x);
    let window = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, TITLEBAR_H));
    for (text, rect) in &bar {
        assert!(window.contains_rect(*rect), "{text:?} is outside: {rect:?}");
    }
    for pair in bar.windows(2) {
        let (left, right) = (&pair[0], &pair[1]);
        assert!(
            left.1.max.x <= right.1.min.x + 0.5,
            "{left:?} over {right:?}"
        );
    }
    bar.into_iter().map(|(text, _)| text).collect()
}

/// The dialogs, open in turn. Those of `cut` reach over the window's edge
/// today; every other one is whole.
fn dialogs(h: &mut Harness, width: f32, cut: &[&str]) {
    for (action, name, last) in [
        (
            AppAction::OpenSettings,
            "settings",
            "Restore last session on launch",
        ),
        (
            AppAction::ToggleShortcutHelp,
            "shortcuts",
            "Keyboard Shortcuts",
        ),
        (AppAction::CommandPalette, "palette", "Toggle left sidebar"),
    ] {
        h.press_shortcut(action);
        assert!(h.dialog_open(name), "{name}");
        let found = h.find_text(last);
        let whole = found.min.x >= 0.0 && found.max.x <= width;
        assert_eq!(whole, !cut.contains(&name), "{name}: {last:?} at {found:?}");
        h.record(&format!("{name}, open"));
        h.escape();
    }
}

fn at_width(h: &mut Harness, width: f32, cut: &[&str]) {
    busy(h);
    h.resize_window(vec2(width, HEIGHT));
    let bar = assert_title_bar(h, width);
    for part in ["\u{2190}", "\u{2192}", "\u{2699}"] {
        assert!(bar.iter().any(|t| t == part), "{part} is gone: {bar:?}");
    }
    h.record("the work");
    dialogs(h, width, cut);
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
}

/// Narrower than the app lets itself be: it asks to be as wide as 640, which
/// a tiling window manager does not do.
fn narrowest(h: &mut Harness) {
    busy(h);
    let wide = assert_title_bar(h, 1280.0);
    h.tile_window(vec2(427.0, HEIGHT));
    let narrow = assert_title_bar(h, 427.0);
    let registry = ShortcutRegistry::new();
    for action in [AppAction::OpenQuickSwitcher, AppAction::ToggleShortcutHelp] {
        let hint = registry.find_shortcut(action).expect("a chord").label();
        assert!(wide.contains(&hint), "{hint}: {wide:?}");
        assert!(!narrow.contains(&hint), "{hint} has not given way");
    }
    for part in ["\u{2190}", "\u{2192}", "\u{2699}"] {
        assert!(
            narrow.iter().any(|t| t == part),
            "{part} is gone: {narrow:?}"
        );
    }
    h.record("the work, the title bar without its hints");

    // The session list still answers.
    let row = h.in_list("plan.txt");
    h.click(row, PointerButton::Primary);
    assert_eq!(h.front(), "plan.txt");
    h.key(Modifiers::NONE, egui::Key::Escape);
    h.record("the file brought to the front");
    // The shortcut sheet is 400 points wide at least, and its margins.
    dialogs(h, 427.0, &["shortcuts"]);

    h.resize_window(vec2(1280.0, HEIGHT));
    assert_eq!(assert_title_bar(h, 1280.0).len(), wide.len(), "all back");
    h.record("wide again");
}
