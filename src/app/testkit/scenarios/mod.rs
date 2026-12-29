//! Every scenario, by the area of the app it is about.

mod across_windows;
mod closing;
mod conflicts;
mod conflicts_more;
pub(super) mod coverage_of_features;
mod dialogs;
mod dialogs_more;
mod drag;
mod editor;
mod failures;
mod files;
mod finder_more;
mod frame_order;
mod git;
mod git_history;
mod git_menus;
mod git_steps;
mod keyboard;
mod keys_more;
mod layout;
mod leftovers;
mod limits;
mod markdown_preview;
mod menus;
mod menus_by_keyboard;
mod mouse_more;
mod notes;
mod panel_more;
mod panel_states;
mod panes_more;
mod rebound;
mod restore;
mod restore_more;
mod rows_more;
mod same_frame;
mod saved_by_hand;
mod saving_more;
mod search;
mod search_names;
mod search_switching;
mod session_list;
mod session_list_more;
mod settings;
mod settings_beyond;
mod settings_more;
mod smaller_views;
mod smoke;
mod splits;
mod tabs;
mod tabs_of_windows;
mod terminal;
mod terminal_edges;
mod terminal_heavy;
mod terminal_input;
mod terminal_more;
mod themes;
mod titlebar_more;
mod typing_after_an_answer;
mod typing_ahead;
mod typing_and_shortcuts;
mod unusual_text;
mod window_more;
mod windows;
mod workspaces;

use super::Scenario;

/// A terminal that says it is in no folder.
const NO_FOLDER: &[u8] = b"\x1b]7;file://\x07";

pub(super) fn all() -> Vec<Scenario> {
    [
        smoke::all(),
        closing::all(),
        restore::all(),
        restore_more::all(),
        saved_by_hand::all(),
        same_frame::all(),
        frame_order::all(),
        typing_ahead::all(),
        typing_after_an_answer::all(),
        typing_and_shortcuts::all(),
        saving_more::all(),
        failures::all(),
        layout::all(),
        leftovers::all(),
        limits::all(),
        finder_more::all(),
        git_menus::all(),
        rows_more::all(),
        settings_more::all(),
        conflicts_more::all(),
        titlebar_more::all(),
        markdown_preview::all(),
        terminal::all(),
        terminal_edges::all(),
        terminal_heavy::all(),
        terminal_input::all(),
        terminal_more::all(),
        unusual_text::all(),
        keys_more::all(),
        mouse_more::all(),
        panel_states::all(),
        window_more::all(),
        tabs::all(),
        splits::all(),
        smaller_views::all(),
        drag::all(),
        windows::all(),
        tabs_of_windows::all(),
        across_windows::all(),
        workspaces::all(),
        session_list::all(),
        session_list_more::all(),
        files::all(),
        editor::all(),
        notes::all(),
        panes_more::all(),
        panel_more::all(),
        rebound::all(),
        keyboard::all(),
        git::all(),
        git_history::all(),
        conflicts::all(),
        settings::all(),
        settings_beyond::all(),
        themes::all(),
        search::all(),
        search_names::all(),
        search_switching::all(),
        dialogs::all(),
        dialogs_more::all(),
        menus::all(),
        menus_by_keyboard::all(),
        super::gallery::scenarios(),
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name is the scratch folder's: two alike would wait for each other.
    #[test]
    fn every_scenario_has_a_name_of_its_own() {
        let mut names: Vec<_> = all().iter().map(|s| s.name).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        assert!(names.iter().all(|n| n.chars().all(plain)), "{names:?}");
    }
}
