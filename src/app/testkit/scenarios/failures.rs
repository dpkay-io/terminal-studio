//! What goes wrong around the app, and what it says then: damaged files, a
//! data folder that can't be written, a folder that is gone, no `git`.

use std::collections::BTreeMap;
use std::time::Duration;

use egui::{Modifiers, PointerButton};
use serde_json::json;

use super::git_steps::open_git;
use crate::app::testkit::shell_link::folder_report;
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Failures,
        &[
            ("damaged_files", damaged_files),
            ("saved_output_outlives_its_list", damaged_lists),
            ("saved_output_that_cannot_be_read", unreadable_output),
            ("a_damaged_list_of_workspaces", damaged_workspaces),
            ("a_data_folder_that_cannot_be_written", read_only_folder),
            ("the_working_folder_deleted", deleted_folder),
            ("no_git", no_git),
            ("no_home_to_keep_data_in", no_data_folder),
        ],
    )
}

/// With no home folder named there is no data folder: nothing is written and
/// the app goes on. Not restarted like that: its first shell would then start
/// in the real home folder of whoever runs this.
fn no_data_folder(h: &mut Harness) {
    h.write_file("alpha/notes.txt", "read me\n");
    h.start_in_alpha_beside(&["beta"]);
    h.show(1, "from before\r\n");
    let files = |h: &Harness| {
        ["session.json", "windows.json", "recent_files.json"].map(|name| h.data_file_text(name))
    };
    h.advance(SAVED_BY_NOW);
    let before = files(h);
    h.lose_data_folder();
    h.open_terminal();
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    // A file opened is not remembered either.
    h.focus_window(1);
    let entry = h.in_panel("\u{2261} notes.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("the file", |p| p.shows("read me"));
    h.advance(SAVED_BY_NOW);
    assert_eq!(files(h), before, "nothing was written");
    h.record("carrying on");
}

/// Longer than every delay before a save.
const SAVED_BY_NOW: Duration = Duration::from_secs(70);

/// Every file of the data folder the app reads as JSON.
const JSON_FILES: [&str; 9] = [
    "closed_sessions/manifest.json",
    "keybindings.json",
    "labels.json",
    "notes/links.json",
    "recent_files.json",
    "session.json",
    "settings.json",
    "windows.json",
    "workspaces.json",
];

fn damaged(name: &str) -> String {
    format!("{{ \"{name}\" was cut off here")
}

/// Longer than the app waits before it tries a failed save again.
const TRIED_AGAIN_AFTER: Duration = Duration::from_secs(6);

/// Part of the notice about files that could not be read, and one about files
/// that can't be written.
const LOST: &str = "Could not read your";
const UNSAVED: &str = "Can't save your";
/// The notice's button.
const DISMISS: &str = "\u{2715}";

/// The damaged files' copies are there, whole.
fn assert_backed_up(h: &Harness) {
    for name in JSON_FILES {
        // The closed terminals' list is kept with their output.
        let copy = match name.strip_prefix("closed_sessions/") {
            Some(list) => format!("closed_sessions.bak/{list}"),
            None => format!("{name}.bak"),
        };
        assert_eq!(h.data_file_text(&copy), Some(damaged(name)), "{copy}");
    }
}

/// With every JSON file damaged the app starts as new and says so, and each
/// file it replaces is kept beside it. No output of earlier terminals is
/// saved here: the app deletes it when session.json is damaged, which is a
/// loss and not to be recorded as behaviour (docs/restructure/bugs.md).
fn damaged_files(h: &mut Harness) {
    for name in JSON_FILES {
        h.data_file(name, &damaged(name));
    }
    // What a session before this one noted, which no damaged file names.
    h.data_file("notes/general.md", "kept beside the damaged files\n");
    h.start();
    let p = h.probe();
    assert_eq!((p.panes.len(), p.sessions.len()), (1, 1));
    assert_eq!(p.workspaces, [""; 0]);
    assert!(p.dialogs.is_empty());
    h.settle("the note", |p| p.shows("kept beside the"));
    h.record("started as new");
    let dismiss = h.find_text(DISMISS).center();
    h.click(dismiss, PointerButton::Primary);
    assert!(!h.probe().shows(LOST));

    // The default chords, the keybindings file being no help.
    h.open_terminal();
    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("closed", |p| p.panes.len() == 1);
    h.quit();
    assert_backed_up(h);
}

/// The output of the terminals open at the last quit, as 0.25 left it.
const SAVED_OUTPUT: [&str; 4] = [
    "1798238991221-1.zst",
    "1798239000005-2.zst",
    "1798238997278-3.zst",
    "1798239000005-4.zst",
];

/// With the lists of open and of closed terminals damaged, the output they
/// name is kept: neither deleted by the next save nor written over by the
/// next closed terminal, which is number 1 again.
fn damaged_lists(h: &mut Harness) {
    h.config_fixture("0.25");
    let whole = h.fixture_json("0.25", "session.json").to_string();
    let cut = &whole[..whole.len() / 2];
    h.data_file("session.json", cut);
    h.data_file("closed_sessions/manifest.json", "{ \"version\": 1, \"next");
    h.data_file("closed_sessions/sb_00001.zst", "of a closed terminal");
    h.start();
    assert_eq!(h.probe().panes.len(), 1, "it starts as new");
    h.focus_window(1);

    h.open_terminal();
    h.shell_prints(2, b"said before it was closed\r\n");
    h.press_shortcut(AppAction::CloseCurrentPane);
    h.settle("closed", |p| p.panes.len() == 1);
    h.press_shortcut(AppAction::ReopenClosedSession);
    assert!(h.dialog_open("closed sessions"));
    h.record("the terminal closed since is listed");
    h.escape();
    h.quit();

    let kept = h.data_file_text("session.json.bak");
    assert_eq!(kept.as_deref(), Some(cut));
    for name in SAVED_OUTPUT {
        let output = h.scrollback_text(&format!("../active_scrollback.bak/{name}"));
        assert_eq!(output, h.fixture_scrollback("0.25", name), "{name}");
    }
    let kept = h.data_file_text("closed_sessions.bak/sb_00001.zst");
    assert_eq!(kept.as_deref(), Some("of a closed terminal"));
    let new = h.scrollback_text("../closed_sessions/sb_00001.zst");
    assert!(new.contains("said before it was closed"), "{new}");
}

/// The output of the tab opened first can't be unpacked: it starts without,
/// the app says so, and the file is kept for whoever can read it.
fn unreadable_output(h: &mut Harness) {
    h.config_fixture("0.25");
    let saved = h.fixture_json("0.25", "session.json");
    let front = saved["active_pane_index"].as_u64().expect("a number");
    let front = usize::try_from(front).expect("small");
    let session = saved["panes"][front]["content"]["Terminal"]["session_index"].as_u64();
    let session = usize::try_from(session.expect("a terminal")).expect("small");
    let name = saved["sessions"][session]["scrollback_file"].as_str();
    let name = name.expect("its output");
    h.data_file(&format!("active_scrollback/{name}"), "half of it");
    h.start();
    h.settle("the notice", |p| p.shows(LOST));
    h.advance(TRIED_AGAIN_AFTER);
    h.settle("where it is", |p| p.shows("active_scrollback.bak"));
    h.record("started without its output");
    h.focus_window(1);
    h.quit();
    let kept = h.data_file_text(&format!("active_scrollback.bak/{name}"));
    assert_eq!(kept.as_deref(), Some("half of it"));
}

/// With the workspaces lost, a new one never gets the number of an old one,
/// whose window and note are still there.
fn damaged_workspaces(h: &mut Harness) {
    h.write_file("alpha/seen.txt", "seen\n");
    h.data_file("workspaces.json", "{ \"workspaces\": [");
    let windows = json!([{ "id": 4, "workspace_id": 1, "inner_size": [800.0, 600.0] }]);
    h.data_file("windows.json", &windows.to_string());
    let old_note = h.write_file("old plans.md", "of the first workspace\n");
    h.data_file("notes/links.json", &json!({ "1": old_note }).to_string());
    h.start();
    h.record("without workspaces, and without their windows");
    h.restart();
    assert!(!h.probe().shows(LOST), "nothing more is lost");

    let new = h.find_text("+ New \u{25be}").center();
    h.click(new, PointerButton::Primary);
    let alpha = h.work().join("alpha");
    h.answer_picker(&[alpha]);
    h.click_text("Open Folder\u{2026}");
    h.settle("the dialog", |p| p.dialog("open folders"));
    h.click_text("Open");
    h.settle("a workspace", |p| p.workspaces == ["alpha"]);
    let p = h.probe();
    assert!(!p.shows("of the first workspace"), "not its note");
    h.restart();
    let p = h.probe();
    assert!(p.extra_windows.is_empty(), "not its window");
    assert!(!p.shows(LOST), "nothing is lost any more");
    let kept = h.data_file_text("windows.json.bak");
    assert_eq!(kept, Some(windows.to_string()));
    h.record("started again");
}

/// Every file of the data folder, with what it holds.
fn data_folder(h: &Harness, names: &[&str]) -> BTreeMap<String, Option<String>> {
    names
        .iter()
        .map(|name| ((*name).to_owned(), h.data_file_text(name)))
        .collect()
}

const KEPT: [&str; 4] = [
    "session.json",
    "settings.json",
    "workspaces.json",
    "notes/alpha.md",
];

/// The app starts from a data folder it can't write, and keeps working. It
/// says so at once.
fn read_only_folder(h: &mut Harness) {
    h.write_file("alpha/seen.txt", "seen\n");
    h.start_in_alpha();
    h.open_terminal();
    let current = h.name_of(2);
    let row = h.last_in_list(&current);
    h.rename_row(row, "kept name");
    h.quit();
    let locked = h.lock_data_folder();
    let before = data_folder(h, &KEPT);

    h.open_again();
    h.settle("both tabs", |p| p.panes.len() == 2);
    assert_eq!(h.front(), "kept name", "it reads what it can't write");
    h.settle("the notice", |p| p.shows(UNSAVED));
    h.record("opened from a folder that can't be written");

    let notes = h.find_text("Notes for this").center();
    h.click(notes, PointerButton::Primary);
    h.type_text("not to be saved");
    h.settle("the warning", |p| p.shows("\u{26a0}"));
    let warning = h.find_text("\u{26a0}").center();
    h.move_to(warning);
    h.settle("why", |p| p.shows("Could not save to the notes file"));
    h.record("the notes say they are not saved");
    h.leave();

    h.press_shortcut(AppAction::OpenSettings);
    let tick = h
        .find_text("Show workspace color on the title bar")
        .center();
    assert!(!h.probe().shows("Saved"), "nothing has been changed yet");
    h.click(tick, PointerButton::Primary);
    let p = h.probe();
    assert!(p.shows("Not saved") && !p.shows("Saved"));
    h.record("a setting that is not saved");
    h.escape();

    let entry = h.in_panel("\u{2261} seen.txt");
    h.double_click(entry);
    // Not by its text: the tree's entry shows that already.
    h.settle("the file", |p| {
        p.panes.iter().any(|pane| pane.kind == "editor")
    });
    h.type_text("and changed ");
    h.key(Modifiers::COMMAND, egui::Key::S);
    let saved = std::fs::read_to_string(h.work().join("alpha/seen.txt"));
    assert_eq!(
        saved.expect("readable"),
        "seen\nand changed ",
        "its own file"
    );
    h.open_terminal();
    h.record("work goes on");

    h.quit();
    assert_eq!(data_folder(h, &KEPT), before, "nothing was written");
    h.open_again();
    h.settle("as before", |p| p.panes.len() == 2);
    assert_eq!(h.front(), "kept name");
    h.open_terminal();
    h.settle("the notice", |p| p.shows(UNSAVED));
    // Nothing is done in the app after this: it tries again by itself.
    drop(locked);
    h.advance(TRIED_AGAIN_AFTER);
    h.settle("saved", |p| !p.shows(UNSAVED));
    let saved = h.data_file_text("session.json").expect("it is there");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("whole");
    assert_eq!(saved["panes"].as_array().map(Vec::len), Some(3));
    h.record("saved once the folder can be written");
}

/// Waits until the tree shows what each system makes of the deletion of the
/// folder that listed `entry`. macOS keeps listing it: the row "The file tree
/// keeps listing the files of a folder that was deleted" of
/// docs/restructure/bugs.md. Elsewhere the folder is listed again, as empty.
fn see_the_deletion(h: &mut Harness, entry: &str) {
    if cfg!(target_os = "macos") {
        h.settle("the app at rest", |_| true);
        assert!(h.probe().shows(entry), "still listed");
    } else {
        h.settle("the tree emptied", |p| {
            !p.shows(entry) && p.shows("(empty directory)")
        });
    }
}

/// The folder a terminal, a workspace and a file are in is deleted, first
/// under the running app, then before it starts.
///
/// No shell runs inside it: Windows removes no folder that is a process's
/// current one. The terminals run in beta, and the second says it is in
/// alpha, as after a `cd`. So beta stays watched, and on macOS the deletion is
/// heard of before anything done in beta after it, which [`see_the_deletion`]
/// needs there.
fn deleted_folder(h: &mut Harness) {
    h.write_file("alpha/plan.txt", "a plan\n");
    h.workspace("alpha");
    h.workspace("beta");
    h.setting("default_workspace_id", 2);
    h.start();
    h.open_terminal();
    let second = h.name_of(2);
    let row = h.last_in_list(&second);
    h.rename_row(row, "in alpha");
    let alpha = h.work().join("alpha");
    let report = folder_report(&alpha.to_string_lossy());
    h.shell_prints(2, report.as_bytes());
    // Another tab and back, or a file opened now is filed under beta and the
    // tree jumps there: the row "A file opened from the tree of a terminal that
    // has `cd`'d into another workspace" of docs/restructure/bugs.md.
    let first = h.name_of(1);
    let row = h.in_list(&first);
    h.click(row, PointerButton::Primary);
    let row = h.in_list("in alpha");
    h.click(row, PointerButton::Primary);
    h.settle("its files", |p| p.shows("\u{2261} plan.txt"));
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("a plan"));
    // The double click also marked a word of the entry: this unmarks it.
    let text = h.find_text("a plan").center();
    h.click(text, PointerButton::Primary);
    h.key(Modifiers::NONE, egui::Key::End);
    assert!(h.probe().shows("\u{2261} plan.txt"), "listed");

    std::fs::remove_dir_all(&alpha).expect("deleted");
    see_the_deletion(h, "\u{2261} plan.txt");
    h.record("its folder deleted under the running app");

    h.type_text("still here ");
    h.key(Modifiers::COMMAND, egui::Key::S);
    h.settle("the save refused", |p| p.shows("! plan.txt"));
    h.record("saving its file fails, and the tab says so");

    let row = h.in_list("in alpha");
    h.click(row, PointerButton::Primary);
    h.open_terminal();
    assert_eq!(h.probe().sessions.len(), 3);
    h.record("a new terminal all the same");

    h.quit();
    h.open_again();
    h.settle("its tabs", |p| p.panes.len() == 4);
    h.record("started again without the folder");
    assert_eq!(h.probe().sessions.len(), 1, "only the shown one runs");
    let waiting = h.in_list("in alpha");
    h.click(waiting, PointerButton::Primary);
    h.settle("its shell", |p| p.sessions.len() == 2);
    // Its terminal starts in the home folder instead, and nothing says why.
    let home = std::fs::canonicalize(h.work().with_file_name("home"));
    let started = h.probe().sessions[1].cwd.clone();
    assert_eq!(std::fs::canonicalize(started).ok(), home.ok());
    h.record("its terminal starts in the home folder");
    let file = h.in_list("* plan.txt");
    h.click(file, PointerButton::Primary);
    assert!(h.probe().shows("still here"), "the edit is kept");
    h.record("the edit that could not be saved is still there");
    assert!(!alpha.exists(), "the app doesn't make it anew");
}

fn no_git(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "kept\n")]);
    h.write_file("alpha/kept.txt", "changed\n");
    h.without_git();
    open_git(h);
    assert!(!h.probe().shows("Working tree is clean"));
    h.record("no git: the panel says so");
}
