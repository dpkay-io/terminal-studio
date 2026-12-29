//! The file panel: its tree, what other programs change in it, the search
//! through its files, opening them, showing an open one in the tree and the
//! Markdown a terminal speaks of.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;

/// The app looks for folders that are gone or back this often.
const LOOKS_AGAIN: Duration = Duration::from_secs(3);

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Files,
        &[
            ("opening_and_closing_folders", opening_and_closing_folders),
            ("changes_by_another_program", changes_by_another_program),
            ("the_folder_deleted_and_back", the_folder_deleted_and_back),
            ("two_windows_searching", two_windows_searching),
            ("menus_of_folders_and_matches", menus_of_folders_and_matches),
            ("searching_for_a_file", searching_for_a_file),
            ("opening_files", opening_files),
            ("showing_a_file_in_the_tree", showing_a_file_in_the_tree),
            (
                "markdown_a_terminal_speaks_of",
                markdown_a_terminal_speaks_of,
            ),
            ("the_panel_by_its_keys", the_panel_by_its_keys),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// The entries of the tree are drawn after their icons.
fn folder(open: bool, name: &str) -> String {
    let chevron = if open { '\u{25bc}' } else { '\u{25b6}' };
    format!("{chevron} {name}")
}

pub(super) fn file(name: &str) -> String {
    format!("\u{2261} {name}")
}

/// Clicks an entry of the panel.
fn pick(h: &mut Harness, entry: &str) {
    let at = h.in_panel(entry);
    h.click(at, PointerButton::Primary);
}

fn shown(h: &mut Harness, entry: &str) -> bool {
    !h.texts(entry).is_empty()
}

/// Folders and files in alpha, one of them hidden.
fn a_project(h: &mut Harness) {
    h.write_file("alpha/src/deeper/inner.txt", "inside\n");
    h.write_file("alpha/src/main.txt", "main\n");
    h.write_file("alpha/readme.txt", "read me\n");
    h.write_file("alpha/.hidden", "not listed\n");
}

fn opening_and_closing_folders(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    assert!(shown(h, &folder(false, "src")) && shown(h, &file("readme.txt")));
    assert!(!shown(h, &file(".hidden")));
    h.record("folders first, the hidden file left out");

    pick(h, &folder(false, "src"));
    h.settle("what is in src", |p| p.shows(&file("main.txt")));
    pick(h, &folder(false, "deeper"));
    h.settle("what is in deeper", |p| p.shows(&file("inner.txt")));
    h.record("two folders open");
    pick(h, &folder(true, "src"));
    assert!(!shown(h, &file("main.txt")) && !shown(h, &file("inner.txt")));
    h.record("closed again");

    let src = h.in_panel(&folder(false, "src"));
    h.double_click(src);
    h.settle("a terminal there", |p| p.sessions.len() == 2);
    assert!(h.probe().sessions[1].cwd.ends_with("src"));
    h.record("a folder double clicked opens a terminal in it");
}

fn changes_by_another_program(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    pick(h, &folder(false, "src"));
    h.settle("what is in src", |p| p.shows(&file("main.txt")));

    h.write_file("alpha/added.txt", "new\n");
    h.settle("the new file", |p| p.shows(&file("added.txt")));
    h.record("a file added");
    h.write_file("alpha/src/added_below.txt", "new\n");
    h.settle("the new one below", |p| p.shows(&file("added_below.txt")));
    h.record("one added in the open folder");

    let alpha = h.work().join("alpha");
    std::fs::rename(alpha.join("added.txt"), alpha.join("renamed.txt")).expect("renamed");
    h.settle("the new name", |p| {
        p.shows(&file("renamed.txt")) && !p.shows(&file("added.txt"))
    });
    std::fs::remove_file(alpha.join("renamed.txt")).expect("removed");
    std::fs::remove_dir_all(alpha.join("src")).expect("removed");
    h.settle("both gone", |p| {
        !p.shows(&file("renamed.txt")) && !p.shows(&folder(true, "src"))
    });
    h.record("renamed, then removed with the folder");
}

/// The bug: the tree went on showing a folder that was gone, and showed
/// nothing once it was back.
fn the_folder_deleted_and_back(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    // The shell itself stays in alpha: Windows keeps a program's folder.
    let src = h.work().join("alpha").join("src");
    h.shell_goes_to(1, &src);
    assert!(shown(h, &file("main.txt")));
    std::fs::remove_dir_all(&src).expect("removed");
    h.settle("nothing in the tree", |p| !p.shows(&file("main.txt")));
    h.advance(LOOKS_AGAIN);
    h.record("the folder is gone");

    h.write_file("alpha/src/back.txt", "back\n");
    h.advance(LOOKS_AGAIN);
    h.settle("what is in it now", |p| p.shows(&file("back.txt")));
    h.record("the folder is back");
    h.write_file("alpha/src/later.txt", "later\n");
    h.settle("and is watched", |p| p.shows(&file("later.txt")));
}

/// The bug: both windows' searches were one, and each took the other's
/// away, on and on.
fn two_windows_searching(h: &mut Harness) {
    h.write_file("alpha/of_alpha.txt", "one\n");
    h.write_file("beta/of_beta.txt", "two\n");
    super::windows::two_windows(h);
    h.press_shortcut(AppAction::OpenFileFinder);
    h.type_text("of_");
    h.settle("beta's file", |p| p.shows("of_beta.txt"));
    h.focus_window(1);
    h.click_text("Search files\u{2026}");
    h.type_text("of_");
    h.settle("alpha's file", |p| p.shows(&file("of_alpha.txt")));
    h.record("each window with what it found");
}

/// The menu a file has, on a folder of the tree and on a file the search
/// found: both entries, on the path of what was right-clicked.
fn menus_of_folders_and_matches(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    let alpha = h.work().join("alpha");
    let found = std::path::Path::new("src").join("deeper").join("inner.txt");

    let src = folder(false, "src");
    menu_of(h, &src, &alpha.join("src"), "the menu of a folder");
    assert!(!shown(h, &file("main.txt")), "which stayed shut");

    h.click_text("Search files\u{2026}");
    h.type_text("innr");
    let row = file(&found.display().to_string());
    h.settle("the file", |p| p.shows(&row));
    menu_of(h, &row, &alpha.join(&found), "the menu of a file found");
    assert_eq!(h.probe().panes.len(), 1, "which was not opened");
    assert!(h.typed(1).is_empty());
}

fn menu_of(h: &mut Harness, entry: &str, path: &std::path::Path, step: &str) {
    let at = h.in_panel(entry);
    h.click(at, PointerButton::Secondary);
    h.record(step);
    h.click_text("Copy path");
    assert_eq!(h.clipboard(), path.display().to_string());
    h.click(at, PointerButton::Secondary);
    h.click_text(crate::util::REVEAL_IN_FILE_MANAGER_LABEL);
    let asked = format!("show in the file manager {}", path.display());
    assert_eq!(h.asked(), [asked]);
}

fn searching_for_a_file(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    let found = std::path::Path::new("src").join("deeper").join("inner.txt");
    let found = file(&found.display().to_string());
    h.click_text("Search files\u{2026}");
    h.type_text("innr");
    h.settle("the file", |p| p.shows(&found));
    assert!(!shown(h, &file("readme.txt")));
    h.record("the files that match, wherever they are");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("zzzz");
    h.settle("nothing", |p| p.shows("No matching files"));
    h.record("none does");
    h.key(Modifiers::NONE, Key::Escape);
    h.settle("the tree again", |p| p.shows(&folder(false, "src")));
    assert!(h.probe().panes.len() == 1);
    assert!(h.typed(1).is_empty(), "the Escape was the box's");

    h.click_text("Search files\u{2026}");
    h.type_text("INNR");
    h.settle("the file, in any case", |p| p.shows(&found));
    pick(h, &found);
    h.settle("it in an editor", |p| p.shows("inside"));
    assert_eq!(h.probe().panes[1].kind, "editor");
    h.record("a match opened");
}

/// Long enough to be cut off in the tree, the tab and the bar, and short
/// enough for a path on Windows.
const LONG_NAME: &str = "a file with a name so long that neither the tree nor the tab nor \
    the bar over the editor can show all of it, however it is looked at.txt";

fn opening_files(h: &mut Harness) {
    h.write_file("alpha/one.txt", "the first\n");
    h.write_file("alpha/two.txt", "the second\n");
    h.write_file(&format!("alpha/{LONG_NAME}"), "long\n");
    std::fs::write(h.work().join("alpha/blob.bin"), [0u8, 159, 146, 150]).expect("written");
    h.start_in_alpha();

    pick(h, &file("one.txt"));
    h.settle("it in an editor", |p| p.shows("the first"));
    assert_eq!(h.probe().panes[1].label, "one.txt");
    h.record("a file open in a new tab");
    pick(h, &file("two.txt"));
    h.settle("the second", |p| p.shows("the second"));
    pick(h, &file("one.txt"));
    h.settle("the first again", |p| p.shows("the first"));
    let p = h.probe();
    assert_eq!(p.panes.len(), 3, "it was open already");
    assert_eq!(p.focused_pane, Some(p.panes[1].id));

    let one = h.work().join("alpha").join("one.txt");
    let entry = h.in_panel(&file("one.txt"));
    h.click(entry, PointerButton::Secondary);
    h.record("the menu of a file");
    h.click_text("Copy path");
    assert_eq!(h.clipboard(), one.display().to_string());
    h.click(entry, PointerButton::Secondary);
    h.click_text(crate::util::REVEAL_IN_FILE_MANAGER_LABEL);
    let asked = format!("show in the file manager {}", one.display());
    assert_eq!(h.asked(), [asked]);

    pick(h, "\u{b7} blob.bin");
    h.settle("what it says", |p| {
        p.shows("Binary file \u{2014} cannot display as text")
    });
    h.record("a file that is not text");
    // Cut off in the tree.
    let long = h.in_panel_starting(&file("a file with a name"));
    h.click(long, PointerButton::Primary);
    h.settle("the long one", |p| p.shows("long"));
    assert_eq!(h.probe().panes[4].label, LONG_NAME);
    h.record("a long name");
    assert!(h.typed(1).is_empty());
}

fn showing_a_file_in_the_tree(h: &mut Harness) {
    a_project(h);
    h.start_in_alpha();
    pick(h, &folder(false, "src"));
    h.settle("what is in src", |p| p.shows(&file("main.txt")));
    pick(h, &folder(false, "deeper"));
    h.settle("what is in deeper", |p| p.shows(&file("inner.txt")));
    pick(h, &file("inner.txt"));
    h.settle("it in an editor", |p| p.shows("inside"));
    pick(h, &folder(true, "src"));
    assert!(!shown(h, &file("inner.txt")));
    h.record("its folders closed over it");

    let terminal = h.name_of(1);
    let row = h.in_list(&terminal);
    h.click(row, PointerButton::Primary);
    let row = h.in_list("inner.txt");
    h.click(row, PointerButton::Primary);
    h.settle("the folders opened", |p| p.shows(&file("inner.txt")));
    h.record("going back to its tab opens them");

    pick(h, &folder(true, "src"));
    h.press_shortcut(AppAction::RevealInExplorer);
    h.settle("the folders opened", |p| p.shows(&file("inner.txt")));
    pick(h, &folder(true, "src"));
    assert!(!shown(h, &file("inner.txt")));
    h.key(CHORD, Key::P);
    h.type_text("Reveal file");
    h.key(Modifiers::NONE, Key::Enter);
    h.settle("the folders opened", |p| p.shows(&file("inner.txt")));
}

fn markdown_a_terminal_speaks_of(h: &mut Harness) {
    h.start_in_alpha();
    h.write_file("alpha/plan.md", "# The plan\n\nfirst **step**\n");
    h.show(1, "wrote plan.md\r\n");
    h.settle("the file in the panel", |p| p.shows("The plan"));
    assert!(h.probe().right_tab.starts_with("Markdown"));
    h.record("opened as a tab of the panel");
    h.write_file("alpha/plan.md", "# The plan\n\nsecond step\n");
    h.settle("what it says now", |p| p.shows("second step"));
    h.record("rewritten by another program");

    let open = h.in_panel("\u{2b1c}");
    h.click(open, PointerButton::Primary);
    h.settle("it in a pane", |p| p.panes.len() == 2);
    assert_eq!(h.probe().panes[1].label, "plan.md");
    h.record("opened in a pane");
    let close = h.in_panel("\u{d7}");
    h.click(close, PointerButton::Primary);
    assert_eq!(h.probe().right_tab, "Directory");
}

/// The panel shown, hidden and its tree searched by key.
fn the_panel_by_its_keys(h: &mut Harness) {
    h.write_file("alpha/findme.txt", "");
    h.write_file("alpha/other.txt", "");
    h.start_in_alpha();
    h.press_shortcut(AppAction::ToggleRightSidebar);
    assert!(!h.probe().right_panel);
    h.record("the panel hidden");
    h.press_shortcut(AppAction::ToggleRightSidebar);
    assert!(h.probe().right_panel);

    h.press_shortcut(AppAction::RightTabGitDiff);
    h.press_shortcut(AppAction::RightTabDirectory);
    assert_eq!(h.probe().right_tab, "Directory");
    search_finds_only(h, "find", "findme.txt", "other.txt");
    h.record("the tree searched, from the git tab");
    h.escape();

    // The file search has no chord of its own: the palette runs it.
    search_from_the_palette(h);
    search_finds_only(h, "other", "other.txt", "findme.txt");
    h.record("the tree searched, from the palette with the panel hidden");
    h.escape();

    search_from_the_palette(h);
    search_finds_only(h, "other", "other.txt", "findme.txt");
    h.record("the same search again, after Escape");

    // The palette's own search, with that one still open beside it.
    h.press_shortcut(AppAction::OpenFileFinder);
    h.type_text("find");
    h.settle("its file", |p| p.shows("findme.txt"));
    h.enter();
    h.settle("the file opened", |p| p.panes.len() == 2);
    assert_eq!(h.probe().panes[1].label, "findme.txt");
    assert!(h.typed(1).is_empty(), "every key was a box's");
}

/// Hides the right panel and has the palette run the file search, which
/// shows it again.
fn search_from_the_palette(h: &mut Harness) {
    h.press_shortcut(AppAction::ToggleRightSidebar);
    h.press_shortcut(AppAction::CommandPalette);
    h.type_text("search files");
    h.enter();
    let p = h.probe();
    assert!(p.right_panel && p.dialogs.is_empty());
}

/// Types `query` into the file search, which then lists `found` and no more
/// lists `left_out`, both listed by the tree before.
fn search_finds_only(h: &mut Harness, query: &str, found: &str, left_out: &str) {
    let entry = |name: &str| format!("\u{2261} {name}");
    assert!(h.probe().shows(&entry(left_out)), "the tree lists both");
    h.type_text(query);
    h.settle("the results", |p| !p.shows(&entry(left_out)));
    assert!(h.probe().shows(&entry(found)), "{query} finds {found}");
}
