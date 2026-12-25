//! Text in characters of several bytes where the app cuts or searches text.

use egui::PointerButton;

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Terminal,
        &[
            ("a_title_with_an_arrow", a_title_with_an_arrow),
            ("finding_japanese_in_a_terminal", finding_in_a_terminal),
            ("finding_accents_in_a_file", finding_in_a_file),
            ("a_closed_session_far_down", a_closed_session_far_down),
        ],
    )
}

/// Not the start of a Windows path, though it begins with one letter.
fn a_title_with_an_arrow(h: &mut Harness) {
    h.start_in_alpha();
    for title in ["a \u{2192} b", "x\u{65e5}\u{672c}"] {
        h.shell_prints(1, format!("\x1b]0;{title}\x07").as_bytes());
        h.settle("the title in the list", |p| p.shows(title));
    }
    h.record("a letter and Japanese as the title");
    h.restart();
    assert!(!h.probe().panes.is_empty());
}

fn finding_in_a_terminal(h: &mut Harness) {
    h.start_in_alpha();
    h.show(1, "\u{65e5}\u{672c} and \u{65e5}\u{672c}\r\nts$ ");
    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("\u{65e5}");
    assert_eq!(h.texts("1/2").len(), 1);
    h.record("both found");
}

fn finding_in_a_file(h: &mut Harness) {
    h.write_file("alpha/menu.txt", "\u{e9}t\u{e9} au caf\u{e9}\n");
    h.start_in_alpha();
    let entry = h.in_panel("\u{2261} menu.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.panes.len() == 2);
    h.press_shortcut(AppAction::SearchTerminal);
    h.type_text("\u{e9}");
    assert_eq!(h.texts("1/3").len(), 1);
    h.record("all three found");
}

fn a_closed_session_far_down(h: &mut Harness) {
    let name = "\u{30c6}".repeat(18);
    h.workspace(&name);
    h.setting("default_workspace_id", 1);
    h.start();
    h.show(1, "something to keep\r\n");
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("a second terminal", |p| p.panes.len() == 2);
    h.show(2, "something to keep\r\n");
    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("it closed", |p| p.panes.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    let end = format!("...{}", "\u{30c6}".repeat(15));
    h.settle("the end of its folder", |p| p.shows(&end));
    h.record("its folder's path cut at a character");
}
