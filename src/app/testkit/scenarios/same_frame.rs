//! Two things done before one frame, as after a slow one: a tab closed in the
//! frame that types in it, saves it, chooses in it or goes to it.

use egui::{Event, Key, Modifiers, PointerButton};

use super::git_steps::{open_git, stopped_merge, DOUBLE_CLICK, PROBLEM_FILE};
use super::saving_more::{click_into_note_pane, NEW_FILE, SAVED_AFTER};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Tabs,
        &[
            ("a_file_typed_into_as_its_tab_closes", typed_into_a_file),
            (
                "a_new_file_pasted_into_as_its_tab_closes",
                pasted_into_a_new_file,
            ),
            ("a_note_typed_into_as_its_pane_closes", typed_into_a_note),
            ("a_save_asked_as_its_tab_closes", saved_as_it_closes),
            ("a_conflict_settled_as_its_tab_closes", settled_as_it_closes),
            (
                "a_conflict_clicked_as_the_last_tab_closes",
                clicked_as_the_last_closes,
            ),
            (
                "a_change_clicked_as_the_last_tab_closes",
                change_clicked_as_the_last_closes,
            ),
            (
                "a_numbered_tab_asked_for_as_it_closes",
                numbered_as_it_closes,
            ),
            (
                "a_tab_picked_as_another_window_closes_it",
                picked_as_it_closes,
            ),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
/// Closes the focused tab in the frame that brings whatever was sent.
fn close_at_once(h: &mut Harness) {
    h.keys_at_once(&[(CHORD, Key::W)]);
}

/// A click whose press and release are left for the next frame.
fn click_unseen(h: &mut Harness, at: egui::Pos2) {
    h.move_to(at);
    h.send_button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
}

/// Alpha with `name`, holding "kept", in an editor that has the keyboard.
fn editing(h: &mut Harness, name: &str) {
    h.write_file(&format!("alpha/{name}"), "kept\n");
    h.start_in_alpha();
    let entry = h.in_panel(&format!("\u{2261} {name}"));
    h.click(entry, PointerButton::Primary);
    h.settle("the file", |p| p.shows("kept"));
    let line = h.find_text("kept").right_center();
    h.click(line, PointerButton::Primary);
}

fn on_disk(h: &Harness, name: &str) -> String {
    std::fs::read_to_string(h.work().join("alpha").join(name)).expect("it is there")
}

/// Loses work: see docs/restructure/bugs.md.
fn typed_into_a_file(h: &mut Harness) {
    editing(h, "story.txt");
    h.send(Event::Text("LOST WORK".into()));
    close_at_once(h);
    let p = h.probe();
    assert_eq!(p.panes.len(), 1, "closed");
    assert!(p.dialogs.is_empty(), "without asking: {:?}", p.dialogs);
    assert_eq!(on_disk(h, "story.txt"), "kept\n");
    h.record("the typed text is gone");
}

/// Loses work: see docs/restructure/bugs.md. With a frame in between, the
/// close asks.
fn pasted_into_a_new_file(h: &mut Harness) {
    h.start_in_alpha();
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.send(Event::Paste("LOST WORK".into()));
    close_at_once(h);
    let p = h.probe();
    assert_eq!(p.panes.len(), 1, "closed");
    assert!(p.dialogs.is_empty(), "without asking: {:?}", p.dialogs);
    h.record("the pasted text is gone");

    h.key(NEW_FILE, Key::N);
    h.settle("another", |p| p.panes.len() == 2);
    h.send(Event::Paste("asked about".into()));
    h.frame();
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 2);
    assert!(!h.probe().dialogs.is_empty());
    h.record("a frame later the close asks");
}

/// Loses work: see docs/restructure/bugs.md.
fn typed_into_a_note(h: &mut Harness) {
    h.data_file("notes/alpha.md", "from before");
    h.start_in_alpha();
    click_into_note_pane(h);
    h.send(Event::Text(" LOST WORK".into()));
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed");
    h.advance(SAVED_AFTER);
    h.probe();
    let kept = h.data_file_text("notes/alpha.md");
    assert_eq!(kept.as_deref(), Some("from before"));
    h.record("the typed text never reaches the note");
}

