//! A config folder left by an older version: it opens to what that version
//! showed, and saving it again keeps what it held. Also chords the person
//! bound themselves.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use egui::{vec2, Key, Modifiers, PointerButton};

use crate::app::testkit::{Area, Fold, Harness, Panels, Scenario};
use crate::shortcuts::AppAction;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Restore,
        &[
            ("from_0_23", from_0_23),
            ("from_0_24", from_0_24),
            ("from_0_25", from_0_25),
            ("chords_of_your_own", chords_of_your_own),
        ],
    )
}

/// The files the fixture folders work on: what the editor tab holds.
fn work_folders(h: &mut Harness) {
    h.write_file(
        "alpha/plan.txt",
        "first line of the plan\nsecond line of the plan\n",
    );
    h.write_file("alpha/draft.txt", "a draft\n");
    h.write_file("beta/linked.md", "a note of beta\n");
}

fn saved_json(h: &Harness, name: &str) -> Value {
    let text = h
        .data_file_text(name)
        .unwrap_or_else(|| panic!("no {name}"));
    serde_json::from_str(&text).expect("JSON")
}

/// Each leaf of `value` by its path, such as `panes.0.zoom`.
fn leaves(value: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
    let under = |key: &str| match path {
        "" => key.to_owned(),
        _ => format!("{path}.{key}"),
    };
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            for (key, field) in fields {
                leaves(field, &under(key), out);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            for (at, item) in items.iter().enumerate() {
                leaves(item, &under(&at.to_string()), out);
            }
        }
        leaf => {
            out.insert(path.to_owned(), leaf.clone());
        }
    }
}

fn differences(old: &Value, new: &Value) -> Vec<String> {
    let (mut a, mut b) = (BTreeMap::new(), BTreeMap::new());
    leaves(old, "", &mut a);
    leaves(new, "", &mut b);
    let mut paths: Vec<&String> = a.keys().chain(b.keys()).collect();
    paths.sort_unstable();
    paths.dedup();
    let show = |v: Option<&Value>| v.map_or("absent".into(), Value::to_string);
    paths
        .into_iter()
        .filter(|path| a.get(*path) != b.get(*path))
        .map(|path| format!("{path}: {} -> {}", show(a.get(path)), show(b.get(path))))
        .collect()
}

fn from_0_23(h: &mut Harness) {
    // 0.23 had no sorts yet: today's file says the lists are sorted as they
    // were then.
    let auto = [
        "session_sort",
        "window_nav_orders.0.session_sort",
        "window_nav_orders.0.workspace_sort",
        "workspace_sort",
    ]
    .map(|path| (path, json!("auto")));
    open_old(h, "0.23", RIGHT_WIDTHS_0_23, &auto);
}

fn from_0_24(h: &mut Harness) {
    open_old(h, "0.24", RIGHT_WIDTHS, &[]);
}

fn from_0_25(h: &mut Harness) {
    open_old(h, "0.25", RIGHT_WIDTHS, &[]);
}

/// The panes of `session.json` with each terminal's session written into it,
/// running or still waiting, so that the two can be compared. Gives each
/// terminal pane's saved output beside them.
fn settled(mut file: Value, output: impl Fn(&str) -> String) -> (Value, Vec<(usize, String)>) {
    let sessions = file["sessions"].take();
    let mut outputs = Vec::new();
    for (at, pane) in file["panes"]
        .as_array_mut()
        .expect("panes")
        .iter_mut()
        .enumerate()
    {
        let content = &pane["content"];
        let mut terminal = if let Some(index) = content["Terminal"]["session_index"].as_u64() {
            sessions[index as usize].clone()
        } else if content["DeferredTerminal"].is_object() {
            content["DeferredTerminal"].clone()
        } else {
            continue;
        };
        let fields = terminal.as_object_mut().expect("a table");
        if let Some(name) = fields.remove("scrollback_file") {
            outputs.push((at, output(name.as_str().expect("a name"))));
        }
        // Only running sessions have this one; absent and null are the same.
        if fields.get("claude_session_id") == Some(&Value::Null) {
            fields.remove("claude_session_id");
        }
        pane["content"] = json!({ "a terminal": terminal });
    }
    if let Some(at) = file["active_session_index"].as_u64() {
        file["active_session_index"] = sessions[at as usize]["title"].clone();
    }
    // Saved from a hash map, so in any order.
    let groups = file["group_layout"]["groups"]
        .as_array_mut()
        .expect("groups");
    groups.sort_by_key(|group| group["id"].as_u64());
    file.as_object_mut().expect("a table").remove("sessions");
    (file, outputs)
}

