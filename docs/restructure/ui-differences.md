# UI differences

Every place where the app looks or acts differently after a restructure step is listed here, so that each one is either accepted or put back.

| Difference | Where | Task | Decision |
|------------|-------|------|----------|
| Log lines name their source as `terminal_studio_app::…`, before `terminal_studio::…`. Diagnostics only: nothing in the window changes. A `RUST_LOG` filter that names a module (`terminal_studio::app=debug`) must use the new name; `terminal_studio=debug` still works | Log files, `RUST_LOG` | 1 | Accepted: the library must not share the program's name |

## Differences the app already had, kept as named variants

Nothing here changed with the restructure. Each is a choice the app made in more than one way, which a component now names, so that the owner can unify them later.

| Difference | Variants | Task |
|------------|----------|------|
| Icon buttons come in five sizes (10 to 14 points), by where they are | `IconSize::{Bar, Find, Close, Window, Add}` | 10 |
| A button in a document's toolbar is smaller, filled in a theme colour, with tighter corners (3 against 6); a dialog's buttons are tinted or outlined | `ButtonKind::{Primary, Secondary, Danger}`, `ToolbarButton` | 10 |
| Buttons, chips, swatches and icon buttons show a pointing hand; checkboxes (`Toggle`) keep the arrow (see bugs.md) | | 10 |
| Tabs of the right panel and the × beside a single Markdown file show the arrow | `TabStrip` | 11 |
| Titles over a part come in three looks: a dialog's small caption, a list's title in its kind's colour, a side panel's header row | `SectionHeader::{caption, new, panel}` | 11 |
| Empty notices: italic where the content starts, centred in the area in one of three sizes (16, 14, 13 points), or near the top with a hint. The palette, recently closed and note preview write theirs otherwise still (controls.md) | `EmptyState`, `FillSize::{Notice, Term, Body}` | 11 |
| A side panel's lists scroll with an unseen bar; other areas keep egui's | `ScrollKind::{Panel, Page, Document}` | 11 |

