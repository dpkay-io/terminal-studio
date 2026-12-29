//! One frame, as a slow one, brings the key that answers a picker or a box
//! and what is typed for what comes next.

use egui::{Key, Modifiers, PointerButton};

use super::typing_ahead::{text, two_terminals};
use super::windows::two_windows;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("typed_after_a_command_was_picked", after_a_command),
            ("typed_after_the_slash_of_a_search", after_a_slash),
            ("typed_after_a_new_name", after_a_new_name),
            ("typed_as_the_window_was_minimized", as_it_was_minimized),
        ],
    )
}

const ENTER: (Modifiers, Key) = (Modifiers::NONE, Key::Enter);
const SLASH: (Modifiers, Key) = (Modifiers::NONE, Key::Slash);

fn after_a_command(h: &mut Harness) {
    h.start_in_alpha();
    h.typed(1);
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("new terminal");
    h.send_keys(&[ENTER]);
    text(h, "ls");
    h.frame();
    h.settle("a second tab", |p| p.sessions.len() == 2);
    h.record("typed into the new one");
    assert_eq!(h.typed(2), b"ls");
    assert_eq!(h.typed(1), b"");
}

fn after_a_slash(h: &mut Harness) {
    two_terminals(h);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    h.send_keys(&[SLASH]);
    text(h, "zs");
    h.frame();
    h.record("looked for");
    assert!(h.probe().shows("zs"), "lost");
}

fn after_a_new_name(h: &mut Harness) {
    two_terminals(h);
    let current = h.probe().panes[1].label.clone();
    let row = h.in_list(&current);
    h.click(row, PointerButton::Secondary);
    h.click_text("Rename");
    h.type_text("mine");
    h.send_keys(&[ENTER]);
    text(h, "ls");
    h.frame();
    h.record("renamed, and typed into it");
    assert_eq!(h.typed(2), b"ls");
}

/// egui goes on with a minimized window while another one is on screen.
fn as_it_was_minimized(h: &mut Harness) {
    two_windows(h);
    h.typed(2);
    h.focus_window(1);
    h.typed(1);
    text(h, "a");
    h.send_shortcut(AppAction::ToggleLeftSidebar);
    text(h, "b");
    h.minimize_now(true);
    for _ in 0..4 {
        h.frame();
    }
    h.minimize_now(false);
    h.frame();
    h.record("back, with all of it typed");
    assert_eq!(h.typed(1), b"ab");
    assert_eq!(h.typed(2), b"");
}
