//! Workspaces: switching between their cards, collapsing, sorting and
//! filtering them, editing, deleting and saving folders as workspaces.

use egui::{vec2, Key, Modifiers, PointerButton, Pos2};

use crate::app::testkit::{Area, Harness, Scenario};
use crate::app::workspace_colors::PRESET_COLORS;
use crate::theme;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Workspaces,
        &[
            ("switching_between_workspaces", switching_between_workspaces),
            ("collapsing_the_cards", collapsing_the_cards),
            ("the_line_over_the_cards", the_line_over_the_cards),
            ("cards_that_move_up", cards_that_move_up),
            ("sorting_and_filtering_cards", sorting_and_filtering_cards),
            ("editing_a_workspace", editing_a_workspace),
            ("deleting_a_workspace", deleting_a_workspace),
            (
                "saving_a_folder_as_a_workspace",
                saving_a_folder_as_a_workspace,
            ),
            (
                "opening_folders_as_workspaces",
                opening_folders_as_workspaces,
            ),
        ],
    )
}

/// The button of the menu of sorts.
const SORT: &str = "\u{21c5}";

/// How far the line over the cards is dragged.
const DRAGGED: f32 = 60.0;

const CHORD: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// The workspace new tabs go to.
fn active(h: &mut Harness) -> Option<String> {
    h.probe().active_workspace
}

/// Clicks the card of the workspace `name`.
fn switch_to(h: &mut Harness, name: &str) {
    let card = h.in_cards(name);
    h.click(card, PointerButton::Primary);
}

fn switching_between_workspaces(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    h.record("three workspaces, a terminal in the first");

    switch_to(h, "beta");
    h.settle("a terminal for beta", |p| p.sessions.len() == 2);
    assert_eq!(active(h).as_deref(), Some("beta"));
    assert!(h.probe().sessions[1].cwd.ends_with("beta"));
    h.record("a card without tabs opens one in its folder");

    h.key(CHORD, Key::PageDown);
    h.settle("a terminal for gamma", |p| p.sessions.len() == 3);
    assert_eq!(active(h).as_deref(), Some("gamma"), "the next one");
    h.key(CHORD, Key::PageUp);
    assert_eq!(active(h).as_deref(), Some("beta"));
    assert_eq!(h.probe().focused_pane, Some(h.probe().panes[1].id));
    h.key(CHORD, Key::PageUp);
    assert_eq!(active(h).as_deref(), Some("alpha"));
    h.key(CHORD, Key::PageUp);
    assert_eq!(active(h).as_deref(), Some("gamma"), "round to the last");

    switch_to(h, "alpha");
    assert_eq!(h.probe().focused_pane, Some(h.probe().panes[0].id));
    assert_eq!(h.probe().sessions.len(), 3, "its tab was open");
    h.type_text("x");
    assert_eq!(h.typed(1), b"x", "and it has the keyboard");
    h.record("back in alpha");

    h.card_menu("beta", "Close all sessions");
    assert!(!h.probe().dialog("close all"), "one saved tab just closes");
    let p = h.probe();
    let left: Vec<_> = p.panes.iter().map(|p| p.workspace.as_deref()).collect();
    assert_eq!(left, [Some("alpha"), Some("gamma")]);
    assert_eq!(p.workspaces, ["alpha", "beta", "gamma"]);
}

fn collapsing_the_cards(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    let arrow = h.in_cards("\u{25bc}");
    h.click(arrow, PointerButton::Primary);
    assert!(h.texts("beta").is_empty(), "no cards");
    h.record("the cards collapsed");
    h.restart();
    h.settle("the app again", |p| p.sessions.len() == 1);
    let arrow = h.find_text("\u{25b6}").center();
    h.click(arrow, PointerButton::Primary);
    assert_eq!(h.cards_of(&["alpha", "beta"]), ["alpha", "beta"]);
}

/// The line between the sessions and the cards: down for more sessions, up
/// for more cards.
fn the_line_over_the_cards(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let header = h.on_screen_starting("Workspaces");
    let line = header - vec2(0.0, (theme::HEADER_H + theme::PANEL_DIV_H) / 2.0);
    let before = h.probe().panels[0].workspaces.ratio;
    h.drag(line, line + vec2(0.0, DRAGGED));
    let shorter = h.probe().panels[0].workspaces.ratio;
    assert!(shorter < before, "{before} to {shorter}");
    h.record("dragged down, fewer cards' room");
    let line = line + vec2(0.0, DRAGGED);
    h.drag(line, line - vec2(0.0, 2.0 * DRAGGED));
    let taller = h.probe().panels[0].workspaces.ratio;
    assert!(taller > before, "{before} to {taller}");
    h.record("dragged up, more room for cards");
}

