//! Menus worked without the mouse: Shift+Tab or Tab from a filter box to the
//! button, Enter or Space to open its menu, Tab to an entry and Enter to
//! pick it. The entries of egui's own menus show no focus ring
//! (docs/restructure/bugs.md), so what was picked says which one it was.

use egui::{Key, Modifiers};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(Area::Menus, &[("menus_by_keyboard", by_keyboard)])
}

/// Puts the keyboard in the session list's filter box, then Tabs `to` places
/// on from it, or back when `to` is negative.
fn focus_from_the_filter(h: &mut Harness, to: i32) {
    h.click_text("Filter sessions\u{2026}");
    let held = if to < 0 {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    tabs(h, held, to.unsigned_abs());
}

fn tabs(h: &mut Harness, held: Modifiers, times: u32) {
    for _ in 0..times {
        h.key(held, Key::Tab);
    }
}

fn press(h: &mut Harness, key: Key) {
    h.key(Modifiers::NONE, key);
}

/// Whether an entry of the menu of new tabs is on screen.
fn new_menu(h: &mut Harness) -> bool {
    h.probe().shows("New File")
}

/// How often the session list says `name`.
fn listed(h: &mut Harness, name: &str) -> usize {
    let found = h.texts(name);
    let rows = found.iter().filter(|r| r.max.x < 180.0 && r.max.y < 500.0);
    rows.count()
}

fn by_keyboard(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    // A name of its own, which no card or heading says too.
    let name = h.name_of(1);
    h.rename_tab(&name, "cherry");

    // "+ New" is two back from the filter while there is one tab.
    focus_from_the_filter(h, -2);
    press(h, Key::Enter);
    assert!(new_menu(h));
    h.record("the menu of new tabs, opened by keyboard");
    press(h, Key::Escape);
    assert!(!new_menu(h), "Escape closes it");
    assert_eq!(h.probe().sessions.len(), 1);

    focus_from_the_filter(h, -2);
    press(h, Key::Space);
    tabs(h, Modifiers::NONE, 2);
    press(h, Key::Enter);
    h.settle("the second shell of the menu", |p| p.sessions.len() == 2);
    assert!(!new_menu(h));
    let p = h.probe();
    assert_ne!(
        p.sessions[1].shell, p.sessions[0].shell,
        "not the usual one"
    );
    h.record("a shell picked by keyboard");

    // The sorts' button is now one back, past nothing else.
    let unsorted = listed(h, "alpha");
    focus_from_the_filter(h, -1);
    press(h, Key::Enter);
    h.record("the menu of sorts, opened by keyboard");
    // Auto, Time, Name, Workspace.
    tabs(h, Modifiers::NONE, 4);
    press(h, Key::Enter);
    assert_eq!(listed(h, "alpha"), unsorted + 1, "a heading for them");
    h.record("sorted by workspace");

    // The workspaces' drop-down is one on from the filter box.
    focus_from_the_filter(h, 1);
    press(h, Key::Space);
    h.record("the filter of workspaces, opened by keyboard");
    // All, alpha, beta.
    tabs(h, Modifiers::NONE, 3);
    press(h, Key::Enter);
    assert_eq!(listed(h, "cherry"), 0, "beta has no tab");
    // Unlike a click, a pick by keyboard leaves the list open
    // (docs/restructure/bugs.md).
    assert_eq!(h.texts("Other").len(), 1, "still open");
    h.record("filtered by keyboard");
    press(h, Key::Escape);
    assert!(h.texts("Other").is_empty(), "until Escape");
}
