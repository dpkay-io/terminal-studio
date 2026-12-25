//! The git panel: staging and unstaging, reverting, deleting, ignoring,
//! committing, pushing, the diff views, changes made outside the app and
//! the workspace cards' git state.

use std::time::Duration;

use egui::{Key, Modifiers, PointerButton};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;
use crate::util::REVEAL_IN_FILE_MANAGER_LABEL;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Git,
        &[
            ("staging_and_unstaging", staging_and_unstaging),
            ("staging_that_fails", staging_that_fails),
            ("reverting_and_deleting", reverting_and_deleting),
            ("the_menu_and_ignoring", the_menu_and_ignoring),
            ("committing_and_amending", committing_and_amending),
            ("a_refused_commit", a_refused_commit),
            ("an_old_refusal", an_old_refusal),
            ("a_question_keeps_its_folder", a_question_keeps_its_folder),
            ("a_question_keeps_its_window", a_question_keeps_its_window),
            ("amending_in_a_second_window", amending_in_a_second_window),
            ("ignoring_in_a_latin1_file", ignoring_in_a_latin1_file),
            ("pushing", pushing),
            ("the_diff_views", the_diff_views),
            ("changes_made_outside", changes_made_outside),
            ("the_workspace_cards", the_workspace_cards),
        ],
    )
}

const STAGE: &str = "+";
const UNSTAGE: &str = "\u{2212}";
const REVERT: &str = "\u{21ba}";
const DELETE: &str = "\u{2715}";
const REFRESH: &str = "\u{21bb}";
const NEXT_CHANGE: &str = "\u{2193}";
/// How long after a click the diff of a file opens.
const DOUBLE_CLICK: Duration = Duration::from_millis(350);
/// Longer than a workspace card keeps what it read of its repository.
const CARD_IS_STALE: Duration = Duration::from_secs(31);

/// A repository in alpha, one file in it changed since its commit.
fn a_change(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    h.write_file("alpha/kept.txt", "changed\n");
}

/// [`a_change`] and a repository it was pushed to, as `origin`.
fn an_origin(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    // In a folder named `.git`: what git writes there is not recorded.
    h.git(".", &["init", "-q", "--bare", "origin/.git"]);
    h.git("alpha", &["remote", "add", "origin", "../origin/.git"]);
    h.git("alpha", &["push", "-q", "origin", "main"]);
}

/// Starts in alpha with the git tab showing.
fn open_git(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::RightTabGitDiff);
    assert_eq!(h.probe().right_tab, "GitDiff");
}

