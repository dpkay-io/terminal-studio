//! The session list: its sorts, its filters, labels on its rows and the
//! search through every session.

use egui::{Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::SessionList,
        &[
            ("sorting_the_rows", sorting_the_rows),
            ("filtering_by_name", filtering_by_name),
            ("filtering_by_workspace", filtering_by_workspace),
            ("labelling_tabs", labelling_tabs),
            ("a_label_of_your_own", a_label_of_your_own),
            (
                "sorting_and_filtering_by_label",
                sorting_and_filtering_by_label,
            ),
            ("searching_every_session", searching_every_session),
        ],
    )
}

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);
/// A place outside the list, where its held rows move.
const AWAY: Pos2 = Pos2::new(600.0, 400.0);
const NAMES: [&str; 3] = ["apple", "banana", "cherry"];

/// The terminals "cherry" and "apple" in alpha, then "banana" in beta.
fn three_tabs(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let first = h.name_of(1);
    h.rename_tab(&first, "cherry");
    h.open_terminal();
    let second = h.name_of(2);
    h.rename_tab(&second, "apple");
    let card = h.in_cards("beta");
    h.click(card, PointerButton::Primary);
    h.settle("a terminal for beta", |p| p.sessions.len() == 3);
    let third = h.name_of(3);
    h.rename_tab(&third, "banana");
    h.move_to(AWAY);
}

/// The rows from the top.
fn rows(h: &mut Harness) -> Vec<String> {
    h.move_to(AWAY);
    h.rows_of(&NAMES)
}

fn pick_sort(h: &mut Harness, sort: &str) {
    let menu = h.in_list("\u{21c5}");
    h.choose(menu, sort);
}

/// Two rows stay in place, so the order the app keeps, the tabs' order in
/// the split and the order last used all differ.
fn sorting_the_rows(h: &mut Harness) {
    h.setting("nav_stable_rows", 2);
    three_tabs(h);
    assert_eq!(rows(h), ["banana", "cherry", "apple"], "a third moves up");

    let menu = h.in_list("\u{21c5}");
    h.click(menu, PointerButton::Primary);
    h.record("the menu of sorts");
    h.click_text("Name");
    assert_eq!(rows(h), NAMES);
    h.record("by name");
    pick_sort(h, "Time");
    assert_eq!(rows(h), ["banana", "apple", "cherry"]);
    h.record("by the time last used");
    pick_sort(h, "Splits");
    assert_eq!(rows(h), ["cherry", "apple", "banana"]);
    h.record("as the tabs stand in their split");
    pick_sort(h, "Workspace");
    assert_eq!(rows(h), ["cherry", "apple", "banana"]);
    let headed = ["alpha", "cherry", "apple", "beta", "banana"];
    assert_eq!(h.rows_of(&headed), headed);
    h.record("under their workspaces");
    pick_sort(h, "Auto");
    assert_eq!(rows(h), ["banana", "cherry", "apple"]);

    let row = h.in_list("apple");
    h.click(row, PointerButton::Primary);
    assert_eq!(h.rows_of(&NAMES), ["banana", "cherry", "apple"], "held");
    h.record("a row used from below is held under the pointer");
    assert_eq!(rows(h), ["apple", "banana", "cherry"]);
    h.record("and moves up once it leaves");

    // By name the rows would stand as Auto has them now.
    pick_sort(h, "Workspace");
    let by_workspace = ["apple", "cherry", "banana"];
    assert_eq!(rows(h), by_workspace);
    h.restart();
    h.settle("the app again", |p| p.panes.len() == 3);
    assert_eq!(rows(h), by_workspace, "the sort is kept");
}

fn filtering_by_name(h: &mut Harness) {
    three_tabs(h);
    h.click_text("Filter sessions\u{2026}");
    h.type_text("an");
    assert_eq!(rows(h), ["banana"]);
    h.record("the rows that match");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("chy");
    assert_eq!(rows(h), ["cherry"], "letters in order, with gaps");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("CHY");
    assert!(rows(h).is_empty(), "capitals match only capitals");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("zzz");
    assert!(rows(h).is_empty());
    h.record("nothing matches");
    assert!((1..=3).all(|s| h.typed(s).is_empty()));
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(rows(h).len(), 3);
    // The terminal gets that Escape too: see docs/restructure/bugs.md.
    assert_eq!(h.typed(3), b"\x1b");
}

