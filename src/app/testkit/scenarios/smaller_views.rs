//! What the smaller views show only now and then: the Open Folder dialog's
//! warnings and choices, the info bar's own unsplit entry and a finished
//! command on a tab of the tab bar.

use std::time::Duration;

use egui::{vec2, PointerButton, Pos2};

use super::session_list::{open_filter, pick_under};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::app::workspace_colors::PRESET_COLORS;
use crate::shortcuts::AppAction;
use crate::theme;

pub(super) fn all() -> Vec<Scenario> {
    let mut all = Scenario::list(
        Area::Dialogs,
        &[
            ("open_folder_taken_names_and_colours", one_folder_taken),
            ("open_folders_row_by_row", several_folders),
        ],
    );
    all.extend(Scenario::list(
        Area::Splits,
        &[
            ("unsplitting_from_the_bars_menu", unsplit_from_the_bar),
            ("a_split_too_narrow_for_any_button", too_narrow),
        ],
    ));
    all.extend(Scenario::list(
        Area::Tabs,
        &[
            ("a_command_finished_behind_on_the_tab_bar", finished_behind),
            (
                "a_tab_the_filter_hides_from_the_tab_bar",
                filtered_off_the_bar,
            ),
        ],
    ));
    all
}

/// The Open Folder dialog on `folders`, asked for through the system picker.
fn open_folder_dialog(h: &mut Harness, folders: &[&str]) {
    let picked: Vec<_> = folders
        .iter()
        .map(|name| {
            let path = h.work().join(name);
            std::fs::create_dir_all(&path).expect("the folder can't be made");
            path
        })
        .collect();
    let new = h.find_text("+ New \u{25be}").center();
    h.answer_picker(&picked);
    h.choose(new, "Open Folder\u{2026}");
    h.settle("the dialog", |p| p.dialog("open folders"));
}

/// The preset swatch `nth` of the row whose custom swatch ("+") is last on
/// screen.
fn swatch(h: &mut Harness, nth: usize) -> Pos2 {
    let step = theme::BTN_W + theme::SP_4;
    let custom = h.in_dialog("+");
    custom - vec2((PRESET_COLORS.len() - nth) as f32 * step, 0.0)
}

fn rename(h: &mut Harness, from: &str, to: &str) {
    let field = h.in_dialog(from);
    h.triple_click(field);
    h.type_text(to);
}

fn one_folder_taken(h: &mut Harness) {
    h.start_in_alpha();
    // A workspace in a preset colour (red), for the next one to clash with.
    open_folder_dialog(h, &["beta"]);
    h.enter();
    h.settle("beta saved", |p| p.workspaces == ["alpha", "beta"]);

    open_folder_dialog(h, &["gamma"]);
    rename(h, "gamma", "alpha");
    h.record("a name another workspace has");
    rename(h, "alpha", "delta");
    let taken = swatch(h, RED);
    h.click(taken, PointerButton::Primary);
    h.record("a colour another workspace has");
    // The one shell of every system that is no system's default here.
    let shell = h.in_dialog("Bash");
    h.click(shell, PointerButton::Primary);
    h.record("another shell chosen");
    let free = swatch(h, 1);
    h.click(free, PointerButton::Primary);
    h.enter();
    h.settle("opened by Enter", |p| p.workspaces.len() == 3);
    let opened = h.probe().sessions.last().map(|s| s.shell.clone());
    assert_eq!(opened.as_deref(), Some("bash"));
}

fn several_folders(h: &mut Harness) {
    h.start_in_alpha();
    open_folder_dialog(h, &["beta", "gamma"]);
    h.record("a row for each folder");
    rename(h, "gamma", "beta");
    h.record("two of one name");
    // The colour button stands before the name field.
    let name = h.texts("beta")[0];
    let button = Pos2::new(name.min.x - BEFORE_A_FIELD, name.center().y);
    h.click(button, PointerButton::Primary);
    h.record("the colours under the first row");
    let of_the_second = swatch(h, YELLOW);
    h.click(of_the_second, PointerButton::Primary);
    h.record("the second row's colour picked, which shuts them");
    assert!(h.texts("+").is_empty(), "shut");
    // A folder not saved as a workspace shows its name as text.
    let name = h.texts("beta")[0];
    let tick = Pos2::new(
        name.min.x - BEFORE_A_FIELD - TICK_TO_BUTTON,
        name.center().y,
    );
    h.click(tick, PointerButton::Primary);
    h.record("a row unticked");
}

/// The places of the presets picked for the folders beside "alpha".
const RED: usize = 7;
const YELLOW: usize = 6;

/// From the text of a row's name field to the middle of its colour button.
const BEFORE_A_FIELD: f32 = 24.0;

/// From the colour button to the tick before it.
const TICK_TO_BUTTON: f32 = 30.0;

fn unsplit_from_the_bar(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::SplitHorizontal);
    h.settle("two splits", |p| p.splits.len() == 2);
    let button = h.in_dialog("\u{22a1}");
    h.click(button, PointerButton::Secondary);
    h.record("the menu of the bar's button");
    let entry = h.in_dialog("Unsplit");
    h.click(entry, PointerButton::Primary);
    h.settle("one split", |p| p.splits.len() == 1);
    assert_eq!(h.probe().panes.len(), 2, "nothing closed");
    h.record("unsplit");
}

fn finished_behind(h: &mut Harness) {
    let alpha = h.workspace("alpha");
    h.setting("default_workspace_id", 1);
    h.start();
    h.press_shortcut(AppAction::ToggleTabBar);
    let first = h.name_of(1);
    h.rename_tab(&first, "build");
    h.open_terminal();
    let row = h.in_list("build");
    h.click(row, PointerButton::Primary);
    h.type_text("make");
    h.enter();
    let second = h.name_of(2);
    let row = h.in_list(&second);
    h.click(row, PointerButton::Primary);
    h.advance(Duration::from_secs(6));
    h.change_folder(1, &alpha);
    h.record("a command finished in the tab behind");
}

/// Halved again and again, the last split's bar has no room for a button.
fn too_narrow(h: &mut Harness) {
    h.start_in_alpha();
    for splits in 2..=HALVINGS + 1 {
        h.press_shortcut(AppAction::SplitHorizontal);
        h.settle("another split", |p| p.splits.len() == splits);
    }
    h.record("bars without a button");
}

const HALVINGS: usize = 6;

fn filtered_off_the_bar(h: &mut Harness) {
    h.start_in_alpha_beside(&["beta"]);
    h.press_shortcut(AppAction::ToggleTabBar);
    h.open_terminal();
    let beta = h.work().join("beta");
    h.change_folder(2, &beta);
    h.settle("it moved", |p| {
        p.panes[1].workspace.as_deref() == Some("beta")
    });
    let field = open_filter(h, "All Workspaces");
    pick_under(h, field, "alpha");
    h.record("only alpha's tab on the bar");
}