/// The save finds its pane gone. Nothing had been changed, so nothing is lost.
fn saved_as_it_closes(h: &mut Harness) {
    editing(h, "story.txt");
    h.write_file("alpha/story.txt", "kept\n");
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(on_disk(h, "story.txt"), "kept\n");
    h.record("closed, the file as it was");

    // The same for a new file, which would ask where to go.
    h.key(NEW_FILE, Key::N);
    h.settle("a new file", |p| p.panes.len() == 2);
    h.asked();
    h.keys_at_once(&[(Modifiers::COMMAND, Key::S), (CHORD, Key::W)]);
    h.probe();
    h.record("a new file saved and closed at once");
}

/// Loses work: see docs/restructure/bugs.md.
fn settled_as_it_closes(h: &mut Harness) {
    stopped_merge(h);
    let file = h.work().join("alpha").join(PROBLEM_FILE);
    let conflicted = std::fs::read(&file).expect("there");
    let listed = h.in_panel(PROBLEM_FILE);
    h.click(listed, PointerButton::Primary);
    h.settle("the resolver", |p| p.shows("resolved"));
    let take = h.texts("Ours")[0].center();
    click_unseen(h, take);
    close_at_once(h);
    assert_eq!(h.probe().panes.len(), 1, "closed");
    assert_eq!(std::fs::read(&file).expect("there"), conflicted);
    h.record("the choice was not written");
}

/// The click opens a conflict in no repository: the tab whose it was is gone.
fn clicked_as_the_last_closes(h: &mut Harness) {
    stopped_merge(h);
    let listed = h.in_panel(PROBLEM_FILE);
    click_unseen(h, listed);
    close_at_once(h);
    let p = h.probe();
    assert!(p.panes.is_empty(), "nothing opened: {:?}", p.panes);
    h.record("the last tab closed, no resolver");
}

/// A diff opens only once a second click can no longer come; by then the last
/// tab has closed, and there is no repository to open it from.
fn change_clicked_as_the_last_closes(h: &mut Harness) {
    h.repository("alpha", &[("story.txt", "once\n")]);
    h.write_file("alpha/story.txt", "twice\n");
    open_git(h);
    let listed = h.in_panel("story.txt");
    click_unseen(h, listed);
    close_at_once(h);
    h.advance(DOUBLE_CLICK);
    let p = h.probe();
    assert!(p.panes.is_empty(), "nothing opened: {:?}", p.panes);
    h.record("the last tab closed, no diff");
}

/// The tab asked for is gone by the time it is activated: for that frame the
/// focus names it.
fn numbered_as_it_closes(h: &mut Harness) {
    h.start_in_alpha();
    h.key(CHORD, Key::N);
    h.settle("two tabs", |p| p.sessions.len() == 2);
    h.press_shortcut(AppAction::SwitchToTab1);
    let p = h.probe();
    assert_eq!(p.focused_pane, Some(p.panes[0].id));
    h.shortcuts_at_once(&[AppAction::SwitchToTab1, AppAction::CloseCurrentPane]);
    h.settle("one tab", |p| p.sessions.len() == 1);
    h.type_text("on");
    assert_eq!(h.typed(2), b"on", "the focus is back on the tab left");
    h.record("the first tab closed");
}

/// Gamma's window shows the main window's tab (its own shell ended), and
/// closes it in the frame in which beta's switcher picks it: see
/// docs/restructure/bugs.md.
fn picked_as_it_closes(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let mine = h.name_of(1);
    h.rename_tab(&mine, "mine");
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    h.card_menu("gamma", "Open in new window");
    h.settle("a window for gamma", |p| p.extra_windows.len() == 2);
    h.focus_window(3);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.shell_exits(2);
    h.settle("its tab gone", |p| p.sessions.len() == 1);
    h.focus_window(2);
    h.press_shortcut(AppAction::OpenQuickSwitcher);
    let entry = h.in_dialog("mine");
    click_unseen(h, entry);
    h.press_in_window(3, CHORD, Key::W);
    h.frame();
    h.settle("a new terminal", |p| p.sessions.iter().any(|s| s.id == 3));
    h.record("gone to a tab just closed: the main window starts another");
}
