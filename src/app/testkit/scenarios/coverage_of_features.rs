//! Every action, dialog, kind of pane, thing that can be dragged and place it
//! can be dropped must occur in some scenario. The runner asks [`missing`]
//! after it has run them all, about what they did
//! (`crate::app::testkit::features`), not about what they claim. The lists
//! come from `match`es without a wildcard, so a new variant does not compile
//! until it is listed here.

use std::collections::BTreeSet;

use crate::app::drag::{DragPayload, DropTarget};
use crate::app::pane::PaneContent;
use crate::shortcuts::AppAction;

/// Makes `$name`, which names a value, and `$all`, every name it can give.
macro_rules! kinds {
    ($name:ident, $all:ident, $kind:literal, $of:ty, { $($pattern:pat => $label:literal,)+ }) => {
        const $all: &[&str] = &[$(concat!($kind, ":", $label)),+];

        pub(in crate::app::testkit) fn $name(value: &$of) -> &'static str {
            match value {
                $($pattern => concat!($kind, ":", $label),)+
            }
        }
    };
}

kinds!(action, ACTIONS, "action", AppAction, {
    AppAction::ToggleLeftSidebar => "ToggleLeftSidebar",
    AppAction::ToggleRightSidebar => "ToggleRightSidebar",
    AppAction::ToggleTabBar => "ToggleTabBar",
    AppAction::FocusTerminal => "FocusTerminal",
    AppAction::NewTerminalTab => "NewTerminalTab",
    AppAction::NewFile => "NewFile",
    AppAction::CloseCurrentPane => "CloseCurrentPane",
    AppAction::SwitchToTab1 => "SwitchToTab1",
    AppAction::SwitchToTab2 => "SwitchToTab2",
    AppAction::SwitchToTab3 => "SwitchToTab3",
    AppAction::SwitchToTab4 => "SwitchToTab4",
    AppAction::SwitchToTab5 => "SwitchToTab5",
    AppAction::SwitchToTab6 => "SwitchToTab6",
    AppAction::SwitchToTab7 => "SwitchToTab7",
    AppAction::SwitchToTab8 => "SwitchToTab8",
    AppAction::SwitchToTab9 => "SwitchToTab9",
    AppAction::PreviousTab => "PreviousTab",
    AppAction::NextTab => "NextTab",
    AppAction::SwitchToLastSession => "SwitchToLastSession",
    AppAction::GoBack => "GoBack",
    AppAction::GoForward => "GoForward",
    AppAction::SplitHorizontal => "SplitHorizontal",
    AppAction::SplitVertical => "SplitVertical",
    AppAction::Unsplit => "Unsplit",
    AppAction::UnsplitAll => "UnsplitAll",
    AppAction::OpenSettings => "OpenSettings",
    AppAction::NextWorkspace => "NextWorkspace",
    AppAction::PrevWorkspace => "PrevWorkspace",
    AppAction::RightTabDirectory => "RightTabDirectory",
    AppAction::RightTabGitDiff => "RightTabGitDiff",
    AppAction::ToggleNotes => "ToggleNotes",
    AppAction::ToggleMarkdownPreview => "ToggleMarkdownPreview",
    AppAction::DuplicateSession => "DuplicateSession",
    AppAction::CopySelection => "CopySelection",
    AppAction::FocusSessionSearch => "FocusSessionSearch",
    AppAction::FocusFileSearch => "FocusFileSearch",
    AppAction::ToggleShortcutHelp => "ToggleShortcutHelp",
    AppAction::OpenQuickSwitcher => "OpenQuickSwitcher",
    AppAction::SearchTerminal => "SearchTerminal",
    AppAction::SearchAllSessions => "SearchAllSessions",
    AppAction::ZoomPane => "ZoomPane",
    AppAction::CommandPalette => "CommandPalette",
    AppAction::OpenFileFinder => "OpenFileFinder",
    AppAction::ReopenClosedSession => "ReopenClosedSession",
    AppAction::FocusNextGroup => "FocusNextGroup",
    AppAction::FocusPrevGroup => "FocusPrevGroup",
    AppAction::FocusGroupUp => "FocusGroupUp",
    AppAction::FocusGroupDown => "FocusGroupDown",
    AppAction::MoveTabToNextGroup => "MoveTabToNextGroup",
    AppAction::MoveTabToPrevGroup => "MoveTabToPrevGroup",
    AppAction::MoveTabToUpGroup => "MoveTabToUpGroup",
    AppAction::MoveTabToDownGroup => "MoveTabToDownGroup",
    AppAction::RevealInExplorer => "RevealInExplorer",
    AppAction::ToggleFullscreen => "ToggleFullscreen",
    AppAction::ZoomWindowIn => "ZoomWindowIn",
    AppAction::ZoomWindowOut => "ZoomWindowOut",
    AppAction::ZoomWindowReset => "ZoomWindowReset",
});

