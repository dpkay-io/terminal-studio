//! What the settings lead to: updating, the sheet of shortcuts, and a chord
//! of one's own for opening them.

use egui::{Key, Modifiers, PointerButton, Pos2};

use super::settings::{scroll_to_end, settings};
use crate::app::testkit::{Area, Harness, Scenario};
use crate::shortcuts::AppAction;
use crate::updater::UpdateStatus;

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Settings,
        &[
            ("updating_from_settings", updating),
            ("the_shortcut_sheet", the_shortcut_sheet),
            ("a_chord_of_your_own_that_was_taken", a_reused_chord),
        ],
    )
}

/// Every state the updater can be in, and what each button asks of it.
/// What was asked is kept until the next recorded step.
fn updating(h: &mut Harness) {
    const CHECK: &str = "updater: check for updates";
    const START: &str = "updater: start the update";
    const RESTART: &str = "updater: restart into the update";
    h.start_in_alpha();
    settings(h);
    scroll_to_end(h);
    h.click_text("Check for updates");
    assert_eq!(h.asked(), [CHECK]);
    h.update_status(UpdateStatus::Checking);
    h.record("checking");
    h.update_status(UpdateStatus::UpToDate);
    h.click_text("Check again");
    assert_eq!(h.asked(), [CHECK]);
    h.update_status(UpdateStatus::Error("no network".to_owned()));
    h.record("a check that failed");
    h.click_text("Retry");
    assert_eq!(h.asked(), [CHECK]);

    h.update_status(UpdateStatus::UpdateAvailable {
        version: "9.9.9".to_owned(),
        download_url: None,
    });
    h.record("a newer version, here and in the title bar");
    h.click_text("Update to v9.9.9");
    assert_eq!(h.asked(), [START]);
    h.escape();
    h.record("its pill in the title bar");
    h.click_text("Update v9.9.9");
    assert!(h.dialog_open("settings"), "the pill opens the settings");
    scroll_to_end(h);
    h.update_status(UpdateStatus::Downloading { progress_pct: 40.0 });
    h.record("downloading");
    // Only a Mac has an update that installs without a measure of it.
    #[cfg(target_os = "macos")]
    {
        h.update_status(UpdateStatus::Installing {
            message: "Updating via Homebrew\u{2026}",
        });
        h.record("installing");
    }
    h.update_status(UpdateStatus::RestartRequired);
    assert_eq!(h.asked(), [RESTART], "it restarts by itself");
    h.record("installed, the restart that failed still on offer");
    h.click_text("Restart to finish update");
    assert_eq!(h.asked(), [RESTART]);
    h.escape();
    h.click_text("Restart to update");
    assert_eq!(h.asked(), [RESTART, RESTART]);
    assert!(!h.dialog_open("settings"));
}

const SHEET: &str = "Keyboard Shortcuts";

fn the_shortcut_sheet(h: &mut Harness) {
    h.start_in_alpha();
    h.press_shortcut(AppAction::ToggleShortcutHelp);
    assert!(h.dialog_open("shortcuts"));
    h.record("the sheet");
    h.escape();
    assert!(!h.dialog_open("shortcuts"));
    assert!(h.typed(1).is_empty(), "the shell did not get the Escape");
    h.click_text("\u{2328}");
    assert!(h.dialog_open("shortcuts"), "its button");
    let cross = h.in_dialog("\u{d7}");
    h.click(cross, PointerButton::Primary);
    assert!(!h.dialog_open("shortcuts"));
    assert_eq!(h.texts(SHEET).len(), 0);
    h.press_shortcut(AppAction::ToggleShortcutHelp);
    h.click(Pos2::new(5.0, 700.0), PointerButton::Primary);
    assert!(!h.dialog_open("shortcuts"), "a click outside");
    h.press_shortcut(AppAction::ToggleShortcutHelp);
    h.press_shortcut(AppAction::ToggleShortcutHelp);
    assert!(!h.dialog_open("shortcuts"), "the chord again");
}

/// Settings bound to the chord that finds a file.
const REBOUND: &str = r#"[{"action":"open_settings","ctrl":true,"shift":false,
    "alt":false,"key":"P"}]"#;

fn a_reused_chord(h: &mut Harness) {
    let chord = |h: &mut Harness| h.key(Modifiers::COMMAND, Key::P);
    h.data_file("keybindings.json", REBOUND);
    h.write_file("alpha/notes.txt", "text\n");
    h.start_in_alpha();

    chord(h);
    assert!(h.dialog_open("settings"), "from a terminal");
    assert!(!h.dialog_open("palette"), "and not the finder of files");
    h.record("the settings, by the chord that finds files");
    chord(h);
    assert!(!h.dialog_open("settings"), "from the dialog itself");
    assert!(h.typed(1).is_empty());

    let entry = h.in_panel("\u{2261} notes.txt");
    h.click(entry, PointerButton::Primary);
    h.settle("it in an editor", |p| p.shows("text"));
    let end = h.find_text("text").right_center() + egui::vec2(60.0, 0.0);
    h.click(end, PointerButton::Primary);
    chord(h);
    assert!(h.dialog_open("settings"), "from an editor");
    chord(h);
    assert!(!h.probe().panes[1].unsaved, "nothing typed into the file");
}