/// Clicks the filter field that reads `current`.
fn open_filter(h: &mut Harness, current: &str) -> f32 {
    let field = h.in_list(current);
    h.click(field, PointerButton::Primary);
    field.y
}

/// Picks `entry` in the menu open under the field at `field_y`.
fn pick_under(h: &mut Harness, field_y: f32, entry: &str) {
    let found = h.texts(entry);
    let in_menu = |r: &&egui::Rect| r.min.y > field_y + 10.0 && r.max.y < 500.0 && r.max.x < 180.0;
    let below = found.iter().find(in_menu);
    let below = below.unwrap_or_else(|| panic!("no {entry} in the menu"));
    h.click(below.center(), PointerButton::Primary);
}

fn filtering_by_workspace(h: &mut Harness) {
    three_tabs(h);
    let field = open_filter(h, "All Workspaces");
    h.record("the menu of workspaces");
    pick_under(h, field, "beta");
    assert_eq!(rows(h), ["banana"]);
    h.record("only beta's tabs");

    let field = open_filter(h, "beta");
    pick_under(h, field, "Other");
    assert!(rows(h).is_empty());
    h.record("no tab is outside a workspace");

    let field = open_filter(h, "Other");
    pick_under(h, field, "alpha");
    assert_eq!(rows(h), ["cherry", "apple"]);
    let p = h.probe();
    let shown = p.focused_pane.and_then(|id| p.pane(id));
    assert_eq!(shown.and_then(|p| p.workspace.as_deref()), Some("alpha"));
    h.open_terminal();
    let p = h.probe();
    assert_eq!(p.panes[3].workspace.as_deref(), Some("alpha"));
    h.record("a new tab stays in view");

    h.click_text("\u{22ef}");
    h.click_text("Close Shown");
    h.record("asked about the tabs shown");
    h.click_text("Close All");
    let p = h.probe();
    let left: Vec<_> = p.panes.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(left, ["banana"]);
}

// The box before "Todo" is from another font, so drawn on its own.
const TODO: &str = "Todo";
const IN_PROGRESS: &str = "\u{25b6} In Progress";
const DONE: &str = "\u{2713} Done";
const BLOCKED: &str = "\u{2298} Blocked";
const READ_LATER: &str = "\u{21a9} Read Later";

/// Opens the labels of the row `name`.
fn labels_of(h: &mut Harness, name: &str) {
    let row = h.in_list(name);
    h.click(row, PointerButton::Secondary);
    h.click_text("Labels");
}

/// The labels on each pane, in pane order.
fn labelled(h: &mut Harness) -> Vec<Vec<u32>> {
    h.probe().panes.into_iter().map(|p| p.labels).collect()
}

fn labelling_tabs(h: &mut Harness) {
    three_tabs(h);
    labels_of(h, "apple");
    h.record("a row's labels");
    h.click_text(TODO);
    h.click_text(DONE);
    assert_eq!(labelled(h)[1], [0, 2]);
    h.record("two ticked, the menu still open");
    h.click_text(TODO);
    assert_eq!(labelled(h)[1], [2], "ticked again, taken off");
    for label in [TODO, IN_PROGRESS, BLOCKED, READ_LATER] {
        h.click_text(label);
    }
    let ticked = labelled(h)[1].clone();
    assert_eq!(ticked.len(), 5);
    h.click(AWAY, PointerButton::Primary);
    h.record("more than fit on the row");

    h.restart();
    h.settle("the app again", |p| p.panes.len() == 3);
    assert_eq!(labelled(h)[1], ticked, "the same ones");
}