kinds!(pane, PANES, "pane", PaneContent, {
    PaneContent::Terminal(_) => "Terminal",
    PaneContent::DeferredTerminal { .. } => "DeferredTerminal",
    PaneContent::FileEditor(_) => "FileEditor",
    PaneContent::FileDiff(_) => "FileDiff",
    PaneContent::NoteEditor(_) => "NoteEditor",
    PaneContent::ConflictResolver(_) => "ConflictResolver",
});

kinds!(drag, DRAGS, "drag", DragPayload, {
    DragPayload::Tab(_) => "Tab",
    DragPayload::Session(_) => "Session",
    DragPayload::Workspace(_) => "Workspace",
    DragPayload::File(_) => "File",
    DragPayload::Diff(_) => "Diff",
    DragPayload::Note(_) => "Note",
});

kinds!(drop_at, DROPS, "drop", DropTarget, {
    DropTarget::TabBar(_) => "TabBar",
    DropTarget::PaneArea => "PaneArea",
    DropTarget::NewWindow => "NewWindow",
    DropTarget::GroupArea(_) => "GroupArea",
    DropTarget::GroupTabBar { .. } => "GroupTabBar",
    DropTarget::SplitEdge { .. } => "SplitEdge",
    DropTarget::NavRow { .. } => "NavRow",
});

/// Every dialog the probe can find open. It takes its names from here, one
/// for each thing it looks at.
pub(in crate::app::testkit) const DIALOGS: [&str; 22] = [
    "new workspace",
    "edit workspace",
    "open folders",
    "new label",
    "settings",
    "shortcuts",
    "switcher",
    "closed sessions",
    "palette",
    "search everywhere",
    "find in terminal",
    "find in text",
    "close all",
    "save changes",
    "replace file",
    "commit",
    "push",
    "stage all",
    "revert file",
    "delete file",
    "quit",
    "rename",
];

/// What the app has the code for and no user can bring about. A scenario that
/// does all the same is a reason to take it off this list.
const UNREACHABLE: [(&str, &str); 4] = [
    ("drag:Session", "nothing starts such a drag"),
    ("drop:TabBar", "nothing names it as where a drag is"),
    ("drop:PaneArea", "nothing names it as where a drag is"),
    (
        "dialog:stage all",
        "nothing asks for it: docs/restructure/bugs.md",
    ),
];

fn listed() -> Vec<String> {
    let dialogs = DIALOGS.iter().map(|name| format!("dialog:{name}"));
    [ACTIONS, PANES, DRAGS, DROPS]
        .concat()
        .into_iter()
        .map(str::to_owned)
        .chain(dialogs)
        .collect()
}

/// What is wrong with `seen`, what all the scenarios did together: nothing,
/// if the list is empty.
pub(in crate::app::testkit) fn missing(seen: &BTreeSet<String>) -> Vec<String> {
    let excused = |name: &str| UNREACHABLE.iter().find(|(n, _)| *n == name);
    let wrong = |name: String| match (seen.contains(&name), excused(&name)) {
        (false, None) => Some(format!("{name} occurs in no scenario")),
        (true, Some((_, why))) => Some(format!("{name} occurs, though listed as {why:?}")),
        _ => None,
    };
    listed().into_iter().filter_map(wrong).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn everything() -> BTreeSet<String> {
        let mut all: BTreeSet<String> = listed().into_iter().collect();
        for (name, _) in UNREACHABLE {
            assert!(all.remove(name), "{name} is not a feature");
        }
        all
    }

    #[test]
    fn a_feature_no_scenario_has_is_named() {
        let mut seen = everything();
        assert_eq!(missing(&seen), [""; 0]);
        for name in [
            "action:GoBack",
            "dialog:quit",
            "pane:FileDiff",
            "drop:NavRow",
        ] {
            assert!(seen.remove(name));
            assert_eq!(missing(&seen), [format!("{name} occurs in no scenario")]);
            seen.insert(name.to_owned());
        }
    }

    #[test]
    fn what_cannot_be_reached_must_not_turn_up() {
        let mut seen = everything();
        seen.insert("drag:Session".to_owned());
        assert_eq!(missing(&seen).len(), 1, "{:?}", missing(&seen));
    }

    #[test]
    fn the_names_are_those_of_the_values() {
        assert_eq!(action(&AppAction::GoBack), "action:GoBack");
        assert_eq!(pane(&PaneContent::Terminal(1)), "pane:Terminal");
        assert_eq!(drag(&DragPayload::Tab(1)), "drag:Tab");
        assert_eq!(drop_at(&DropTarget::NewWindow), "drop:NewWindow");
    }
}
