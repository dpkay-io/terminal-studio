//! The right panel beyond its files: the tabs of the Markdown files a program
//! names, their links in the terminal, its own tabs, and the line between the
//! files and the notes.

use std::time::{Duration, SystemTime};

use egui::{vec2, Modifiers, MouseWheelUnit, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Probe, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    #[allow(unused_mut)]
    let mut all = Scenario::list(
        Area::Files,
        &[
            ("markdown_named_in_a_terminal", markdown_named),
            ("a_folder_that_becomes_a_repository", becomes_a_repository),
            ("links_held_with_the_command_key", links),
            ("tabs_of_the_right_panel", panel_tabs),
            ("the_line_over_the_notes", notes_line),
        ],
    );
    // Letting go of a folder lets go of all that is in it on Linux: nothing
    // done in the second terminal's folder is heard of again there, so this
    // can't be played. See docs/restructure/bugs.md.
    #[cfg(not(target_os = "linux"))]
    all.extend(Scenario::list(
        Area::Files,
        &[(
            "two_terminals_in_one_repository",
            one_repository_two_folders,
        )],
    ));
    all
}

/// Longer ago than a file a program has just written.
const LONG_AGO: Duration = Duration::from_secs(3600);

/// A program writes `name` and says so: the panel opens a tab for it.
fn names(h: &mut Harness, name: &str) {
    names_in(h, 1, "alpha", name);
}

/// The same for the program in the terminal of `session`, in `folder`.
pub(super) fn names_in(h: &mut Harness, session: u32, folder: &str, name: &str) {
    h.write_file(&format!("{folder}/{name}"), &format!("# Inside {name}\n"));
    h.shell_prints(session, format!("wrote {name}\r\n").as_bytes());
}

pub(super) fn tab_shows(h: &mut Harness, name: &str) {
    let end = format!("{name}\")");
    h.settle("the Markdown tab", |p| {
        p.right_tab.ends_with(&end) && p.shows("Inside")
    });
}

/// Whether a tab of the panel begins with `name` (folded, it goes on with how
/// many there are); the tree and the terminal have something before it.
fn has_tab(p: &Probe, name: &str) -> bool {
    p.texts.iter().any(|shown| shown.starts_with(name))
}

fn markdown_named(h: &mut Harness) {
    let old = h.workspace("alpha").join("old.md");
    h.write_file("alpha/old.md", "# Inside old\n");
    let file = std::fs::File::options().write(true).open(&old);
    file.and_then(|f| f.set_modified(SystemTime::now() - LONG_AGO))
        .expect("an old file");
    h.setting("default_workspace_id", 1);
    h.start();
    h.show(1, "ready\r\n");
    h.shell_prints(1, b"see old.md\r\n");
    assert_eq!(h.probe().right_tab, "Directory", "old files open nothing");

    names(h, "first.md");
    tab_shows(h, "first.md");
    h.record("a tab for the file just written");
    names(h, "second.md");
    tab_shows(h, "second.md");
    // Named again, it is not opened twice.
    h.shell_prints(1, b"again first.md\r\n");

    h.click_text("Directory");
    assert_eq!(h.probe().right_tab, "Directory");
    h.record("the files again, the Markdown tabs beside them");

    names(h, "third.md");
    tab_shows(h, "third.md");
    std::fs::remove_file(h.work().join("alpha/third.md")).expect("it is there");
    h.settle("the panel is back on the files", |p| {
        p.right_tab == "Directory"
    });
    assert!(!h.probe().shows("Inside"));
    h.record("the file in front is deleted");

    assert!(has_tab(&h.probe(), "first.md") || has_tab(&h.probe(), "second.md"));
    std::fs::remove_file(h.work().join("alpha/second.md")).expect("it is there");
    std::fs::remove_file(h.work().join("alpha/first.md")).expect("it is there");
    h.settle("their tabs are gone", |p| {
        !has_tab(p, "first.md") && !has_tab(p, "second.md")
    });
    h.record("the other files are deleted");
}

fn becomes_a_repository(h: &mut Harness) {
    h.start_in_alpha();
    assert!(
        !h.probe().shows("Git Diff"),
        "no repository, no tab of changes"
    );
    h.git("alpha", &["init", "-q"]);
    h.settle("the tab of changes", |p| p.shows("Git Diff"));
    h.record("a repository now");
}

/// The repository is watched for the second folder once the first is left.
#[cfg(not(target_os = "linux"))]
fn one_repository_two_folders(h: &mut Harness) {
    use crate::shortcuts::AppAction;

    h.repository("alpha", &[("sub/kept.txt", "kept\n")]);
    h.start_in_alpha();
    h.open_terminal();
    h.write_file("beta/other.txt", "not in the repository\n");
    let sub = h.work().join("alpha/sub");
    h.change_folder(2, &sub);
    h.press_shortcut(AppAction::RightTabGitDiff);
    h.write_file("alpha/sub/new.txt", "new\n");
    h.settle("the new file", |p| p.shows("new.txt"));
    // Out of the repository, to a folder that doesn't contain it: nothing
    // else watches it.
    let outside = h.work().join("beta");
    h.change_folder(1, &outside);
    assert!(!h.probe().shows("Staged"));
    // Only git's own folder changes: heard only if it is still watched.
    h.git("alpha", &["add", "sub/new.txt"]);
    h.settle("it is staged", |p| p.shows("Staged"));
    h.record("staged outside, seen from the second folder");

    h.change_folder(2, &outside);
    assert!(!h.probe().shows("Staged"));
    h.record("out of the repository");
}

