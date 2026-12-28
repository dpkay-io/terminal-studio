//! The notes header's file button (⚙): its hover text, its menu and what the
//! menu asks.

use std::path::{Path, PathBuf};

use super::{tone_color, NoteLinkAction, NotesHeaderInfo, ProblemLine};
use crate::theme;

/// The notes file button's icon.
pub(super) const FILE_ICON: &str = "\u{2699}";
const FILE_MENU_HEADING: &str = "Notes file";
const DEFAULT_FILE_LABEL: &str = "Default";
const DEFAULT_FILE_TIP: &str = "Keep these notes in Terminal Studio's notes folder. A linked \
                                file is left as it is.";
const PICK_EXISTING_LABEL: &str = "Choose a File\u{2026}";
const PICK_EXISTING_TIP: &str = "Keep these notes in a Markdown or text file of your own, such \
                                 as a page in an Obsidian vault. Its text and these notes are \
                                 merged; nothing is lost.";
const PICK_NEW_LABEL: &str = "Create a New File\u{2026}";
const PICK_NEW_TIP: &str = "Create a file for these notes wherever you like.";
const COPY_PATH_LABEL: &str = "Copy Path";
/// How wide the notes file menu is; a long file name is ellipsised to it.
const FILE_MENU_W: f32 = 240.0;

/// A file's name as shown in a header.
pub(super) fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The ⚙ tooltip: what is wrong, if anything, then which file the notes
/// are kept in.
fn file_button_tip(info: &NotesHeaderInfo, problem: Option<&ProblemLine>) -> String {
    let file = file_tip(info);
    match problem {
        Some(p) => format!("{}\n{}\n\n{file}", p.text, p.tip),
        None => file,
    }
}

/// Which file the notes are kept in.
fn file_tip(info: &NotesHeaderInfo) -> String {
    match &info.link {
        Some(path) => format!(
            "{FILE_MENU_HEADING}: {}\n{}\nEdits here and in other apps (Obsidian, \
             Notepad++\u{2026}) update each other.",
            file_label(path),
            path.display()
        ),
        None => format!(
            "{FILE_MENU_HEADING}: {DEFAULT_FILE_LABEL}, saved as you type.\nChoose a \
             Markdown or text file to edit these notes in other apps too."
        ),
    }
}

/// The ⚙ button and its menu. It takes the problem's colour while there
/// is one, else the accent while a file of the user's is linked.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
pub(super) fn file_button(
    ui: &mut egui::Ui,
    info: &NotesHeaderInfo,
    problem: Option<&ProblemLine>,
    actions: &mut Vec<NoteLinkAction>,
) {
    let t = theme::active();
    let color = match (problem, &info.link) {
        (Some(p), _) => tone_color(p.tone),
        (None, Some(_)) => t.accent,
        (None, None) => t.fg_muted,
    };
    let resp = ui
        .add(
            egui::Button::new(
                egui::RichText::new(FILE_ICON)
                    .size(theme::FONT_UI_MD)
                    .color(color),
            )
            .min_size(egui::vec2(theme::HEADER_H, theme::HEADER_H))
            .frame(false),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = crate::ui_kit::full_hover_text(resp, &file_button_tip(info, problem));
    egui::Popup::menu(&resp).show(|ui| file_menu(ui, &menu_entries(info), actions));
}

/// Which file a radio choice in the menu stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice {
    /// The app's own file.
    Default,
    /// The user's linked file.
    Linked(PathBuf),
}

/// One row of the notes file menu.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MenuEntry {
    Heading(&'static str),
    /// A file the notes can be kept in; `action` is what picking it does
    /// (`None` when it is the one in use).
    Choice {
        choice: Choice,
        selected: bool,
        action: Option<NoteLinkAction>,
    },
    Item {
        label: &'static str,
        tip: Option<&'static str>,
        action: NoteLinkAction,
    },
    Separator,
}

/// The notes file menu: which file (default, or the linked one), choose or
/// create one, and copy / reveal the file in use. Pure.
fn menu_entries(info: &NotesHeaderInfo) -> Vec<MenuEntry> {
    let linked = info.link.is_some();
    let mut entries = vec![
        MenuEntry::Heading(FILE_MENU_HEADING),
        MenuEntry::Choice {
            choice: Choice::Default,
            selected: !linked,
            action: linked.then_some(NoteLinkAction::Unlink(info.key)),
        },
    ];
    if let Some(path) = &info.link {
        entries.push(MenuEntry::Choice {
            choice: Choice::Linked(path.clone()),
            selected: true,
            action: None,
        });
    }
    entries.extend([
        MenuEntry::Separator,
        MenuEntry::Item {
            label: PICK_EXISTING_LABEL,
            tip: Some(PICK_EXISTING_TIP),
            action: NoteLinkAction::PickExisting(info.key),
        },
        MenuEntry::Item {
            label: PICK_NEW_LABEL,
            tip: Some(PICK_NEW_TIP),
            action: NoteLinkAction::PickNew(info.key),
        },
    ]);
    if let Some(path) = &info.file {
        entries.extend([
            MenuEntry::Separator,
            MenuEntry::Item {
                label: COPY_PATH_LABEL,
                tip: None,
                action: NoteLinkAction::CopyPath(path.clone()),
            },
            MenuEntry::Item {
                label: crate::util::REVEAL_IN_FILE_MANAGER_LABEL,
                tip: None,
                action: NoteLinkAction::Reveal(path.clone()),
            },
        ]);
    }
    entries
}

