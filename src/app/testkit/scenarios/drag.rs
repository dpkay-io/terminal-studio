//! Everything that can be picked up, let go on everything that takes it, and
//! files and folders dragged in from the system.

use egui::{vec2, Key, Modifiers, PointerButton, Pos2, Rect};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Drag,
        &[
            ("a_tab_onto_panes", a_tab_onto_panes),
            ("a_tab_onto_bars_and_the_list", a_tab_onto_bars_and_the_list),
            ("escape_over_a_file_editor", escape_over_a_file_editor),
            (
                "a_tab_let_go_outside_the_window",
                a_tab_let_go_outside_the_window,
            ),
            (
                "a_workspace_let_go_outside_the_window",
                a_workspace_let_go_outside_the_window,
            ),
            ("a_file_onto_everything", a_file_onto_everything),
            ("a_changed_file_onto_panes", a_changed_file_onto_panes),
            ("a_note_onto_panes", a_note_onto_panes),
            (
                "the_note_of_a_workspace_numbered_zero",
                note_of_workspace_zero,
            ),
            ("a_workspace_out_of_the_list", a_workspace_out_of_the_list),
            ("files_from_the_system", files_from_the_system),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
const MOVE: Modifiers = CHORD.plus(Modifiers::ALT);
/// Where the panes are in a window of the usual size.
const PANES: Rect = Rect {
    min: Pos2::new(180.0, 28.0),
    max: Pos2::new(1100.0, 800.0),
};
/// How far into a split an edge is aimed at: within its outer third.
const EDGE: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
enum Spot {
    Middle,
    Left,
    Right,
    Top,
    Bottom,
}

/// A place in the pane showing `session`.
fn spot(h: &mut Harness, session: u32, at: Spot) -> Pos2 {
    let p = h.probe();
    let pane = p.panes.iter().find(|pane| pane.session == Some(session));
    let rect = pane.and_then(|pane| pane.rect).expect("it is on screen");
    spot_of(rect, at)
}

fn spot_of(rect: Rect, at: Spot) -> Pos2 {
    match at {
        Spot::Middle => rect.center(),
        Spot::Left => rect.left_center() + vec2(EDGE, 0.0),
        Spot::Right => rect.right_center() - vec2(EDGE, 0.0),
        Spot::Top => rect.center_top() + vec2(0.0, EDGE),
        Spot::Bottom => rect.center_bottom() - vec2(0.0, EDGE),
    }
}

/// The splits by the kinds and sessions of the tabs each holds, in the order
/// they stand on screen.
fn splits(h: &mut Harness) -> String {
    let p = h.probe();
    let name = |id: &u32| {
        let pane = p.pane(*id).expect("a pane");
        match pane.session {
            Some(session) => session.to_string(),
            None => pane.kind.to_string(),
        }
    };
    let split = |s: &crate::app::testkit::probe::SplitInfo| {
        s.panes.iter().map(name).collect::<Vec<_>>().join(" ")
    };
    p.splits.iter().map(split).collect::<Vec<_>>().join(" | ")
}

/// The row of the session list for the `n`th terminal, from the top.
fn row(h: &mut Harness, name: &str) -> Pos2 {
    h.in_list(name)
}

/// Two splits side by side, `one` and `two` on the left, `three` alone on
/// the right, all named.
fn two_splits(h: &mut Harness) {
    h.start_in_alpha();
    for number in 1..=3 {
        h.shell_prints(number, format!("\x1b]0;t{number}\x07").as_bytes());
        if number == 1 {
            h.key(CHORD, Key::N);
        } else if number == 2 {
            h.key(CHORD, Key::Backslash);
        }
    }
    assert_eq!(splits(h), "1 2 | 3");
}

/// A tab from the list onto the middle and each edge of a split.
fn a_tab_onto_panes(h: &mut Harness) {
    two_splits(h);
    let from = row(h, "t1");
    let to = spot(h, 3, Spot::Middle);
    h.drag_and_hold(from, to);
    h.record("a tab held over the middle of a split");
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.typed(3), b"", "Escape is the drag's");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "1 2 | 3", "the drag was called off");
    let from = row(h, "t1");
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 3 1", "joined that split");
    h.record("dropped in the middle");
    h.key(MOVE, Key::ArrowLeft);
    assert_eq!(splits(h), "2 1 | 3");

    let from = row(h, "t1");
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 3 1");

    for (at, step) in [
        (Spot::Left, "held over the left edge"),
        (Spot::Top, "held over the top edge"),
    ] {
        let from = row(h, "t1");
        let to = spot(h, 2, at);
        h.drag_and_hold(from, to);
        h.record(step);
        h.button(PointerButton::Primary, false);
    }
    assert_eq!(splits(h), "1 | 2 | 3");
    assert_eq!(h.probe().layout, "((4 / 1 at 0.50) | 2 at 0.50)");
    h.record("split off above");

    let (from, to) = (row(h, "t1"), spot(h, 3, Spot::Right));
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 3 | 1");
    let layout = h.probe().layout;
    assert!(layout.contains('|') && !layout.contains('/'), "{layout}");
    let (from, to) = (row(h, "t1"), spot(h, 3, Spot::Bottom));
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 3 | 1");
    h.record("split off below another");

    // The only tab of a split, onto its own edge: nothing to do.
    let before = h.probe().layout;
    let from = row(h, "t1");
    let to = spot(h, 1, Spot::Left);
    h.drag(from, to);
    assert_eq!(h.probe().layout, before);

    // Onto the lists and bars that take nothing: nothing happens.
    let from = row(h, "t1");
    h.drag(from, Pos2::new(1200.0, 300.0));
    assert_eq!(splits(h), "2 | 3 | 1");
    assert!(h.typed(1).is_empty());
}