/// With one row kept in place, a card switched to from below moves up, once
/// the pointer has left the list.
fn cards_that_move_up(h: &mut Harness) {
    h.setting("workspace_stable_rows", 1);
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let names = ["alpha", "beta", "gamma"];
    assert_eq!(h.cards_of(&names), names);
    switch_to(h, "gamma");
    h.settle("a terminal for gamma", |p| p.sessions.len() == 2);
    assert_eq!(h.cards_of(&names), names, "held under the pointer");
    h.record("held while the pointer is over the cards");
    h.move_to(Pos2::new(600.0, 400.0));
    assert_eq!(h.cards_of(&names), ["gamma", "alpha", "beta"]);
    h.record("moved once it left");
}

/// Two cards stay in place, so the order the app keeps, the order last
/// used and the order by name all differ.
fn sorting_and_filtering_cards(h: &mut Harness) {
    h.setting("workspace_stable_rows", 2);
    h.start_in_alpha_beside(&["beta", "gamma"]);
    let names = ["alpha", "beta", "gamma"];
    switch_to(h, "gamma");
    h.settle("a terminal for gamma", |p| p.sessions.len() == 2);
    switch_to(h, "alpha");
    h.move_to(Pos2::new(600.0, 400.0));
    assert_eq!(h.cards_of(&names), ["gamma", "alpha", "beta"]);

    let menu = h.in_cards(SORT);
    h.click(menu, PointerButton::Primary);
    h.record("the menu of sorts");
    h.click_text("Name");
    assert_eq!(h.cards_of(&names), names);
    h.record("by name");
    h.choose(menu, "Time");
    assert_eq!(h.cards_of(&names), ["alpha", "gamma", "beta"]);
    h.record("by the time last used");
    h.choose(menu, "Auto");
    assert_eq!(h.cards_of(&names), ["gamma", "alpha", "beta"]);

    h.click_text("Filter workspaces\u{2026}");
    h.type_text("MM");
    assert_eq!(h.cards_of(&names), ["gamma"], "whatever the case");
    h.record("filtered to one");
    h.type_text("zz");
    assert!(h.cards_of(&names).is_empty());
    assert!(h.typed(1).is_empty(), "the box had the keyboard");
    assert!(h.typed(2).is_empty());
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.cards_of(&names).len(), 3);
    assert!(h.typed(1).is_empty(), "the Escape was the box's");

    let menu = h.in_cards(SORT);
    h.choose(menu, "Name");
    h.restart();
    h.settle("the app again", |p| p.running);
    assert_eq!(h.cards_of(&names), names, "the sort is kept");
}

const EMOJI_NAME: &str = "caf\u{e9} \u{1f680} \u{65e5}\u{672c}";

fn editing_a_workspace(h: &mut Harness) {
    h.data_file("notes/alpha.md", "# todo\n");
    h.start_in_alpha_beside(&["beta"]);
    let at = h.gear("alpha");
    h.click(at, PointerButton::Primary);
    assert!(h.probe().dialog("edit workspace"));
    h.record("a card's settings");

    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("beta");
    h.record("a name already taken");
    h.click_text("Save");
    assert!(h.probe().dialog("edit workspace"), "it can't be saved");
    // That click took the keyboard from the name box. An Enter in the box
    // saves nothing either, and leaves the keyboard there.
    let name_box = h.find_text("Name").left_bottom() + egui::vec2(50.0, 20.0);
    h.click(name_box, PointerButton::Primary);
    h.key(Modifiers::NONE, Key::Enter);
    assert!(h.probe().dialog("edit workspace"), "nor by Enter");

    h.key(Modifiers::COMMAND, Key::A);
    h.type_text(EMOJI_NAME);
    // Alpha's colour is none of the presets, so the custom swatch after
    // them is ticked: the first preset is eight swatches to its left.
    let step = theme::BTN_W + theme::SP_4;
    let ticked = h.find_text("\u{2713}").center();
    h.click(ticked - egui::vec2(8.0 * step, 0.0), PointerButton::Primary);
    h.record("an emoji name and another colour");
    h.click_text("Save");
    assert_eq!(h.probe().workspaces, [EMOJI_NAME, "beta"]);
    assert_eq!(h.probe().panes[0].workspace.as_deref(), Some(EMOJI_NAME));
    let saved = saved_workspaces(h);
    assert_eq!(saved[0].0, EMOJI_NAME);
    assert_eq!(saved[0].1, PRESET_COLORS[0]);
    // A note's file name keeps the letters and drops the rest.
    let note = h.data_file_text("notes/caf\u{e9}-\u{65e5}\u{672c}.md");
    assert_eq!(note.as_deref(), Some("# todo\n"));
    assert_eq!(h.data_file_text("notes/alpha.md"), None);
    h.record("saved under its new name and colour");

    for close in ["Escape", "Cancel"] {
        h.card_menu(EMOJI_NAME, "Edit workspace\u{2026}");
        h.key(Modifiers::COMMAND, Key::A);
        h.type_text("not this");
        match close {
            "Escape" => h.key(Modifiers::NONE, Key::Escape),
            _ => h.click_text(close),
        }
        assert!(!h.probe().dialog("edit workspace"));
        assert_eq!(h.probe().workspaces, [EMOJI_NAME, "beta"], "{close}");
    }

    h.card_menu(EMOJI_NAME, "Edit workspace\u{2026}");
    h.key(Modifiers::COMMAND, Key::A);
    h.type_text("alpha");
    h.key(Modifiers::NONE, Key::Enter);
    assert_eq!(h.probe().workspaces, ["alpha", "beta"], "Enter saves");
    assert!(h.typed(1).is_empty());
}