/// What the app writes itself. The harness writes its files on one line.
const WRITTEN_BY_THE_APP: [&str; 4] = [
    "session.json",
    "settings.json",
    "windows.json",
    "workspaces.json",
];

/// Versions up to 0.25 kept one set of splits for every window. Beta's tab
/// (6) goes from the main window's second split into one of its own window,
/// and that split shows the tab used last of those it has left.
const TAB_INTO_ITS_WINDOW: [&str; 12] = [
    "group_layout.groups.1.active_pane_index: 6 -> 3",
    "group_layout.groups.1.pane_indices.3: 6 -> absent",
    "group_layout.next_group_id: 3 -> 4",
    "window_nav_orders.0.group_layout.focused_group_id: absent -> 3",
    "window_nav_orders.0.group_layout.groups.0.active_pane_index: absent -> 6",
    "window_nav_orders.0.group_layout.groups.0.id: absent -> 3",
    "window_nav_orders.0.group_layout.groups.0.info_bar: absent -> null",
    "window_nav_orders.0.group_layout.groups.0.pane_indices.0: absent -> 6",
    "window_nav_orders.0.group_layout.layout.Leaf.group_id: absent -> 3",
    "window_nav_orders.0.group_layout.next_group_id: absent -> 4",
    "window_nav_orders.0.group_layout.next_split_id: absent -> 2",
    "window_nav_orders.0.shows.Workspace: absent -> 2",
];

/// What is kept of a file's text on disk beside the text in its tab, so that
/// a save never destroys what the tab has not shown: a file as it was read,
/// and one with edits that the older version left.
const TEXT_ON_DISK: [&str; 4] = [
    "panes.3.content.FileEditor.saved_text_hash: absent -> 8621962155085618698",
    "panes.3.content.FileEditor.unseen_file_text: absent -> false",
    "panes.5.content.FileEditor.saved_text_hash: absent -> 15732855532823489821",
    "panes.5.content.FileEditor.unseen_file_text: absent -> true",
];

/// Checks that what is saved now holds what the old version saved. `new` are
/// the fields only today's version writes, with the values it gives them.
fn assert_kept(h: &Harness, version: &str, new: &[(&str, Value)]) {
    for name in WRITTEN_BY_THE_APP {
        let text = h.data_file_text(name).unwrap_or_default();
        assert!(text.contains('\n'), "{name} was not written by the app");
    }
    let old = h.fixture_json(version, "session.json");
    let (old, old_output) = settled(old, |name| h.fixture_scrollback(version, name));
    let now = saved_json(h, "session.json");
    let (now, now_output) = settled(now, |name| h.scrollback_text(name));
    let mut found = differences(&old, &now);
    // The fields that may differ, all there are:
    // the pane in front is stamped again when it is shown.
    found.retain(|line| !line.starts_with("panes.1.last_active_at: "));
    let added = new
        .iter()
        .map(|(path, value)| format!("{path}: absent -> {value}"));
    let mut expected: Vec<String> = added.collect();
    expected.extend(TAB_INTO_ITS_WINDOW.map(str::to_owned));
    expected.extend(TEXT_ON_DISK.map(str::to_owned));
    expected.sort();
    found.sort();
    assert_eq!(found, expected, "session.json");
    // Each terminal's output is all still there, also where more follows it.
    assert_eq!(now_output.len(), old_output.len());
    for ((at, now), (was_at, was)) in now_output.iter().zip(&old_output) {
        assert_eq!(at, was_at);
        assert!(
            now.starts_with(was.trim_end()),
            "pane {at}: {now:?} after {was:?}"
        );
    }
    for name in ["notes/links.json", "windows.json", "workspaces.json"] {
        let old = h.fixture_json(version, name);
        assert_eq!(differences(&old, &saved_json(h, name)), [""; 0], "{name}");
    }
    let mut settings = differences(
        &h.fixture_json(version, "settings.json"),
        &saved_json(h, "settings.json"),
    );
    // When a new version was last looked for.
    settings.retain(|line| !line.starts_with("last_update_check: "));
    // The one the scenario changed, so that the app had to write the file.
    assert_eq!(settings, ["show_tab_bar: true -> false"], "settings.json");
    assert_eq!(
        h.data_file_text("notes/alpha.md").as_deref(),
        Some("# Alpha\n\n- ship it\n")
    );
}