/// The place in the tab bar just after the tab named `name`.
fn after_tab(h: &mut Harness, name: &str) -> Pos2 {
    tab(h, name) + vec2(120.0, 0.0)
}

/// The tab named `name` in a tab bar at the top.
fn tab(h: &mut Harness, name: &str) -> Pos2 {
    let found = h.texts(name);
    let tab = found
        .iter()
        .find(|r| PANES.contains(r.center()) && r.center().y < 60.0);
    tab.unwrap_or_else(|| panic!("no tab {name:?}: {found:?}"))
        .center()
}

/// Tabs onto tab bars, onto rows of another split and onto a split's header.
fn a_tab_onto_bars_and_the_list(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    two_splits(h);

    let (from, to) = (tab(h, "t1"), after_tab(h, "t3"));
    h.drag_and_hold(from, to);
    h.record("a tab held over another split's bar");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "2 | 3 1");

    let (from, to) = (row(h, "t1"), tab(h, "t2") - vec2(5.0, 0.0));
    h.drag(from, to);
    assert_eq!(splits(h), "1 2 | 3", "a row into a gap of a bar");
    h.record("a row dropped in a tab bar");

    let (from, to) = (row(h, "t1"), row(h, "t3") + vec2(0.0, 6.0));
    h.drag_and_hold(from, to);
    h.record("a row held below a row of another split");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "2 | 3 1");

    let (from, to) = (row(h, "t1"), h.in_list("Left"));
    h.drag_and_hold(from, to);
    h.record("a row held over a split's header");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "2 1 | 3");

    let (from, to) = (tab(h, "t1"), h.in_list("Right"));
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 3 1", "a tab onto a header");

    let (from, to) = (tab(h, "t1"), spot(h, 2, Spot::Bottom));
    h.drag(from, to);
    assert_eq!(splits(h), "2 | 1 | 3", "a tab from the bar onto an edge");
    h.record("split off from the bar");
}

/// A file from the file browser onto panes, edges, bars and headers.
fn a_file_onto_everything(h: &mut Harness) {
    h.setting("show_tab_bar", true);
    let alpha = h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        std::fs::write(alpha.join(name), name).expect("a file");
    }
    h.start();
    h.shell_prints(1, b"\x1b]0;t1\x07");
    h.key(CHORD, Key::Backslash);
    h.shell_prints(2, b"\x1b]0;t2\x07");

    // Asked for once: the rows don't move, and the name of an open file is
    // drawn in pieces.
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|n| h.in_panel(&format!("\u{2261} {n}.txt")));
    let (from, to) = (a, spot(h, 1, Spot::Middle));
    h.drag_and_hold(from, to);
    h.record("a file held over a pane");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "1 editor | 2");
    h.record("opened there");

    let (from, to) = (b, spot(h, 2, Spot::Bottom));
    h.drag(from, to);
    assert_eq!(splits(h), "1 editor | 2 | editor", "opened below");

    let (from, to) = (c, after_tab(h, "t2"));
    h.drag(from, to);
    assert_eq!(splits(h), "1 editor | 2 editor | editor");

    let (from, to) = (d, h.in_list_starting("Split"));
    h.drag(from, to);
    assert_eq!(splits(h), "1 editor editor | 2 editor | editor");
    h.record("four files, each dropped on something else");

    // A file that is open already is not opened twice. On the middle of
    // another split it is only shown where it is; the upper right split
    // shows a file by now, so it has no terminal to aim at.
    let upper_right = Pos2::new(870.0, 200.0);
    let (from, to) = (a, upper_right);
    h.drag(from, to);
    assert_eq!(splits(h), "1 editor editor | 2 editor | editor");
    let p = h.probe();
    let focused = p.focused_pane.and_then(|id| p.pane(id)).expect("a pane");
    assert_eq!(focused.label, "a.txt");
    // On a tab bar it moves there.
    let (from, to) = (a, after_tab(h, "c.txt"));
    h.drag(from, to);
    assert_eq!(splits(h), "1 editor | 2 editor editor | editor");
    h.record("an open file dropped on the other split's bar");
}

