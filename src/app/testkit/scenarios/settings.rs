//! The settings: how the panel opens and closes, and what every one of its
//! controls saves and changes. The themes are on their own.

use std::time::Duration;

use egui::{Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2};
use serde_json::{json, Value};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;
use crate::sys_monitor::SystemStats;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Settings,
        &[
            ("opening_and_closing_settings", opening_and_closing),
            ("settings_of_the_session", of_the_session),
            ("settings_of_the_window", of_the_window),
            ("settings_of_the_terminal", of_the_terminal),
            ("hidden_drop_downs_of_settings", the_drop_downs),
            ("settings_by_keyboard", by_keyboard),
        ],
    )
}

/// A point outside the settings and the shortcut sheet.
const OUTSIDE: Pos2 = Pos2::new(40.0, 700.0);
/// How far apart the middles of two texts of one line may be.
const SAME_LINE: f32 = 6.0;
/// The title bar ends here.
const TITLE_BAR: f32 = 28.0;
/// Longer than "Saved" stays.
const SAVED_GOES: Duration = Duration::from_secs(3);

pub(super) fn escape(h: &mut Harness) {
    h.key(Modifiers::NONE, Key::Escape);
}

pub(super) fn open(h: &mut Harness, dialog: &str) -> bool {
    h.probe().dialog(dialog)
}

pub(super) fn settings(h: &mut Harness) {
    h.press_shortcut(AppAction::OpenSettings);
    assert!(open(h, "settings"));
}

/// Brings the lower settings into view.
pub(super) fn scroll_to_end(h: &mut Harness) {
    let at = h.find_text("THEME").center();
    h.scroll(at, Vec2::new(0.0, -100.0), MouseWheelUnit::Line);
}

/// What `settings.json` says of `key`; null while nothing was ever saved.
fn saved(h: &mut Harness, key: &str) -> Value {
    let Some(text) = h.data_file_text("settings.json") else {
        return Value::Null;
    };
    let all: Value = serde_json::from_str(&text).expect("JSON");
    all[key].clone()
}

/// Ticks or unticks the box `label`, which saves `key` as `now`.
fn tick(h: &mut Harness, label: &str, key: &str, now: bool) {
    h.click_text(label);
    assert_eq!(saved(h, key), json!(now), "{label}");
}

/// Writes `number` in place of the `shown` one on the line of `label`.
fn set_number(h: &mut Harness, label: &str, shown: &str, number: &str) {
    let line = h.find_text(label).center().y;
    let found = h.texts(shown);
    let beside = found
        .iter()
        .find(|r| (r.center().y - line).abs() < SAME_LINE);
    let value = beside.expect("a number beside the label").center();
    h.click(value, PointerButton::Primary);
    // As one piece: digit by digit the box would hold the first to its range.
    h.send(egui::Event::Text(number.to_owned()));
    h.key(Modifiers::NONE, Key::Enter);
}

fn opening_and_closing(h: &mut Harness) {
    h.start_in_alpha();
    settings(h);
    h.record("the settings, by key");
    escape(h);
    assert!(!open(h, "settings"));
    assert!(h.typed(1).is_empty(), "the shell did not get the Escape");

    let gear = h.texts("\u{2699}");
    let gear = gear.iter().find(|r| r.max.y < TITLE_BAR);
    let gear = gear.expect("the button in the title bar").center();
    h.click(gear, PointerButton::Primary);
    assert!(open(h, "settings"), "its button");
    let cross = h.in_dialog("\u{d7}");
    h.click(cross, PointerButton::Primary);
    assert!(!open(h, "settings"));
    h.record("closed by its cross");

    settings(h);
    h.click(OUTSIDE, PointerButton::Primary);
    assert!(!open(h, "settings"), "a click outside");
    settings(h);
    h.press_shortcut(AppAction::OpenSettings);
    assert!(!open(h, "settings"), "the chord again");
    assert_eq!(h.data_file_text("settings.json").map(|_| ()), Some(()));
    assert_eq!(saved(h, "theme_id"), Value::Null, "nothing was changed");
}

