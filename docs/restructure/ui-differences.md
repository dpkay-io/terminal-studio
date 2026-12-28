# UI differences

Every place where the app looks or acts differently after a restructure step is listed here, so that each one is either accepted or put back.

| Difference | Where | Task | Decision |
|------------|-------|------|----------|
| Log lines name their source as `terminal_studio_app::…`, before `terminal_studio::…`. Diagnostics only: nothing in the window changes. A `RUST_LOG` filter that names a module (`terminal_studio::app=debug`) must use the new name; `terminal_studio=debug` still works | Log files, `RUST_LOG` | 1 | Accepted: the library must not share the program's name |
| In a very low window (320 × 200 points), closing several tabs with unsaved edits and a tab name of hundreds of letters: the note about unsaved files stands under the question. Before, it was drawn over it | The question before Close All | 12 | Accepted: the note can be read |

## Differences the app already had, kept as named variants

Nothing here changed with the restructure. Each is a choice the app made in more than one way, which a component now names, so that the owner can unify them later.

| Difference | Variants | Task |
|------------|----------|------|
| Icon buttons come in five sizes (10 to 14 points), by where they are | `IconSize::{Bar, Find, Close, Window, Add}` | 10 |
| A button in a document's toolbar is smaller, filled in a theme colour, with tighter corners (3 against 6); a dialog's buttons are tinted or outlined | `ButtonKind::{Primary, Secondary, Danger}`, `ToolbarButton` | 10 |
| Titles over a part come in three looks: a dialog's small caption, a list's title in its kind's colour, a side panel's header row | `SectionHeader::{caption, new, panel}` | 11 |
| Empty notices: italic where the content starts, centred in the area in one of three sizes (16, 14, 13 points), or near the top with a hint. The palette, recently closed and note preview write theirs otherwise still (controls.md) | `EmptyState`, `FillSize::{Notice, Term, Body}` | 11 |
| A side panel's lists scroll with an unseen bar; other areas keep egui's | `ScrollKind::{Panel, Page, Document}` | 11 |
| A menu entry that loses or removes something is in the theme's error red (git panel, Close All of the Markdown files) or in the softer `danger_fg` (Close all sessions, a tab's Close) | `Danger::{Strong, Soft}` | 12 |
| The terminal menu's entries are taller (22) than other menus' | `MenuItem::tall` | 12 |
| The Markdown files' menu writes in the small text (11 pt) | `MenuItem::small` | 12 |
| Two dialogs have a × and a rule under their title (Settings, Keyboard Shortcuts); the others have neither | `Dialog::closable` | 12 |
| Enter goes ahead with Close All and Quit, never with Revert and Delete File, which say "This cannot be undone." | `Consequence::{Loses, ForGood}` | 12 |
| The line between two splits is full length with grab dots and a menu; a side panel's is short and plain | `Divider`, `PanelDivider` | 12 |
| The tab strip's ‹ and ›, which say there are more tabs, are under 4.5 : 1 on their shade and are held to 3 : 1 as icons (3.02 : 1 on Catppuccin Latte) | `TabStrip`; `every_text_of_a_specimen_reads_in_every_theme` | 13 |

