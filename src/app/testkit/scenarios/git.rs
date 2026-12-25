//! The git panel's list of changes: staging and unstaging, reverting,
//! deleting and ignoring.

use egui::PointerButton;

use super::git_steps::{open_git, read, record_the_flash};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::util::REVEAL_IN_FILE_MANAGER_LABEL;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Git,
        &[
            ("staging_and_unstaging", staging_and_unstaging),
            ("staging_that_fails", staging_that_fails),
            ("reverting_and_deleting", reverting_and_deleting),
            ("the_menu_and_ignoring", the_menu_and_ignoring),
            (
                "ignoring_in_a_file_that_is_not_utf8",
                ignoring_in_a_file_that_is_not_utf8,
            ),
        ],
    )
}

const STAGE: &str = "+";
const UNSTAGE: &str = "\u{2212}";
const REVERT: &str = "\u{21ba}";
const DELETE: &str = "\u{2715}";
const REFRESH: &str = "\u{21bb}";

/// A repository in alpha, one file in it changed since its commit.
fn a_change(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.write_file("alpha/kept.txt", "changed\n");
}

/// Clicks the button `symbol` of the line that reads `of`.
fn press(h: &mut Harness, of: &str, symbol: &str) {
    let at = h.on_line(of, symbol);
    h.click(at, PointerButton::Primary);
}

/// Picks `entry` in the menu of the file `name`.
fn file_menu(h: &mut Harness, name: &str, entry: &str) {
    let at = h.in_panel(name);
    h.click(at, PointerButton::Secondary);
    h.click_text(entry);
}

/// What git has staged: a letter and a path a line.
fn staged(h: &mut Harness) -> String {
    h.probe(); // at rest, so git has been told
    h.git("alpha", &["diff", "--cached", "--name-status"])
}

fn staging_and_unstaging(h: &mut Harness) {
    let lines = "one\ntwo\nthree\nfour\nfive\n";
    h.repository(
        "alpha",
        &[
            ("gone.txt", "gone\n"),
            ("kept.txt", "kept\n"),
            ("moved.txt", lines),
        ],
    );
    h.write_file("alpha/kept.txt", "kept, changed\n");
    h.write_file("alpha/new caf\u{e9}.txt", "new\n");
    std::fs::remove_file(h.work().join("alpha/gone.txt")).expect("removed");
    h.git("alpha", &["mv", "moved.txt", "renamed.txt"]);
    open_git(h);
    h.record("what has changed, one rename staged");

    // Only one side of the rename is taken back: see docs/restructure/bugs.md.
    press(h, "renamed.txt", UNSTAGE);
    assert_eq!(staged(h), "D\tmoved.txt");
    h.record("half of a rename unstaged");
    h.git("alpha", &["reset", "-q"]);
    h.settle("nothing staged", |p| p.shows("Changes (5)"));

    let plus = h.on_line("kept.txt", STAGE);
    h.click(plus, PointerButton::Primary);
    h.record_frame("moved before git has answered");
    assert_eq!(staged(h), "M\tkept.txt");
    h.record("one file staged");
    press(h, "kept.txt", UNSTAGE);
    assert_eq!(staged(h), "");

    file_menu(h, "new caf\u{e9}.txt", "Stage");
    // Git quotes the name, which is not ASCII.
    assert_eq!(staged(h), "A\t\"new caf\\303\\251.txt\"");
    file_menu(h, "new caf\u{e9}.txt", "Unstage");
    assert_eq!(staged(h), "");

    press(h, "Changes (5)", STAGE);
    // With the two sides of the rename, git pairs them again.
    h.settle("all staged", |p| p.shows("Staged (4)"));
    assert_eq!(staged(h).lines().count(), 4);
    h.record("all staged");
    press(h, "Staged (4)", UNSTAGE);
    h.settle("none staged", |p| p.shows("Changes (5)"));
    assert_eq!(staged(h), "");
    h.record("all unstaged");
}

/// Another program holds git's lock: git changes nothing, and the panel
/// says it did.
fn staging_that_fails(h: &mut Harness) {
    a_change(h);
    open_git(h);
    let lock = h.write_file("alpha/.git/index.lock", "");
    h.settle("still one change", |p| p.shows("Changes (1)"));

    press(h, "kept.txt", STAGE);
    // Not staged, and shown as staged: see docs/restructure/bugs.md.
    assert_eq!(staged(h), "");
    assert!(h.probe().shows("Staged (1)"));
    h.record("shown as staged, though git refused");

    std::fs::remove_file(&lock).expect("removed");
    let refresh = h.in_panel(REFRESH);
    h.click(refresh, PointerButton::Primary);
    h.settle("as it is", |p| p.shows("Changes (1)"));
    press(h, "kept.txt", STAGE);
    assert_eq!(staged(h), "M\tkept.txt");

    h.write_file("alpha/.git/index.lock", "");
    h.settle("still staged", |p| p.shows("Staged (1)"));
    press(h, "kept.txt", UNSTAGE);
    assert_eq!(staged(h), "M\tkept.txt");
    assert!(h.probe().shows("Changes (1)"));
    h.record("shown as unstaged, though git refused");

    // All at once is refused without a word too, and nothing moves.
    let refresh = h.in_panel(REFRESH);
    h.click(refresh, PointerButton::Primary);
    h.settle("as it is", |p| p.shows("Staged (1)"));
    press(h, "Staged (1)", UNSTAGE);
    record_the_flash(h, "Unstage All refused, and nothing said");
    assert_eq!(staged(h), "M\tkept.txt");
    assert!(h.probe().shows("Staged (1)"));

    let lock = h.work().join("alpha/.git/index.lock");
    std::fs::remove_file(&lock).expect("removed");
    h.write_file("alpha/kept.txt", "changed again\n");
    h.settle("both sides", |p| {
        p.shows("Changes (1)") && p.shows("Staged (1)")
    });
    h.write_file("alpha/.git/index.lock", "");
    h.settle("still both", |p| p.shows("Changes (1)"));
    press(h, "Changes (1)", STAGE);
    record_the_flash(h, "Stage All refused, and nothing said");
    assert_eq!(h.git("alpha", &["diff", "--name-only"]), "kept.txt");
    assert!(h.probe().shows("Changes (1)"));
}

