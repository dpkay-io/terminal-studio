//! The file finder where there is no workspace to look through, with files
//! that have no extension and names that leave no room for their folder.

use egui::{Key, Modifiers};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Search,
        &[
            ("finding_files_outside_every_workspace", outside_workspaces),
            (
                "finding_files_of_a_folder_that_went",
                a_folder_that_went,
            ),
        ],
    )
}

fn finder(h: &mut Harness, query: &str) {
    h.press_shortcut(AppAction::OpenFileFinder);
    assert!(h.dialog_open("palette"));
    h.type_text(query);
}

fn outside_workspaces(h: &mut Harness) {
    const LONG: &str = "a_very_long_name_that_fills_the_whole_row_of_the_finder_and_leaves_no_room_at_all_for_where_it_is.txt";
    h.start();
    let work = h.work();
    h.write_file("deep/er/Makefile", "all:\n");
    h.write_file(&format!("deep/er/{LONG}"), "long\n");
    h.change_folder(1, &work);

    finder(h, "Make");
    h.settle("the terminal's folder looked through", |p| {
        p.shows("Makefile")
    });
    h.record("a file without an extension");
    h.enter();
    h.settle("it in an editor", |p| p.panes.len() == 2);

    // The editor in front has the file's folder to look through.
    finder(h, "a_very_long");
    h.settle("the long one", |p| {
        p.shows("a_very_long_name_that_fills")
    });
    h.record("a name with no room left for its folder");
    h.escape();

    h.press_shortcut(AppAction::OpenFileFinder);
    h.asked();
    h.key(Modifiers::COMMAND, Key::Enter);
    let asked = h.asked();
    assert!(asked.iter().any(|a| a.ends_with("Makefile")), "{asked:?}");
    assert!(!h.dialog_open("palette"));
    h.record("a recent file opened outside the app");

    // Notes under Other have no folder at all.
    h.press_shortcut(AppAction::ToggleRightSidebar);
    h.press_shortcut(AppAction::ToggleRightSidebar);
    let notes = h.in_panel("\u{2b1c}");
    h.click(notes, egui::PointerButton::Primary);
    h.settle("a notes pane", |p| p.panes.len() == 3);
    finder(h, "zzz");
    h.settle("nothing", |p| p.shows("No matching files"));
    h.record("from a tab with no folder, the app's own is looked through");
}

fn a_folder_that_went(h: &mut Harness) {
    h.write_file("alpha/notes.txt", "x\n");
    h.start_in_alpha();
    let alpha = h.work().join("alpha");
    std::fs::remove_dir_all(alpha).expect("removed");
    finder(h, "notes");
    h.settle("nothing", |p| p.shows("No matching files"));
    h.record("the workspace's folder is gone");
}