/// What is kept between runs.
fn of_the_session(h: &mut Harness) {
    h.start_in_alpha();
    h.open_terminal();
    h.show(2, "said before\r\n");
    settings(h);
    tick(
        h,
        "Save terminal output on exit",
        "save_scrollback_on_exit",
        false,
    );
    h.record("a box unticked, and saved");
    h.advance(SAVED_GOES);
    assert!(!h.probe().shows("Saved"));
    escape(h);
    h.restart();
    h.settle("both tabs again", |p| p.panes.len() == 2);
    assert!(!h.probe().shows("said before"), "but not what they said");

    settings(h);
    set_number(h, "Max closed sessions to remember:", "50", "1");
    assert_eq!(saved(h, "max_closed_sessions"), json!(5), "five at least");
    tick(
        h,
        "Remember closed sessions",
        "save_scrollback_on_close",
        false,
    );
    h.record("unticked");
    escape(h);
    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("it closed", |p| p.panes.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    assert!(h.probe().shows("No recently closed sessions"));
    escape(h);

    settings(h);
    tick(
        h,
        "Restore last session on launch",
        "restore_last_session",
        false,
    );
    escape(h);
    h.restart();
    h.settle("a fresh start", |p| p.panes.len() == 1);
    settings(h);
    h.record("the boxes as left");
    tick(
        h,
        "Restore last session on launch",
        "restore_last_session",
        true,
    );
}

/// What the window shows.
fn of_the_window(h: &mut Harness) {
    h.start_in_alpha();
    settings(h);
    tick(h, "Show tabs above each split", "show_tab_bar", true);
    escape(h);
    h.record("a row of tabs above the split");

    settings(h);
    tick(
        h,
        "Show workspace color on the title bar",
        "workspace_color_on_titlebar",
        false,
    );
    escape(h);
    h.record("a title bar without the workspace's colour");

    settings(h);
    set_number(h, "Session list rows that stay in place:", "7", "2");
    assert_eq!(saved(h, "nav_stable_rows"), json!(2));
    set_number(h, "Workspace list rows that stay in place:", "5", "1");
    assert_eq!(saved(h, "workspace_stable_rows"), json!(1));

    tick(
        h,
        "Show system monitor in titlebar",
        "show_sys_monitor",
        true,
    );
    escape(h);
    h.system_stats(SystemStats {
        cpu_percent: 42.0,
        ram_percent: 63.0,
        net_rx_per_sec: 2_500_000,
        net_tx_per_sec: 900,
    });
    h.record("the system's load in the title bar");
    settings(h);
    tick(
        h,
        "Show system monitor in titlebar",
        "show_sys_monitor",
        false,
    );
    escape(h);
    h.record("and gone again");
}

/// What every terminal does.
fn of_the_terminal(h: &mut Harness) {
    h.start_in_alpha();
    let lines: String = (1..=100).map(|n| format!("line {n}\r\n")).collect();
    h.show(1, &format!("{lines}ts$ "));
    let columns = h.probe().sessions[0].size.0;

    settings(h);
    scroll_to_end(h);
    h.record("the settings of the terminal");
    set_number(h, "Font size:", "14.0", "20");
    assert_eq!(saved(h, "font_size"), json!(20.0));
    set_number(h, "Scrollback lines:", "100000", "5000");
    assert_eq!(saved(h, "scrollback_lines"), json!(5000));
    h.click_text("Underline");
    assert_eq!(saved(h, "cursor_style"), json!("Underline"));
    set_number(h, "Lines per scroll tick:", "3", "7");
    assert_eq!(saved(h, "scroll_lines"), json!(7));
    escape(h);
    assert!(h.probe().sessions[0].size.0 < columns, "bigger letters");
    h.record("a larger font and an underline cursor");

    let at = Pos2::new(600.0, 400.0);
    h.scroll(at, Vec2::new(0.0, 1.0), MouseWheelUnit::Line);
    assert_eq!(h.probe().sessions[0].scrolled_back, 7);
    h.shell_prints(1, b"more\r\nts$ ");
    assert!(h.probe().sessions[0].scrolled_back > 0, "it stays put");

    settings(h);
    scroll_to_end(h);
    h.click_text("Beam");
    assert_eq!(saved(h, "cursor_style"), json!("Beam"));
    tick(h, "Cursor blink", "cursor_blink", false);
    tick(
        h,
        "Scroll to bottom on new output",
        "scroll_on_output",
        true,
    );
    h.click_text("Block");
    h.click_text("Beam");
    escape(h);
    // Nothing reads "Scroll to bottom on new output": the view stays where it
    // is. See docs/restructure/bugs.md.
    h.shell_prints(1, b"and more\r\nts$ ");
    assert!(h.probe().sessions[0].scrolled_back > 0, "it does nothing");
    h.record("a beam cursor, still scrolled back");
}

/// The lists of the two drop-downs open under the settings, so a click can't
/// reach them: see docs/restructure/bugs.md. The keyboard can, unseen.
fn the_drop_downs(h: &mut Harness) {
    h.start_in_alpha();
    settings(h);
    scroll_to_end(h);
    h.click_text("Auto-detect");
    h.record("the list of shells, behind the settings");
    let first = h.texts("Auto-detect")[0].center();
    h.click(first + Vec2::new(0.0, 21.0), PointerButton::Primary);
    assert_eq!(saved(h, "default_shell"), Value::Null, "nothing picked");
    assert_eq!(h.texts("Auto-detect").len(), 1, "the list closed");

    h.click_text("Auto-detect");
    back_tab(h, 4);
    h.key(Modifiers::NONE, Key::Space);
    let shell = saved(h, "default_shell");
    assert!(shell.is_string() && shell != "Auto", "{shell}");
    h.record("the last shell of the list, picked by keyboard");

    h.click_text("Warn");
    h.record("the list of log levels, behind the settings");
    let first = h.texts("Off \u{2014} No logging")[0].center();
    h.click(first, PointerButton::Primary);
    assert_eq!(saved(h, "log_level"), json!("Warn"), "nothing picked");
    h.click_text("Open log folder");
    let asked = h.asked();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].ends_with("logs"), "{asked:?}");
}

/// Shift+Tab `times` times: from nothing focused it starts at the end of what
/// is drawn last, which is the dialog in front.
fn back_tab(h: &mut Harness, times: usize) {
    for _ in 0..times {
        h.key(Modifiers::SHIFT, Key::Tab);
    }
}

fn by_keyboard(h: &mut Harness) {
    h.start_in_alpha();
    settings(h);
    scroll_to_end(h);
    back_tab(h, 1);
    h.record("the keyboard on the last button");
    h.key(Modifiers::NONE, Key::Space);
    assert_eq!(h.asked(), ["updater: check for updates"]);
    back_tab(h, 1);
    h.key(Modifiers::NONE, Key::Space);
    let asked = h.asked();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[1].ends_with("logs"), "{asked:?}");
    assert!(h.typed(1).is_empty());
    escape(h);
    assert!(!open(h, "settings"));

    // Tab goes through the window behind the panel first: see
    // docs/restructure/bugs.md.
    settings(h);
    for _ in 0..2 {
        h.key(Modifiers::NONE, Key::Tab);
    }
    h.key(Modifiers::NONE, Key::Space);
    h.record("Space on what Tab reached behind the settings");
    assert!(h.typed(1).is_empty());
}
