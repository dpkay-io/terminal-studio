//! States of the right panel and the session list that last a moment or take
//! many files to reach.

use super::NO_FOLDER;
use std::time::Duration;

use egui::{Key, Modifiers, PointerButton, Pos2};
use serde_json::{json, Value};

use super::git_steps::{open_diff, open_git};
use super::panel_more::{names_in, tab_shows};
use super::saving_more::OPEN_IN_PANE;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::app::ui::note_preview::NOTES_PLACEHOLDER;
use crate::shortcuts::AppAction;
use crate::theme::ThemeId;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Files,
        &[
            (
                "a_markdown_tab_chosen_and_left_without_a_folder",
                markdown_tab,
            ),
            ("a_markdown_file_named_in_a_further_window", named_elsewhere),
            ("a_file_search_still_running", still_searching),
            (
                "diffs_of_a_new_and_a_deleted_file_in_another_theme",
                diffs_recoloured,
            ),
            ("a_search_everywhere_emptied", search_emptied),
            (
                "a_search_everywhere_with_the_list_hidden",
                search_without_list,
            ),
            ("more_markdown_files_than_are_kept", many_markdown_files),
            ("restored_terminals_with_no_folder", restored_without_folder),
            ("a_saved_terminal_in_two_tabs", saved_in_two_tabs),
            (
                "a_folder_change_while_a_terminal_reports_none",
                change_beside_none,
            ),
            ("a_note_typed_beside_its_pane", note_beside_its_pane),
            ("a_folder_double_clicked_seen_at_once", folder_at_once),
            ("a_found_markdown_file_dragged", found_file_dragged),
        ],
    )
}

fn markdown_tab(h: &mut Harness) {
    h.start_in_alpha();
    names_in(h, 1, "alpha", "first.md");
    tab_shows(h, "first.md");
    h.click_text("Directory");
    assert!(!h.probe().shows("Inside"));
    h.click_text("first.md");
    h.settle("the file again", |p| p.shows("Inside"));
    h.record("its tab clicked");

    h.shell_prints(1, NO_FOLDER);
    assert!(h.probe().shows("Inside"), "still in front");
    h.record("the terminal in no folder");
}

/// A Markdown file a program names in a further window gets its tab there,
/// and none in the main window.
fn named_elsewhere(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    names_in(h, 2, "beta", "there.md");
    h.settle("its tab", |p| p.shows("Inside"));
    assert!(
        !h.probe().right_tab.contains("there.md"),
        "not the main one's"
    );
    h.record("named in the further window: its tab is there");
    std::fs::remove_file(h.work().join("beta/there.md")).expect("it is there");
    h.settle("forgotten", |p| p.panes.len() == 2);
    h.record("deleted");
    // Nor does the main window save a tab of it.
    h.focus_window(1);
    h.quit();
    let saved = h.data_file_text("session.json").expect("saved");
    assert!(!saved.contains("there.md"), "{saved}");
}

fn still_searching(h: &mut Harness) {
    h.write_file("alpha/kept.txt", "");
    h.start_in_alpha();
    h.click_text("Search files\u{2026}");
    h.type_now('k');
    h.advance(Duration::from_millis(250));
    assert!(h.now().shows("Searching\u{2026}"));
    h.record_frame("still searching");
    h.settle("found", |p| !p.shows("Searching\u{2026}"));
}

fn diffs_recoloured(h: &mut Harness) {
    h.repository("alpha", &[("gone.rs", "fn gone() {}\n")]);
    std::fs::remove_file(h.work().join("alpha/gone.rs")).expect("it is there");
    h.write_file("alpha/new.rs", "fn new() {}\n");
    open_git(h);
    open_diff(h, "new.rs");
    h.settle("the new one", |p| p.shows("new"));
    open_diff(h, "gone.rs");
    h.settle("both", |p| p.panes.len() == 3);
    h.record("in the first theme");
    h.press_shortcut(AppAction::OpenSettings);
    h.click_text(ThemeId::ALL[1].name());
    h.key(Modifiers::NONE, Key::Escape);
    h.record("the deleted file in another");
    open_diff(h, "new.rs");
    h.record("the new file in another");
}

const BOX: &str = "Search in all sessions\u{2026}";

fn search_emptied(h: &mut Harness) {
    h.start_showing("the needle is here\r\n");
    h.press_shortcut(AppAction::SearchAllSessions);
    h.click_text(BOX);
    h.type_text("needle");
    h.settle("the match", |p| p.shows("1 match"));
    for _ in "needle".chars() {
        h.key(Modifiers::NONE, Key::Backspace);
    }
    h.settle("no match", |p| p.shows(BOX) && !p.shows("1 match"));
    h.record("nothing searched for");
}

/// The title bar's button that hides the list.
const LIST_BUTTON: egui::Pos2 = if cfg!(target_os = "macos") {
    egui::pos2(86.0, 13.0)
} else {
    egui::pos2(22.0, 13.0)
};

/// Escape closes the search also when the list it was in is hidden.
fn search_without_list(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SearchAllSessions);
    assert!(h.dialog_open("search everywhere"));
    // By the title bar's button: the box has the keyboard.
    h.click(LIST_BUTTON, egui::PointerButton::Primary);
    assert!(!h.probe().left_panel);
    h.key(Modifiers::NONE, Key::Escape);
    assert!(!h.dialog_open("search everywhere"));
    h.record("closed with the list hidden");
}

/// How many Markdown files are kept read, and how many the app remembers
/// having opened by itself before it starts over.
const KEPT_READ: usize = 64;
const REMEMBERED: usize = 256;