/// What each version saved as the widths of the two right panels, the main
/// window's first: 0.23 left both a point narrower than they were set.
const RIGHT_WIDTHS_0_23: [f32; 2] = [339.0, 259.0];
const RIGHT_WIDTHS: [f32; 2] = [340.0, 260.0];

/// The panels as the fixtures have them: the main window's, then the second
/// one's.
fn assert_panels(h: &mut Harness, right_widths: [f32; 2]) {
    let fold = |ratio, collapsed| Fold { ratio, collapsed };
    let main = Panels {
        size: vec2(1280.0, 800.0),
        workspaces: fold(0.45, false),
        notes: fold(0.6, false),
        notes_preview: false,
        left_width: 220.0,
        right_width: right_widths[0],
    };
    let second = Panels {
        size: vec2(1000.0, 700.0),
        workspaces: fold(0.5, true),
        notes: fold(0.55, true),
        notes_preview: true,
        left_width: 210.0,
        right_width: right_widths[1],
    };
    assert_eq!(h.probe().panels, [main, second]);
}

/// The main window's workspace cards are as they were left, beta first,
/// which neither their names nor their use would give.
fn assert_workspaces_as_ordered(h: &mut Harness) {
    let heading = h.find_text("Workspaces (2)").max.y;
    let mut top_of = |name: &str| {
        let below = h.texts(name).into_iter().filter(|r| r.min.y > heading);
        below.map(|r| r.min.y).fold(f32::INFINITY, f32::min)
    };
    let (beta, alpha) = (top_of("beta"), top_of("alpha"));
    assert!(beta < alpha, "beta at {beta}, alpha at {alpha}");
}

/// Opens the folder `version` left, checks that it shows and keeps what that
/// version had, then looks at every tab and at the linked note.
fn open_old(h: &mut Harness, version: &str, right_widths: [f32; 2], new: &[(&str, Value)]) {
    work_folders(h);
    h.config_fixture(version);
    h.start();
    h.settle("both windows", |p| p.extra_windows.len() == 1);
    let p = h.probe();
    let tabs: Vec<(&str, &str, bool)> = p
        .panes
        .iter()
        .map(|p| (p.kind, p.label.as_str(), p.unsaved))
        .collect();
    assert_eq!(
        tabs,
        [
            ("waiting terminal", "one", false),
            ("terminal", "two", false),
            ("waiting terminal", "three", false),
            ("editor", "plan.txt", false),
            ("notes", "Notes \u{b7} alpha", false),
            ("editor", "* draft.txt", true),
            ("terminal", "four", false),
        ]
    );
    assert_eq!(p.layout, "(1 | 2 at 0.35)");
    let splits: Vec<(Vec<u32>, Option<u32>)> = p
        .splits
        .iter()
        .map(|s| (s.panes.clone(), s.shows))
        .collect();
    assert_eq!(splits, [(vec![0, 1, 5], Some(1)), (vec![2, 3, 4], Some(3))]);
    assert_eq!((p.focused_pane, p.focused_split), (Some(1), 1));
    assert_eq!(p.panes[1].labels, [1]);
    assert_eq!(p.extra_windows, [("beta".to_owned(), Some(6))]);
    assert_panels(h, right_widths);
    // The second window has the focus, as the one opened last.
    h.focus_window(1);
    assert_workspaces_as_ordered(h);
    assert!(
        h.probe().shows("ship it"),
        "alpha's note, read from its file"
    );
    h.record("opened");

    // A setting changed in the app, so that the app writes the file.
    h.press_shortcut(AppAction::ToggleTabBar);
    h.quit();
    assert_kept(h, version, new);

    h.open_again();
    h.settle("both windows again", |p| p.extra_windows.len() == 1);
    assert_panels(h, right_widths);
    h.focus_window(2);
    // Its arrow: the lower of the two, under the workspaces'.
    let notes_arrow = h.texts("\u{25b6}").pop().expect("folded").center();
    h.click(notes_arrow, PointerButton::Primary);
    h.settle("the linked note", |p| p.shows("a note of beta"));
    h.record("the second window's notes unfolded");
    let preview = h.find_text("\u{1f441}").center();
    h.click(preview, PointerButton::Primary);
    let text = h.find_text("a note of beta").center();
    h.click(text, PointerButton::Primary);
    h.type_text("typed here ");
    let linked = h.work().join("beta/linked.md");
    h.settle("the linked file written", |_| {
        std::fs::read_to_string(&linked).is_ok_and(|text| text.contains("typed here"))
    });

    h.close_window();
    h.settle("one window", |p| p.extra_windows.is_empty());
    let plan = h.in_list("plan.txt");
    h.click(plan, PointerButton::Primary);
    assert!(h.probe().shows("150%"), "its zoom");
    assert!(h.probe().shows("second line of the plan"));
    h.record("the file, as large as it was left");
    let draft = h.in_list("* draft.txt");
    h.click(draft, PointerButton::Primary);
    assert!(h.probe().shows("and what no file holds yet"));
    let on_disk = std::fs::read_to_string(h.work().join("alpha/draft.txt"));
    assert_eq!(on_disk.expect("readable"), "a draft\n");
    h.record("the edits no file holds, still in their tab");
    for name in ["one", "three"] {
        let row = h.in_list(name);
        h.click(row, PointerButton::Primary);
        let output = format!("{name} was here");
        h.settle("its terminal and what it had said", |p| p.shows(&output));
    }
    h.record("the waiting terminals, started by being shown");
    assert_eq!(h.probe().sessions.len(), 4);
}