/// A changed file from the git list onto a pane and an edge.
fn a_changed_file_onto_panes(h: &mut Harness) {
    let alpha = h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    std::fs::write(alpha.join("kept.txt"), "one\n").expect("a file");
    h.git("alpha", &["init", "-q", "-b", "main"]);
    h.git("alpha", &["add", "."]);
    h.git("alpha", &["commit", "-qm", "first"]);
    std::fs::write(alpha.join("kept.txt"), "two\n").expect("a file");
    h.setting("show_tab_bar", true);
    h.start();
    h.key(CHORD, Key::G);

    let name = h.name_of(1);
    let changed = h.in_panel("kept.txt");
    let (from, to) = (changed, spot(h, 1, Spot::Middle));
    h.drag_and_hold(from, to);
    h.record("a changed file held over a pane");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "1 diff");
    h.record("its changes opened");

    let (from, to) = (changed, Pos2::new(1060.0, 400.0));
    h.drag(from, to);
    assert_eq!(splits(h), "1 diff | diff", "changes can be open twice");

    // Onto the left split's bar, and onto the right split's header.
    let (from, to) = (changed, tab(h, &name) - vec2(5.0, 0.0));
    h.drag(from, to);
    assert_eq!(splits(h), "diff 1 diff | diff");
    let (from, to) = (changed, h.in_list("Right"));
    h.drag(from, to);
    assert_eq!(splits(h), "diff 1 diff | diff diff");
    h.record("dropped on a bar and on a header too");
}

/// The kind of the pane with the keyboard.
fn focused_kind(h: &mut Harness) -> &'static str {
    let p = h.probe();
    let pane = p.focused_pane.and_then(|id| p.pane(id));
    pane.expect("a pane has the keyboard").kind
}

/// Lets go of the note icon of the workspace's card at `to`.
fn drop_note(h: &mut Harness, to: Pos2) {
    let icon = h.find_text("\u{1f4dd}").center();
    h.drag(icon, to);
}

/// Only a hand-written `workspaces.json` has a workspace numbered 0; its note
/// is then taken for the one of no workspace: see docs/restructure/bugs.md.
fn note_of_workspace_zero(h: &mut Harness) {
    let path = h.work().join("zero");
    std::fs::create_dir_all(&path).expect("made");
    let kept = serde_json::json!({ "workspaces": [
        { "id": 0, "name": "zero", "path": path, "color": [180, 190, 254] }
    ]});
    h.data_file("workspaces.json", &kept.to_string());
    // The card offers a note to drag only when there is one.
    h.data_file("notes/zero.md", "kept apart");
    h.start();
    let to = spot(h, 1, Spot::Middle);
    drop_note(h, to);
    assert_eq!(h.probe().panes[1].label, "Notes \u{b7} Other");
    h.record("its note opens as the one of no workspace");
}

/// The note icon of a workspace card onto a pane, a header, a bar and an
/// edge, and onto each again once the note is open.
fn a_note_onto_panes(h: &mut Harness) {
    h.data_file("notes/alpha.md", "# todo\n");
    h.setting("show_tab_bar", true);
    h.start_in_alpha();
    h.key(CHORD, Key::Backslash);
    let name = h.name_of(1);
    let close_note = |h: &mut Harness| {
        let row = h.in_list_starting("Notes");
        h.click(row, PointerButton::Middle);
        assert_eq!(splits(h), "1 | 2");
    };

    let to = spot(h, 1, Spot::Middle);
    drop_note(h, to);
    assert_eq!(splits(h), "1 notes | 2");
    h.record("opened in the split it was dropped on");
    close_note(h);
    let to = h.in_list("Right");
    drop_note(h, to);
    assert_eq!(splits(h), "1 | 2 notes", "onto a header");
    close_note(h);
    let to = tab(h, &name) - vec2(5.0, 0.0);
    drop_note(h, to);
    assert_eq!(splits(h), "notes 1 | 2", "into a place in a bar");
    h.record("opened before the tab of a bar");
    close_note(h);

    let icon = h.find_text("\u{1f4dd}").center();
    let to = spot(h, 1, Spot::Right);
    h.drag_and_hold(icon, to);
    h.record("a note held over an edge");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "1 | notes | 2");
    h.record("opened beside");

    // There is one pane for a note. Dropped again on a split, a header or a
    // bar, it stays where it is and gets the keyboard.
    let middle = spot(h, 1, Spot::Middle);
    let header = h.in_list_starting("Split");
    let bar = tab(h, &name) - vec2(5.0, 0.0);
    for to in [middle, header, bar] {
        let terminal = spot(h, 2, Spot::Middle);
        h.click(terminal, PointerButton::Primary);
        assert_eq!(focused_kind(h), "terminal");
        drop_note(h, to);
        assert_eq!(splits(h), "1 | notes | 2");
        assert_eq!(focused_kind(h), "notes");
    }
    // A row takes tabs only.
    let terminal = spot(h, 2, Spot::Middle);
    h.click(terminal, PointerButton::Primary);
    let row = h.in_list(&name);
    drop_note(h, row);
    assert_eq!(splits(h), "1 | notes | 2");
    assert_eq!(focused_kind(h), "terminal", "nothing happened");
}

