//! A config folder left by an older version: it opens to what that version
//! showed, and saving it again keeps what it held. Also chords the person
//! bound themselves.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use egui::{Key, Modifiers, PointerButton};

use crate::app::testkit::{Area, Harness, Scenario};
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
    std::fs::create_dir_all(h.work().join("beta")).expect("the folder can be made");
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
    open_old(h, "0.23", &auto);
}

fn from_0_24(h: &mut Harness) {
    open_old(h, "0.24", &[]);
}

fn from_0_25(h: &mut Harness) {
    open_old(h, "0.25", &[]);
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

/// Checks that what is saved now holds what the old version saved. `new` are
/// the fields only today's version writes, with the values it gives them.
fn assert_kept(h: &Harness, version: &str, new: &[(&str, Value)]) {
    let old = h.fixture_json(version, "session.json");
    let (old, old_output) = settled(old, |name| h.fixture_scrollback(version, name));
    let now = saved_json(h, "session.json");
    let (now, now_output) = settled(now, |name| h.scrollback_text(name));
    let mut found = differences(&old, &now);
    // The fields that may differ, all there are:
    // the pane in front is stamped again when it is shown.
    found.retain(|line| !line.starts_with("panes.1.last_active_at: "));
    let added: Vec<String> = new
        .iter()
        .map(|(path, value)| format!("{path}: absent -> {value}"))
        .collect();
    assert_eq!(found, added, "session.json");
    // Each terminal's output is all still there, also where more follows it.
    assert_eq!(now_output.len(), old_output.len());
    for ((at, now), (was_at, was)) in now_output.iter().zip(&old_output) {
        assert_eq!(at, was_at);
        assert!(
            now.starts_with(was.trim_end()),
            "pane {at}: {now:?} after {was:?}"
        );
    }
    for name in ["windows.json", "workspaces.json"] {
        let old = h.fixture_json(version, name);
        assert_eq!(differences(&old, &saved_json(h, name)), [""; 0], "{name}");
    }
    let mut settings = differences(
        &h.fixture_json(version, "settings.json"),
        &saved_json(h, "settings.json"),
    );
    // When a new version was last looked for.
    settings.retain(|line| !line.starts_with("last_update_check: "));
    assert_eq!(settings, [""; 0], "settings.json");
    assert_eq!(
        h.data_file_text("notes/alpha.md").as_deref(),
        Some("# Alpha\n\n- ship it\n")
    );
}

/// Opens the folder `version` left, checks that it shows and keeps what that
/// version had, then looks at every tab.
fn open_old(h: &mut Harness, version: &str, new: &[(&str, Value)]) {
    work_folders(h);
    h.config_fixture(version);
    h.start();
    h.settle("both windows", |p| p.extra_windows.len() == 1);
    let p = h.probe();
    let tabs: Vec<(&str, &str)> = p.panes.iter().map(|p| (p.kind, p.label.as_str())).collect();
    assert_eq!(
        tabs,
        [
            ("waiting terminal", "one"),
            ("terminal", "two"),
            ("waiting terminal", "three"),
            ("editor", "plan.txt"),
            ("notes", "Notes \u{b7} alpha"),
            ("terminal", "four"),
        ]
    );
    assert_eq!(p.layout, "(1 | 2 at 0.50)");
    let splits: Vec<(Vec<u32>, Option<u32>)> = p
        .splits
        .iter()
        .map(|s| (s.panes.clone(), s.shows))
        .collect();
    assert_eq!(splits, [(vec![0, 1], Some(1)), (vec![2, 3, 4, 5], Some(5))]);
    assert_eq!((p.focused_pane, p.focused_split), (Some(1), 1));
    assert_eq!(p.panes[1].labels, [1]);
    assert_eq!(p.extra_windows, [("beta".to_owned(), None)]);
    h.record("opened");
    h.focus_window(2);
    h.record("the second window");
    h.focus_window(1);

    h.close_window();
    h.click_text("Quit");
    h.settle("gone", |p| !p.running);
    assert_kept(h, version, new);

    h.open_again();
    h.settle("both windows again", |p| p.extra_windows.len() == 1);
    // With a second window open the main one's splits show that window's
    // tab (docs/restructure/bugs.md), so it is closed first.
    h.focus_window(2);
    h.close_window();
    h.settle("one window", |p| p.extra_windows.is_empty());
    let plan = h.in_list("plan.txt");
    h.click(plan, PointerButton::Primary);
    assert!(h.probe().shows("150%"), "its zoom");
    assert!(h.probe().shows("second line of the plan"));
    h.record("the file, as large as it was left");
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
    assert_eq!(h.typed(4), b"", "no chord reached the shell");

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
        ["palette"],
        "Escape shuts Settings first"
    );
    h.escape();
    assert!(h.probe().dialogs.is_empty());
    h.press_shortcut(AppAction::OpenSettings);
    chord(h, NEW_TAB);
    h.settle("a tab behind the dialog", |p| p.panes.len() == tabs + 1);
    assert!(h.dialog_open("settings"));
    h.record("a tab opened behind Settings");
}