/// Clicks a changed file and waits out the pause in which a second click
/// would open the file itself. The pane that then opens is named in the
/// title bar a frame late, and nothing asks for that frame: see
/// docs/restructure/bugs.md. Time passing here draws it.
fn open_diff(h: &mut Harness, name: &str) {
    let at = h.in_panel(name);
    h.click(at, PointerButton::Primary);
    h.advance(DOUBLE_CLICK);
    h.frame();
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

fn read(h: &mut Harness, name: &str) -> Option<String> {
    h.probe();
    std::fs::read_to_string(h.work().join("alpha").join(name)).ok()
}

/// The last commit's subject, in the repository in `folder`.
fn last_commit(h: &mut Harness, folder: &str) -> String {
    h.probe();
    h.git(folder, &["log", "-1", "--format=%s", "main"])
}

/// What git did is drawn now, the clock still standing where it was: the
/// flash that says how it went has only begun.
fn record_the_flash(h: &mut Harness, step: &str) {
    h.wait_for("git to be done", |_| true);
    h.record_frame(step);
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
}

fn reverting_and_deleting(h: &mut Harness) {
    a_change(h);
    h.write_file("alpha/added.txt", "staged, never committed\n");
    h.git("alpha", &["add", "added.txt"]);
    h.write_file("alpha/draft.txt", "untracked\n");
    h.write_file("alpha/second.txt", "untracked too\n");
    open_git(h);

    press(h, "kept.txt", REVERT);
    assert!(h.probe().dialog("revert file"));
    h.record("asked before reverting");
    h.click_text("No");
    assert_eq!(read(h, "kept.txt").as_deref(), Some("changed\n"));
    press(h, "kept.txt", REVERT);
    h.click_text("Yes");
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

/// A repository with a staged change and a hook that refuses every commit.
fn a_refusing_hook(h: &mut Harness) {
    a_change(h);
    let hook = h.write_file(
        "alpha/.git/hooks/pre-commit",
        "#!/bin/sh\nfor n in 1 2 3 4 5 6 7 8 9 10 11 12; do echo \"checking $n\" >&2; done\n\
         echo 'lint: line too long' >&2\nexit 1\n",
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("x");
    }
    let _ = &hook;
    h.git("alpha", &["config", "core.hooksPath", ".git/hooks"]);
    h.git("alpha", &["add", "."]);
}

fn a_refused_commit(h: &mut Harness) {
    a_refusing_hook(h);
    open_git(h);
    h.click_text("Commit");
    h.type_text("typed with care");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "refused");
    h.click_text("Commit");
    assert!(h.probe().shows("typed with care"));
    assert!(h.probe().shows("lint: line too long"));
    h.record("the message and the reason");
    // Closed to go and fix it.
    h.key(Modifiers::NONE, Key::Escape);
    assert!(!h.probe().dialog("commit"));
    h.git("alpha", &["config", "core.hooksPath", "no-hooks"]);
    h.click_text("Commit");
    assert!(h.probe().shows("typed with care"));
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("committed", |p| !p.shows("Staged (1)"));
    assert_eq!(last_commit(h, "alpha"), "typed with care");
    h.write_file("alpha/kept.txt", "again\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    assert!(!h.probe().shows("typed with care"), "it is committed");
}

/// Two repositories that hold files of the same names, both changed, and a
/// terminal in the first.
fn same_names(h: &mut Harness) {
    for folder in ["alpha", "beta"] {
        h.repository(folder, &[("kept.txt", "as committed\n")]);
        h.write_file(&format!("{folder}/kept.txt"), "changed\n");
        h.write_file(&format!("{folder}/new.txt"), "new\n");
    }
}

/// A shell that moved to the folder `to` of the work folder by itself.
fn shell_moves(h: &mut Harness, to: &str) {
    let folder = h.work().join(to).display().to_string().replace('\\', "/");
    let slash = if folder.starts_with('/') { "" } else { "/" };
    h.shell_prints(1, format!("\x1b]7;file://{slash}{folder}\x07").as_bytes());
}

fn text_of(h: &mut Harness, name: &str) -> Option<String> {
    h.probe();
    std::fs::read_to_string(h.work().join(name)).ok()
}

/// What is asked about alpha is done in alpha, though the terminal is in
/// beta by the time it is answered.
fn a_question_keeps_its_folder(h: &mut Harness) {
    same_names(h);
    let before = h.git("beta", &["log", "--format=%H %s"]);
    h.git("alpha", &["add", "kept.txt"]);
    open_git(h);
    h.click_text("Commit");
    h.click_text("Amend last commit");
    let last = last_commit(h, "alpha");
    h.settle("the last message", |p| p.shows(&last));
    shell_moves(h, "beta");
    h.record("asked about alpha, the terminal in beta");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.probe();
    assert_eq!(h.git("beta", &["log", "--format=%H %s"]), before);
    assert_eq!(h.git("alpha", &["show", "HEAD:kept.txt"]), "changed");

    shell_moves(h, "alpha");
    h.press_shortcut(AppAction::RightTabGitDiff);
    h.write_file("alpha/kept.txt", "changed again\n");
    h.settle("alpha's changes", |p| p.shows("Changes ("));
    press(h, "new.txt", DELETE);
    shell_moves(h, "beta");
    h.click_text("Delete");
    assert_eq!(text_of(h, "alpha/new.txt"), None);
    assert_eq!(text_of(h, "beta/new.txt").as_deref(), Some("new\n"));

    shell_moves(h, "alpha");
    h.press_shortcut(AppAction::RightTabGitDiff);
    h.settle("alpha's changes", |p| p.shows("Changes ("));
    press(h, "kept.txt", REVERT);
    shell_moves(h, "beta");
    h.click_text("Yes");
    assert_eq!(text_of(h, "alpha/kept.txt").as_deref(), Some("changed\n"));
    assert_eq!(text_of(h, "beta/kept.txt").as_deref(), Some("changed\n"));
}

/// A dialog is open in its own window only.
fn a_question_keeps_its_window(h: &mut Harness) {
    same_names(h);
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(1);
    h.press_shortcut(AppAction::RightTabGitDiff);
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (2)"));
    h.click_text("Commit");
    h.type_text("for alpha");
    assert_eq!(h.texts("Amend last commit").len(), 1);
    h.focus_window(2);
    assert_eq!(h.texts("Amend last commit").len(), 0);
    h.record("asked in the first window");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.focus_window(1);
    assert!(h.probe().shows("for alpha"), "not answered from there");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("committed", |p| !p.shows("Staged (2)"));
    assert_eq!(last_commit(h, "alpha"), "for alpha");
}

/// The commit dialog of a second window knows the last commit too: Amend
/// starts from its message, and leaves one made meanwhile alone.
fn amending_in_a_second_window(h: &mut Harness) {
    same_names(h);
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.press_shortcut(AppAction::NewTerminalTab);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.press_shortcut(AppAction::RightTabGitDiff);
    h.git("beta", &["add", "kept.txt"]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    h.click_text("Amend last commit");
    let last = last_commit(h, "beta");
    h.settle("the last message", |p| p.shows(&last));
    h.record("amending in the second window");

    h.git("beta", &["commit", "-qm", "made in the terminal"]);
    h.key(Modifiers::COMMAND, Key::Enter);
    h.probe();
    let log = h.git("beta", &["log", "--format=%s"]);
    assert_eq!(log, format!("made in the terminal\n{last}"));

    h.git("beta", &["add", "new.txt"]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    assert!(h.probe().shows("another commit was made since"));
    h.record("refused, and why");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("committed", |p| !p.shows("Staged (1)"));
    let log = h.git("beta", &["log", "--format=%s"]);
    assert_eq!(log, format!("{last}\nmade in the terminal\n{last}"));
}

/// An amend git refused never amends a commit made since.
fn an_old_refusal(h: &mut Harness) {
    a_refusing_hook(h);
    open_git(h);
    h.click_text("Commit");
    h.click_text("Amend last commit");
    let last = last_commit(h, "alpha");
    h.settle("the last message", |p| p.shows(&last));
    h.click_text(&last);
    h.key(Modifiers::NONE, Key::End);
    h.type_text(" better");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "refused");
    h.git("alpha", &["config", "core.hooksPath", "no-hooks"]);
    h.git("alpha", &["commit", "-qm", "made in the terminal"]);
    h.write_file("alpha/kept.txt", "again\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    assert!(h.probe().shows("better"));
    assert!(!h.probe().shows("lint: line too long"));
    h.record("the message alone");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("committed", |p| !p.shows("Staged (1)"));
    assert_eq!(h.git("alpha", &["rev-list", "--count", "HEAD"]), "3");
    let before = h.git("alpha", &["log", "-1", "--format=%s", "HEAD~1"]);
    assert_eq!(before, "made in the terminal");
}

fn ignoring_in_a_latin1_file(h: &mut Harness) {
    a_change(h);
    let held = b"# caf\xe9\n*.log\n";
    std::fs::write(h.work().join("alpha/.gitignore"), held).expect("written");
    h.write_file("alpha/a.log", "log\n");
    h.write_file("alpha/secret.env", "key\n");
    open_git(h);
    file_menu(h, "secret.env", "Add to .gitignore");
    h.settle("gone from the list", |p| !p.shows("secret.env"));
    let mut expected = held.to_vec();
    expected.extend_from_slice(b"secret.env\n");
    let now = std::fs::read(h.work().join("alpha/.gitignore")).expect("read");
    assert_eq!(now, expected);
    assert!(!h.probe().shows("a.log"));
    h.record("ignored, the rest kept");
}

fn committing_and_amending(h: &mut Harness) {
    an_origin(h);
    h.write_file("alpha/kept.txt", "changed\n");
    h.git("alpha", &["add", "."]);
    open_git(h);

    h.click_text("Commit");
    h.record("asked for a message");
    h.key(Modifiers::COMMAND, Key::Enter);
    assert!(h.probe().dialog("commit"), "not without a message");
    h.type_text("second");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("committed", |p| p.shows("Committed (1)"));
    assert_eq!(last_commit(h, "alpha"), "second");
    h.record("committed");

    h.write_file("alpha/more.txt", "more\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.click_text("Commit");
    h.click_text("Amend last commit");
    h.settle("the last message", |p| p.shows("second"));
    h.record("amending, with the last message");
    h.key(Modifiers::COMMAND, Key::Enter);
    h.settle("amended", |p| !p.shows("Staged (1)"));
    assert_eq!(last_commit(h, "alpha"), "second");
    assert_eq!(h.git("alpha", &["rev-list", "--count", "HEAD"]), "2");
    let files = h.git("alpha", &["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(files, "kept.txt\nmore.txt");
    h.record("amended");

    h.write_file("alpha/third.txt", "third\n");
    h.git("alpha", &["add", "."]);
    h.settle("staged", |p| p.shows("Staged (1)"));
    h.write_file("alpha/.git/index.lock", "");
    h.click_text("Commit");
    h.type_text("refused");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "a commit that fails");
    assert_eq!(last_commit(h, "alpha"), "second");
    h.click_text("Commit");
    h.click_text("Amend last commit");
    h.key(Modifiers::COMMAND, Key::Enter);
    record_the_flash(h, "an amend that fails");
    assert_eq!(h.git("alpha", &["rev-list", "--count", "HEAD"]), "2");
}

/// Opens the dialog of the panel's Push button.
fn ask_to_push(h: &mut Harness) {
    h.click_text("Push");
    assert!(h.probe().dialog("push"));
}

fn commit(h: &mut Harness, message: &str) {
    h.git("alpha", &["commit", "-qam", message]);
    h.settle("to be pushed", |p| p.shows(message));
}

fn pushing(h: &mut Harness) {
    an_origin(h);
    h.write_file("alpha/kept.txt", "changed\n");
    h.git("alpha", &["commit", "-qam", "second"]);
    open_git(h);
    h.record("a commit not yet pushed");

    ask_to_push(h);
    h.record("asked before pushing");
    h.click_text("Cancel");
    assert_eq!(last_commit(h, "origin/.git"), "first");
    ask_to_push(h);
    h.key(Modifiers::NONE, Key::Enter);
    h.record_frame("pushing");
    h.settle("pushed", |p| !p.shows("Committed ("));
    assert_eq!(last_commit(h, "origin/.git"), "second");
    h.record("pushed");

    h.git("alpha", &["commit", "-q", "--amend", "-m", "rewritten"]);
    h.settle("to be pushed", |p| p.shows("rewritten"));
    ask_to_push(h);
    h.key(Modifiers::NONE, Key::Enter);
    // Not recorded: git's advice differs from one version to the next.
    h.settle("refused", |p| p.shows("Push failed"));
    assert_eq!(last_commit(h, "origin/.git"), "second");
    ask_to_push(h);
    h.click_text("Force push");
    h.record("asked before forcing it");
    h.click_text("Force Push");
    h.settle("pushed", |p| !p.shows("Committed ("));
    assert_eq!(last_commit(h, "origin/.git"), "rewritten");

    h.git("alpha", &["remote", "set-url", "origin", "../nowhere"]);
    h.write_file("alpha/kept.txt", "changed again\n");
    commit(h, "third");
    ask_to_push(h);
    h.key(Modifiers::NONE, Key::Enter);
    h.settle("the failure", |p| p.shows("Push failed"));
    h.record("a push that fails");
}

/// Numbered lines, long enough that two changes are a screen apart.
fn numbered(changed: &[usize]) -> String {
    let line = |n| match changed.contains(&n) {
        true => format!("line {n}, changed\n"),
        false => format!("line {n}\n"),
    };
    (1..=90).map(line).collect()
}

fn the_diff_views(h: &mut Harness) {
    h.repository(
        "alpha",
        &[("data.bin", "text\n"), ("kept.txt", &numbered(&[]))],
    );
    let binary = h.work().join("alpha/data.bin");
    std::fs::write(&binary, [0xff, 0x00, 0xfe]).expect("written");
    h.write_file("alpha/kept.txt", &numbered(&[3, 80]));
    h.write_file("alpha/new.txt", "all of it\nis new\n");
    open_git(h);

    let kept = h.in_panel("kept.txt");
    open_diff(h, "kept.txt");
    h.settle("its diff", |p| p.shows("line 3, changed"));
    assert_eq!(h.probe().panes[1].kind, "diff");
    h.record("the changes of a file, inline");
    h.click_text(NEXT_CHANGE);
    assert!(h.probe().shows("2/2") && h.probe().shows("line 80, changed"));
    h.record("at the second change");
    h.click_text("Side by Side");
    h.record("side by side");

    h.click(kept, PointerButton::Primary);
    assert_eq!(h.probe().panes.len(), 2, "it is open already");
    open_diff(h, "new.txt");
    h.settle("the new file", |p| p.shows("all of it"));
    h.record("a new file, all of it added");

    // A diff stays as it was read: see docs/restructure/bugs.md.
    h.write_file("alpha/new.txt", "written again\n");
    open_diff(h, "new.txt");
    assert!(h.probe().shows("all of it") && !h.probe().shows("written again"));

    h.double_click(kept);
    h.settle("an editor", |p| p.panes.len() == 4);
    assert_eq!(h.probe().panes[3].kind, "editor");

    // A file that is no longer text is shown as unchanged: see
    // docs/restructure/bugs.md.
    open_diff(h, "data.bin");
    h.settle("its diff", |p| p.panes.len() == 5);
    assert!(h.probe().shows("No changes"));
    h.record("a changed file that is not text");
}

fn changes_made_outside(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "as committed\n")]);
    open_git(h);
    h.record("nothing changed");

    h.write_file("alpha/kept.txt", "changed\n");
    h.settle("the change", |p| p.shows("Changes (1)"));
    h.record("a file changed by another program");

    let refresh = h.in_panel(REFRESH);
    h.click(refresh, PointerButton::Primary);
    h.record_frame("asked to look again");
    h.settle("looked", |p| !p.shows("Refreshing\u{2026}"));
    assert!(h.probe().shows("Changes (1)"));

    // Git fails, and the panel calls that clean: see docs/restructure/bugs.md.
    h.write_file("alpha/.git/index", "not an index");
    h.settle("no list", |p| p.shows("Working tree is clean"));
    h.record("git can't read its index");
}

fn the_workspace_cards(h: &mut Harness) {
    a_change(h);
    h.start_in_alpha_beside(&["beta"]);
    h.settle("the card's repository", |p| p.shows("1 changed"));
    h.record("a branch and what changed on the card");

    h.git("alpha", &["checkout", "-q", "-b", "side"]);
    h.git("alpha", &["commit", "-qam", "second"]);
    h.advance(CARD_IS_STALE);
    h.settle("the card read again", |p| {
        p.shows("side") && !p.shows("1 changed")
    });
    h.record("read again after a while");
}