/// The chords of `tests/fixtures/config/custom-keys`, each taken from another
/// action, from a terminal, an editor and a dialog.
const SPLIT_SIDE_BY_SIDE: Key = Key::Minus;
const SPLIT_STACKED: Key = Key::Backslash;
const NEW_TAB: Key = Key::E;
const PALETTE: Key = Key::N;

fn chord(h: &mut Harness, key: Key) {
    h.key(Modifiers::COMMAND | Modifiers::SHIFT, key);
}

fn chords_of_your_own(h: &mut Harness) {
    h.config_fixture("custom-keys");
    h.write_file("alpha/plan.txt", "a plan\n");
    h.start_in_alpha();

    // From a terminal.
    chord(h, SPLIT_SIDE_BY_SIDE);
    h.settle("a split", |p| p.sessions.len() == 2);
    assert_eq!(h.probe().layout, "(1 | 2 at 0.50)");
    chord(h, SPLIT_STACKED);
    h.settle("another", |p| p.sessions.len() == 3);
    assert_eq!(h.probe().layout, "(1 | (2 / 3 at 0.50) at 0.50)");
    chord(h, NEW_TAB);
    h.settle("a tab", |p| p.sessions.len() == 4);
    let p = h.probe();
    assert!(p.right_panel, "the chord it had before is not its own now");
    assert_eq!(p.splits.len(), 3);
    chord(h, PALETTE);
    assert!(h.dialog_open("palette"));
    assert_eq!(h.probe().sessions.len(), 4, "and opens no tab");
    h.record("the palette, by the chord that opened tabs before");
    h.escape();
    for session in 1..=4 {
        assert_eq!(h.typed(session), b"", "a chord reached shell {session}");
    }

    // From an editor.
    let entry = h.in_panel("\u{2261} plan.txt");
    h.double_click(entry);
    h.settle("the file", |p| p.shows("a plan"));
    chord(h, SPLIT_SIDE_BY_SIDE);
    h.settle("a split from the editor", |p| p.splits.len() == 4);
    let editor = h.in_list("plan.txt");
    h.click(editor, PointerButton::Primary);
    chord(h, NEW_TAB);
    h.settle("a tab from the editor", |p| p.sessions.len() == 6);
    let editor = h.in_list("plan.txt");
    h.click(editor, PointerButton::Primary);
    chord(h, PALETTE);
    assert!(h.dialog_open("palette"));
    h.escape();
    assert_eq!(h.front(), "plan.txt");
    h.record("split and a tab added from the editor");

    // From a dialog: what works over it does, a split does not.
    h.press_shortcut(AppAction::OpenSettings);
    let (tabs, splits) = (h.probe().panes.len(), h.probe().splits.len());
    chord(h, SPLIT_SIDE_BY_SIDE);
    chord(h, SPLIT_STACKED);
    let p = h.probe();
    assert_eq!((p.panes.len(), p.splits.len()), (tabs, splits));
    chord(h, PALETTE);
    assert!(h.dialog_open("palette"), "the palette opens over Settings");
    h.record("the palette, asked for over Settings");
    h.escape();
    assert_eq!(
        h.probe().dialogs,
        ["settings"],
        "Escape shuts the one on top first"
    );
    h.escape();
    assert!(h.probe().dialogs.is_empty());
    h.press_shortcut(AppAction::OpenSettings);
    chord(h, NEW_TAB);
    h.settle("a tab behind the dialog", |p| p.panes.len() == tabs + 1);
    assert!(h.dialog_open("settings"));
    h.record("a tab opened behind Settings");
}