/// Each workspace's name and colour, as saved.
fn saved_workspaces(h: &mut Harness) -> Vec<(String, [u8; 3])> {
    let text = h.data_file_text("workspaces.json").expect("saved");
    let file: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let all = file["workspaces"].as_array().expect("a list").iter();
    all.map(|w| {
        let name = w["name"].as_str().expect("a name").to_owned();
        let color = serde_json::from_value(w["color"].clone()).expect("a colour");
        (name, color)
    })
    .collect()
}

fn deleting_a_workspace(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta", "gamma"]);
    switch_to(h, "beta");
    h.settle("a terminal for beta", |p| p.sessions.len() == 2);

    let at = h.gear("beta");
    h.click(at, PointerButton::Primary);
    h.click_text("Delete");
    h.record("asked whether to delete");
    h.click_text("Cancel");
    assert!(h.probe().dialog("edit workspace"), "back to the settings");
    h.click_text("Delete");
    h.click_text("Delete Workspace");
    assert_eq!(h.probe().workspaces, ["alpha", "gamma"]);
    assert_eq!(saved_workspaces(h).len(), 2);
    let p = h.probe();
    assert_eq!(p.sessions.len(), 2, "its terminal stays");
    assert_eq!(p.panes[1].workspace, None);
    assert_eq!(p.active_workspace, None);
    h.type_text("y");
    assert_eq!(h.typed(2), b"y", "and keeps the keyboard");
    h.record("its tab is under Other");

    switch_to(h, "alpha");
    let panes: Vec<u32> = h.probe().panes.iter().map(|p| p.id).collect();
    assert_eq!(h.probe().focused_pane, Some(panes[0]));
    let other = h.in_cards("Other");
    h.click(other, PointerButton::Primary);
    assert_eq!(h.probe().focused_pane, Some(panes[1]), "its tab again");
    assert_eq!(h.probe().sessions.len(), 2);
}

/// The + in the file panel, for a folder that is no workspace yet.
fn saving_a_folder_as_a_workspace(h: &mut Harness) {
    let project = h.work().join("project");
    std::fs::create_dir_all(&project).expect("a folder");
    h.start_in_alpha();
    assert!(
        h.texts("+").iter().all(|r| r.min.x < 1100.0),
        "alpha is one"
    );
    h.change_folder(1, &project);
    let plus = h.in_panel("+");
    h.click(plus, PointerButton::Primary);
    assert!(h.probe().dialog("new workspace"));
    h.record("asked for a name and a colour");
    h.key(Modifiers::NONE, Key::Escape);
    assert_eq!(h.probe().workspaces, ["alpha"]);

    h.click(plus, PointerButton::Primary);
    h.click_text("Save");
    assert_eq!(h.probe().workspaces, ["alpha", "project"]);
    assert_eq!(saved_workspaces(h)[1].0, "project");
    h.record("saved, and the terminal is in it");
}

const LONG_FOLDER: &str = "a folder whose name goes on and on well past the width of any card \
    or row of any dialog";
const EMOJI_FOLDER: &str = "\u{1f680} launch";

fn opening_folders_as_workspaces(h: &mut Harness) {
    let folders = [EMOJI_FOLDER, LONG_FOLDER].map(|name| {
        let path = h.work().join(name);
        std::fs::create_dir_all(&path).expect("a folder");
        path
    });
    h.start_in_alpha();
    let new = h.find_text("+ New \u{25be}").center();
    h.click(new, PointerButton::Primary);
    h.answer_picker(&folders);
    h.click_text("Open Folder\u{2026}");
    h.settle("the dialog", |p| p.dialog("open folders"));
    h.record("two folders picked");
    h.click_text("Open");
    h.settle("a terminal in each", |p| p.sessions.len() == 3);
    assert_eq!(h.probe().workspaces, ["alpha", EMOJI_FOLDER, LONG_FOLDER]);
    let sessions = h.probe().sessions;
    assert!(sessions[1].cwd.ends_with(EMOJI_FOLDER));
    assert!(sessions[2].cwd.ends_with(LONG_FOLDER));
    h.record("opened as workspaces");
}