fn links(h: &mut Harness) {
    h.workspace("alpha");
    h.write_file("alpha/plan.md", "# Inside plan\n");
    h.setting("default_workspace_id", 1);
    h.start();
    let line = "read plan.md or https://example.com/page now";
    h.show(1, &format!("{line}\r\n"));
    let url = h.at_char(line, line.find("example").expect("in it"));
    let file = h.at_char(line, line.find("plan").expect("in it"));
    let between = h.at_char(line, 1);

    h.hold(Modifiers::COMMAND);
    h.move_to(url);
    h.record("the link underlined");
    h.click(url, PointerButton::Primary);
    assert_eq!(h.asked(), ["open https://example.com/page"]);
    h.move_to(file);
    h.record("the file underlined");
    h.click(between, PointerButton::Primary);
    assert_eq!(h.asked(), Vec::<String>::new(), "no link there");
    h.click(file, PointerButton::Primary);
    h.hold(Modifiers::NONE);
    h.settle("the file in an editor", |p| p.panes.len() == 2);
    h.record("the file opened");
}

const NAMES: [&str; 6] = [
    "alpha-notes.md",
    "beta-design.md",
    "gamma-review.md",
    "delta-summary.md",
    "epsilon-plan.md",
    "zeta-report.md",
];

/// More tabs than the panel is wide: they scroll, fading at the side there is
/// more on; and the two tabs that are always there.
fn panel_tabs(h: &mut Harness) {
    h.repository("alpha", &[("kept.txt", "kept\n")]);
    h.start_in_alpha();
    h.show(1, "ready\r\n");
    for name in NAMES {
        names(h, name);
        tab_shows(h, name);
    }
    h.record("six tabs");
    let tab = h.find_text("Directory").center();
    let along = Pos2::new(tab.x + 120.0, tab.y);
    h.scroll(along, vec2(-2000.0, 0.0), MouseWheelUnit::Point);
    h.scroll(along, vec2(2000.0, 0.0), MouseWheelUnit::Point);
    h.scroll(along, vec2(-60.0, 0.0), MouseWheelUnit::Point);
    h.record("scrolled part of the way");
    h.scroll(along, vec2(2000.0, 0.0), MouseWheelUnit::Point);

    h.click(tab, PointerButton::Primary);
    assert_eq!(h.probe().right_tab, "Directory");
    let changes = h.on_screen_starting("Git Diff");
    h.click(changes, PointerButton::Primary);
    assert_eq!(h.probe().right_tab, "GitDiff");
    h.record("the changes");
    h.scroll(along, vec2(2000.0, 0.0), MouseWheelUnit::Point);
    h.click(tab, PointerButton::Primary);
    // With the files in front, the one tab of the Markdown files names the
    // first of them; it opens the list of all. It lies past the right edge.
    h.scroll(along, vec2(-2000.0, 0.0), MouseWheelUnit::Point);
    let folded = h.in_panel_starting("alpha-notes.md");
    h.move_to(folded);
    h.record("the Markdown tab under the pointer");
    h.click(folded, PointerButton::Primary);
    h.record("the list of them");
    h.click_text("beta-design.md");
    assert!(h.probe().right_tab.ends_with("beta-design.md\")"), "picked");
}

/// Dragging the line between the files and the notes, to shut the notes and
/// to open them again.
fn notes_line(h: &mut Harness) {
    h.start_in_alpha();
    let header = h.on_screen_starting("Notes");
    // The line is just above the notes' title row.
    let line = Pos2::new(1140.0, header.y - 14.0);
    h.move_to(line);
    h.record("the pointer on the line");
    h.drag(line, line + vec2(0.0, -60.0));
    let taller = h.probe().panels[0].notes;
    assert!(!taller.collapsed && taller.ratio > 0.35, "{taller:?}");
    h.record("taller notes");
    let header = h.on_screen_starting("Notes");
    let line = Pos2::new(1140.0, header.y - 14.0);
    h.drag(line, Pos2::new(line.x, 790.0));
    assert!(h.probe().panels[0].notes.collapsed);
    h.record("dragged down until they shut");
    let header = h.on_screen_starting("Notes");
    let line = Pos2::new(1140.0, header.y - 14.0);
    h.drag(line, line + vec2(0.0, -200.0));
    let open = h.probe().panels[0].notes;
    assert!(!open.collapsed, "{open:?}");
}