/// Draws `entries`; what was picked goes to `actions` and closes the menu.
#[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
fn file_menu(ui: &mut egui::Ui, entries: &[MenuEntry], actions: &mut Vec<NoteLinkAction>) {
    ui.set_width(FILE_MENU_W);
    let t = theme::active();
    for entry in entries {
        let (resp, action) = match entry {
            MenuEntry::Heading(text) => {
                ui.label(
                    egui::RichText::new(*text)
                        .size(theme::FONT_UI_SM)
                        .color(t.fg_muted),
                );
                continue;
            }
            MenuEntry::Separator => {
                ui.separator();
                continue;
            }
            MenuEntry::Choice {
                choice,
                selected,
                action,
            } => {
                let resp = match choice {
                    Choice::Default => ui.radio(*selected, DEFAULT_FILE_LABEL),
                    Choice::Linked(path) => {
                        let room =
                            FILE_MENU_W - ui.spacing().icon_width - ui.spacing().icon_spacing;
                        let name = crate::ui_kit::elided(
                            ui,
                            &file_label(path),
                            egui::FontId::proportional(theme::FONT_UI_MD),
                            t.text,
                            room,
                        );
                        ui.radio(*selected, name)
                    }
                };
                let tip = match choice {
                    Choice::Default => DEFAULT_FILE_TIP.to_string(),
                    Choice::Linked(path) => path.display().to_string(),
                };
                let mut resp = crate::ui_kit::full_hover_text(resp, &tip);
                if action.is_some() {
                    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                (resp, action.clone())
            }
            MenuEntry::Item { label, tip, action } => {
                let mut resp = ui
                    .button(*label)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if let Some(tip) = tip {
                    resp = resp.on_hover_text(*tip);
                }
                (resp, Some(action.clone()))
            }
        };
        if let (true, Some(action)) = (resp.clicked(), action) {
            actions.push(action);
            ui.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::problem_line;
    use super::super::tests::{click, frame, info, OWN, VAULT};
    use super::*;
    use crate::notes::NoteStatus;

    #[test]
    fn the_file_button_says_which_file_is_used() {
        let own = file_button_tip(&info(None, NoteStatus::Synced), None);
        assert!(own.starts_with("Notes file: Default"));
        let linked = file_button_tip(&info(Some(VAULT), NoteStatus::Synced), None);
        assert!(linked.starts_with("Notes file: todo.md\n/vault/todo.md\n"));
    }

    #[test]
    fn the_file_button_leads_with_a_problem() {
        let missing = info(Some(VAULT), NoteStatus::Missing);
        let problem = problem_line(missing.link.as_deref(), &missing.status);
        let tip = file_button_tip(&missing, problem.as_ref());
        assert!(tip.starts_with("todo.md is missing\n/vault/todo.md was moved"));
        assert!(tip.ends_with(&file_tip(&missing)));
    }

    /// The actions a menu's rows give, in order.
    fn actions_of(entries: &[MenuEntry]) -> Vec<Option<NoteLinkAction>> {
        entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Choice { action, .. } => Some(action.clone()),
                MenuEntry::Item { action, .. } => Some(Some(action.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_default_file_is_chosen_until_a_file_is_linked() {
        let own = menu_entries(&info(None, NoteStatus::Synced));
        assert_eq!(
            own[1],
            MenuEntry::Choice {
                choice: Choice::Default,
                selected: true,
                action: None
            }
        );
        assert_eq!(
            actions_of(&own),
            vec![
                None,
                Some(NoteLinkAction::PickExisting(Some(1))),
                Some(NoteLinkAction::PickNew(Some(1))),
                Some(NoteLinkAction::CopyPath(OWN.into())),
                Some(NoteLinkAction::Reveal(OWN.into())),
            ]
        );
    }

    #[test]
    fn a_linked_file_is_chosen_and_default_unlinks() {
        let linked = menu_entries(&info(Some(VAULT), NoteStatus::Synced));
        assert_eq!(
            linked[1..3],
            [
                MenuEntry::Choice {
                    choice: Choice::Default,
                    selected: false,
                    action: Some(NoteLinkAction::Unlink(Some(1)))
                },
                MenuEntry::Choice {
                    choice: Choice::Linked(VAULT.into()),
                    selected: true,
                    action: None
                },
            ]
        );
        assert!(actions_of(&linked).contains(&Some(NoteLinkAction::CopyPath(VAULT.into()))));
    }

    #[test]
    fn without_a_notes_folder_there_is_no_path_to_copy() {
        let mut none = info(None, NoteStatus::Synced);
        none.file = None;
        let actions = actions_of(&menu_entries(&none));
        assert!(!actions
            .iter()
            .any(|a| matches!(a, Some(NoteLinkAction::CopyPath(_)))));
    }

    #[test]
    fn clicking_a_menu_row_asks_for_its_action() {
        let ctx = egui::Context::default();
        let entries = menu_entries(&info(None, NoteStatus::Synced));
        let mut actions = Vec::new();
        let mut menu = |ui: &mut egui::Ui| {
            ui.vertical(|ui| file_menu(ui, &entries, &mut actions))
                .response
                .rect
        };
        let area = frame(&ctx, egui::RawInput::default(), &mut menu);
        // The last row: Show in Finder / File Explorer.
        frame(
            &ctx,
            click(egui::pos2(area.left() + 10.0, area.bottom() - 4.0)),
            &mut menu,
        );
        assert_eq!(actions, vec![NoteLinkAction::Reveal(OWN.into())]);
    }
}
