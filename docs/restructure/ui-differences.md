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