/// Clicks the one Revert button: only an unstaged change has one.
fn revert(h: &mut Harness) {
    let found = h.texts(REVERT);
    assert_eq!(found.len(), 1, "{found:#?}");
    h.click(found[0].center(), PointerButton::Primary);
}

fn reverting_and_deleting(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.write_file("alpha/kept.txt", "staged\n");
    h.git("alpha", &["add", "kept.txt"]);
    h.write_file("alpha/kept.txt", "changed\n");
    h.write_file("alpha/added.txt", "staged, never committed\n");
    h.git("alpha", &["add", "added.txt"]);
    h.write_file("alpha/draft.txt", "untracked\n");
    h.write_file("alpha/second.txt", "untracked too\n");
    open_git(h);

    revert(h);
    assert!(h.probe().dialog("revert file"));
    h.record("asked before reverting");
    h.click_text("No");
    assert_eq!(read(h, "kept.txt").as_deref(), Some("changed\n"));
    assert_eq!(staged(h), "A\tadded.txt\nM\tkept.txt");
    revert(h);
    h.click_text("Yes");
    record_the_flash(h, "reverted, and flashed");
    // The staged version goes with it: see docs/restructure/bugs.md.
    assert_eq!(staged(h), "A\tadded.txt");
    assert_eq!(read(h, "kept.txt").as_deref(), Some("as committed\n"));
    assert!(!h.probe().shows("kept.txt"));
    h.record("reverted");

    press(h, "draft.txt", DELETE);
    assert!(h.probe().dialog("delete file"));
    h.record("asked before deleting");
    h.click_text("Cancel");
    assert!(read(h, "draft.txt").is_some());
    press(h, "draft.txt", DELETE);
    h.click_text("Delete");
    assert_eq!(read(h, "draft.txt"), None);
    h.record("deleted");

    // A file that was never committed has nothing to go back to.
    file_menu(h, "added.txt", "Revert changes");
    h.click_text("Yes");
    record_the_flash(h, "a revert that fails");
    assert!(read(h, "added.txt").is_some());

    press(h, "second.txt", DELETE);
    std::fs::remove_file(h.work().join("alpha/second.txt")).expect("removed");
    h.click_text("Delete");
    record_the_flash(h, "a delete that fails");
    assert!(!h.probe().dialog("delete file"));
}

fn the_menu_and_ignoring(h: &mut Harness) {
    a_change(h);
    h.write_file("alpha/draft[1].txt", "brackets\n");
    h.write_file("alpha/secret.env", "key\n");
    open_git(h);

    let row = h.in_panel("kept.txt");
    h.click(row, PointerButton::Secondary);
    h.record("the menu of a changed file");
    h.click_text("Copy path");
    let kept = h.work().join("alpha").join("kept.txt");
    assert_eq!(h.clipboard(), kept.display().to_string());
    file_menu(h, "kept.txt", REVEAL_IN_FILE_MANAGER_LABEL);
    let asked = format!("show in the file manager {}", kept.display());
    assert_eq!(h.asked(), [asked]);
    file_menu(h, "kept.txt", "Open file");
    h.settle("it in an editor", |p| p.panes.len() == 2);
    assert_eq!(h.probe().panes[1].kind, "editor");

    file_menu(h, "secret.env", "Add to .gitignore");
    record_the_flash(h, "added to .gitignore, and flashed");
    assert_eq!(read(h, ".gitignore").as_deref(), Some("secret.env\n"));
    h.settle("gone from the list", |p| !p.shows("secret.env"));
    h.record("ignored");

    // A pattern is what git reads, not a name: see docs/restructure/bugs.md.
    file_menu(h, "draft[1].txt", "Add to .gitignore");
    assert_eq!(
        read(h, ".gitignore").as_deref(),
        Some("secret.env\ndraft[1].txt\n")
    );
    assert!(h.probe().shows("draft[1].txt"), "still listed");
    h.record("a name with brackets is not ignored");

    let ignore = h.work().join("alpha").join(".gitignore");
    std::fs::remove_file(&ignore).expect("removed");
    std::fs::create_dir(&ignore).expect("a folder in its place");
    h.settle("listed again", |p| p.shows("secret.env"));
    file_menu(h, "secret.env", "Add to .gitignore");
    record_the_flash(h, "it can't be written");
}

/// A `.gitignore` that can't be read as text is written over with the new
/// entry alone: see docs/restructure/bugs.md.
fn ignoring_in_a_file_that_is_not_utf8(h: &mut Harness) {
    a_change(h);
    let ignore = h.write_file("alpha/.gitignore", "");
    std::fs::write(&ignore, b"# caf\xe9\n*.log\ntarget/\n").expect("written");
    h.write_file("alpha/secret.env", "key\n");
    h.write_file("alpha/build.log", "noise\n");
    open_git(h);
    assert!(!h.probe().shows("build.log"), "ignored so far");

    file_menu(h, "secret.env", "Add to .gitignore");
    assert_eq!(read(h, ".gitignore").as_deref(), Some("secret.env\n"));
    h.settle("the log is listed", |p| p.shows("build.log"));
    h.record("every other entry is gone");
}