/// A file editor has the keyboard, so Escape reaches the drag and ends it.
fn escape_over_a_file_editor(h: &mut Harness) {
    two_splits(h);
    h.key(Modifiers::COMMAND | Modifiers::ALT, Key::N);
    h.settle("a new file", |p| p.panes.len() == 4);
    assert_eq!(splits(h), "1 2 | 3 editor");

    let (from, to) = (row(h, "t1"), spot(h, 2, Spot::Left));
    h.drag_and_hold(from, to);
    h.record("a tab held over an edge, from an editor");
    h.key(Modifiers::NONE, Key::Escape);
    h.record("Escape");
    h.button(PointerButton::Primary, false);
    assert_eq!(splits(h), "1 2 | 3 editor", "nothing moved");
}

/// Beyond the edge of every window.
pub(super) const OUTSIDE: Pos2 = Pos2::new(1500.0, 400.0);

/// The system keeps the pointer in the window a drag began in, so a tab let
/// go over another window arrives as one let go outside this one.
fn a_tab_let_go_outside_the_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.card_menu("beta", "Open in new window");
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.focus_window(2);
    h.key(CHORD, Key::N);
    h.settle("its terminal", |p| p.sessions.len() == 2);
    h.focus_window(1);

    let before = (splits(h), h.probe().extra_windows);
    let name = h.name_of(1);
    let from = h.in_list(&name);
    h.drag_and_hold(from, OUTSIDE);
    h.record("a tab held beyond the window's edge");
    h.button(PointerButton::Primary, false);
    assert_eq!(
        (splits(h), h.probe().extra_windows),
        before,
        "nothing moved"
    );
    h.record("let go there");
}

/// A workspace card let go outside the window opens a window of its own.
fn a_workspace_let_go_outside_the_window(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let card = h.in_cards("beta");
    h.drag(card, OUTSIDE);
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    h.record("opened in its own window");
}

/// A workspace card dragged out opens in a window of its own.
fn a_workspace_out_of_the_list(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);

    // Onto a pane: nothing takes it there but a new window.
    let card = h.in_cards("beta");
    let to = spot(h, 1, Spot::Right);
    h.drag_and_hold(card, to);
    h.record("a workspace held over a pane");
    h.button(PointerButton::Primary, false);
    h.settle("a window for beta", |p| p.extra_windows.len() == 1);
    assert_eq!(splits(h), "1");
    h.record("opened in its own window");
}

/// Files and folders from the system onto a terminal, a file pane and
/// elsewhere.
fn files_from_the_system(h: &mut Harness) {
    let note = h.write_file("my notes.txt", "hello");
    let other = h.write_file("other.txt", "other");
    let binary = h.work().join("data.bin");
    let folder = h.work().join("project");
    std::fs::write(&binary, [0u8, 159, 146, 150]).expect("a file");
    std::fs::create_dir_all(&folder).expect("a folder");
    h.start_in_alpha();

    let terminal = spot(h, 1, Spot::Middle);
    h.hold_files(terminal, std::slice::from_ref(&note));
    h.record("a file held over a terminal");
    h.drop_files(terminal, &[note.clone(), other.clone()]);
    let quoted = format!("'{}' {}", note.display(), other.display());
    assert_eq!(
        String::from_utf8(h.typed(1)).expect("text").trim_end(),
        quoted
    );
    h.record("its path pasted");

    let elsewhere = Pos2::new(600.0, 14.0);
    h.hold_files(elsewhere, std::slice::from_ref(&note));
    h.record("a file held over the title bar");
    h.drop_files(elsewhere, &[note, binary]);
    h.settle("the text file opened", |p| p.panes.len() == 2);
    h.record("opened, and the binary file left out");

    let editor = Pos2::new(600.0, 400.0);
    h.drop_files(editor, &[other]);
    h.settle("opened too", |p| p.panes.len() == 3);
    h.drop_files(elsewhere, &[folder]);
    h.settle("the folder asks", |p| p.dialog("open folders"));
    h.record("a folder asks how to open");
    h.key(Modifiers::NONE, Key::Escape);
}