fn a_label_of_your_own(h: &mut Harness) {
    three_tabs(h);
    labels_of(h, "apple");
    h.click_text("+ New label\u{2026}");
    assert!(h.probe().dialog("new label"));
    h.click_text("Cancel");
    assert!(!h.probe().dialog("new label"));
    assert_eq!(h.data_file_text("labels.json"), None);

    labels_of(h, "apple");
    h.click_text("+ New label\u{2026}");
    let name = h.find_text("Name:").right_center() + egui::vec2(30.0, 0.0);
    h.click(name, PointerButton::Primary);
    h.type_text("urgent \u{1f525}");
    h.click_text("\u{2605}");
    h.record("a new label named, with its icon");
    h.click_text("Create");
    assert_eq!(labelled(h)[1], [100]);
    let saved = h.data_file_text("labels.json").expect("saved");
    let saved: serde_json::Value = serde_json::from_str(&saved).expect("JSON");
    let last = saved["labels"].as_array().and_then(|all| all.last());
    let last = last.expect("a label");
    assert_eq!(last["name"], "urgent \u{1f525}");
    assert_eq!(last["icon"], "\u{2605}");
    assert!(h.typed(2).is_empty());
    h.record("it is on the row");

    h.restart();
    h.settle("the app again", |p| p.panes.len() == 3);
    assert_eq!(labelled(h)[1], [100]);
    labels_of(h, "apple");
    let entry = "urgent \u{1f525}";
    h.settle("its entry", |p| p.shows(entry));
    let row = h.find_text(entry).center().y;
    let ticks = h.texts("\u{2713}");
    let ticked = ticks.iter().any(|r| (r.center().y - row).abs() < 5.0);
    assert!(ticked, "still ticked: {ticks:?}");
}

fn sorting_and_filtering_by_label(h: &mut Harness) {
    three_tabs(h);
    for (row, labels) in [("apple", &[TODO][..]), ("banana", &[DONE, TODO])] {
        labels_of(h, row);
        for label in labels {
            h.click_text(label);
        }
        h.click(AWAY, PointerButton::Primary);
    }
    pick_sort(h, "Labels");
    h.move_to(AWAY);
    let every = h.every_row_of(&NAMES);
    assert_eq!(every, ["apple", "banana", "banana", "cherry"]);
    h.record("under each of their labels");
    pick_sort(h, "Auto");

    h.click_text("All Labels");
    h.record("the menu of the labels in use");
    assert!(h.texts(BLOCKED).is_empty());
    h.click_text(DONE);
    assert_eq!(rows(h), ["banana"]);
    h.record("only the tabs with that label");
}

fn searching_every_session(h: &mut Harness) {
    three_tabs(h);
    h.show(1, "the needle is here\r\n");
    h.show(3, "a needle and another needle\r\n");
    h.key(CHORD, Key::T);
    // The box does not take the keyboard by itself, so this goes to the
    // shell and Enter runs it: see docs/restructure/bugs.md.
    h.type_text("reboot");
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.typed(3), b"reboot\r");
    let open = h.texts("Search in all sessions\u{2026}").len();
    assert_eq!(open, 1, "and the search stays open");
    h.record("the search opened, the terminal still being typed in");
    search_for(h, "needle", "2 matches");
    h.record("a line from each session that has it");
    h.key(Modifiers::NONE, Key::Enter);
    let panes: Vec<u32> = h.probe().panes.iter().map(|p| p.id).collect();
    assert_eq!(h.probe().focused_pane, Some(panes[0]));
    assert!(!h.probe().shows("2 matches"), "and the search closes");
    h.record("Enter goes to the first match");

    h.key(CHORD, Key::T);
    search_for(h, "needle", "2 matches");
    h.key(Modifiers::NONE, Key::ArrowDown);
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().focused_pane, Some(panes[2]), "the second");

    h.key(CHORD, Key::T);
    search_for(h, "haystack", "No matches");
    h.key(Modifiers::NONE, Key::Escape);
    assert!(h.texts("Search in all sessions\u{2026}").is_empty());
    assert!(h.typed(1).is_empty() && h.typed(2).is_empty());
    // Only the Escape that closed the box, as from the filter boxes (see
    // docs/restructure/bugs.md).
    assert_eq!(h.typed(3), b"\x1b");
}

/// Clicks the search box, types `query` and waits for what it says.
fn search_for(h: &mut Harness, query: &str, status: &str) {
    h.click_text("Search in all sessions\u{2026}");
    h.type_text(query);
    h.settle(status, |p| p.shows(status));
}
