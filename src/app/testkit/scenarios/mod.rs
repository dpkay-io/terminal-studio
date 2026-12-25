//! Every scenario, by the area of the app it is about.

mod conflicts;
mod drag;
mod editor;
mod files;
mod git;
mod git_history;
mod git_steps;
mod notes;
mod session_list;
mod smoke;
mod splits;
mod tabs;
mod terminal;
mod terminal_heavy;
mod unusual_text;
mod windows;
mod workspaces;

use super::Scenario;

pub(super) fn all() -> Vec<Scenario> {
    [
        smoke::all(),
        terminal::all(),
        terminal_heavy::all(),
        unusual_text::all(),
        tabs::all(),
        splits::all(),
        drag::all(),
        windows::all(),
        workspaces::all(),
        session_list::all(),
        files::all(),
        editor::all(),
        notes::all(),
        git::all(),
        git_history::all(),
        conflicts::all(),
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