fn many_markdown_files(h: &mut Harness) {
    h.start_in_alpha();
    let name = |i: usize| format!("n{i:03}.md");
    // One that is opened by itself, and then deleted: its tab goes, but it is
    // remembered as opened.
    let first = "first.md";
    names_in(h, 1, "alpha", first);
    tab_shows(h, first);
    let path = h.work().join("alpha").join(first);
    std::fs::remove_file(&path).expect("it is there");
    h.settle("its tab gone", |p| p.right_tab == "Directory");
    // The only picture: which of the files are still kept further down is
    // not the same from run to run.
    h.record("opened, deleted, its tab gone");

    // One at a time: it opens one for each change of the screen.
    for i in 0..=REMEMBERED {
        names_in(h, 1, "alpha", &name(i));
        let kept = h.probe().markdown_files.len();
        assert!(kept <= KEPT_READ, "{kept}");
    }
    assert_eq!(h.probe().markdown_files.len(), KEPT_READ);
    // So many since that it has forgotten: written and named again, it opens.
    names_in(h, 1, "alpha", first);
    tab_shows(h, first);
}

/// A tab of `session.json` that shows the terminal of its list's `session`.
fn terminal(session: usize) -> Value {
    json!({ "content": { "Terminal": { "session_index": session } } })
}

fn restored_without_folder(h: &mut Harness) {
    h.workspace("alpha");
    let saved = json!({
        "sessions": [
            { "cwd": "", "title": "one", "title_pinned": true },
            { "cwd": "", "title": "two", "title_pinned": true },
        ],
        "panes": [terminal(0), terminal(1)],
        "active_pane_index": 0,
        "group_layout": {
            "groups": [
                { "id": 1, "pane_indices": [0], "active_pane_index": 0 },
                { "id": 2, "pane_indices": [1], "active_pane_index": 1 },
            ],
            "layout": { "Split": { "split_id": 1, "dir": "Horizontal", "ratio": 0.5,
                "a": { "Leaf": { "group_id": 1 } },
                "b": { "Leaf": { "group_id": 2 } } } },
            "focused_group_id": 1,
            "next_group_id": 3,
            "next_split_id": 2,
        },
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("both terminals", |p| {
        p.sessions.len() == 2 && p.shows("two")
    });
    assert_eq!(h.probe().splits.len(), 2);
    h.record("two splits, each started where the shell starts");
}

/// A file edited by hand can name one terminal in two tabs; the app never
/// saves that. The second is left out.
fn saved_in_two_tabs(h: &mut Harness) {
    let folder = h.workspace("alpha");
    let saved = json!({
        "sessions": [{ "cwd": folder, "title": "one", "title_pinned": true }],
        "panes": [terminal(0), terminal(0)],
        "active_pane_index": 0,
    });
    h.data_file("session.json", &saved.to_string());
    h.start();
    h.settle("its terminal", |p| p.sessions.len() == 1);
    assert_eq!(h.probe().panes.len(), 1);
    h.record("one tab for it");
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::W);
    let p = h.probe();
    assert_eq!((p.sessions.len(), p.panes.len()), (0, 0));
}

fn change_beside_none(h: &mut Harness) {
    let other = h.work().join("elsewhere");
    std::fs::create_dir_all(&other).expect("a folder");
    h.start_in_alpha();
    h.shell_prints(1, NO_FOLDER);
    h.open_terminal();
    h.change_folder(2, &other);
    let p = h.probe();
    assert!(p.session(1).expect("there").cwd.is_empty());
    assert!(p.shows("(empty directory)"));
    h.record("the new folder shown");
}

/// What is typed into the side panel's notes is in their pane in the same
/// frame: it is taken in before the panes are drawn.
fn note_beside_its_pane(h: &mut Harness) {
    h.start_in_alpha();
    let pane = h.in_panel(OPEN_IN_PANE);
    h.click(pane, PointerButton::Primary);
    h.settle("a notes pane", |p| p.panes.len() == 2);
    let notes = h.in_panel_starting(&NOTES_PLACEHOLDER[..9]);
    h.click(notes, PointerButton::Primary);
    h.probe();
    let key = h.press_char('x').expect("a key");
    h.record_frame("the frame that took the letter");
    h.release(key);
}

/// A terminal asked for in the files is added after the panes are drawn, so
/// the frame of the second click shows none yet.
fn folder_at_once(h: &mut Harness) {
    h.write_file("alpha/src/main.txt", "main\n");
    h.start_in_alpha();
    let folder = h.in_panel("\u{25b6} src");
    h.click(folder, PointerButton::Primary);
    h.button(PointerButton::Primary, true);
    h.send_button(PointerButton::Primary, false);
    h.record_frame("the frame of the second click");
    h.settle("a terminal there", |p| p.sessions.len() == 2);
    h.record("the terminal there");
}

/// A file the search found can be dragged to a pane, and has the menu the
/// tree's files have.
fn found_file_dragged(h: &mut Harness) {
    h.write_file("alpha/plan.md", "# a plan\n");
    h.start_in_alpha();
    h.click_text("Search files\u{2026}");
    h.type_text("plan");
    h.settle("found", |p| p.shows("\u{1f4dd} plan.md"));
    let found = h.in_panel("\u{1f4dd} plan.md");
    h.click(found, PointerButton::Secondary);
    h.record("the menu of a found file");
    h.key(Modifiers::NONE, Key::Escape);
    let found = h.in_panel("\u{1f4dd} plan.md");
    h.drag(found, Pos2::new(500.0, 400.0));
    h.settle("it in an editor", |p| p.panes.len() == 2);
    h.record("dragged onto the terminal");
}
