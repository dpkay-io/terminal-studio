# Restructure progress

This file records each step of the restructure as it lands: what was done, in which pull request, and how it turned out.

| Task | PR | Result |
|------|----|--------|
| 1. Library target and CI | #82 | Merged. The Windows program keeps its version details. |
| 2. Openings for the harness | #83 | Clipboard, file pickers, links and the clock can be replaced in tests. |
| 5a. Scenarios: workspaces, session list, files, editor | #90 | 28 scenarios recorded on macOS; Linux and Windows recordings come from CI. Six missing repaint requests were each removed to see a scenario fail. Bugs found are in bugs.md, none fixed. |
| 5b. Scenarios: notes, git, conflicts | #92 | 27 scenarios recorded on macOS; Linux and Windows recordings come from CI. Six missing repaint requests were each removed to see scenarios fail. Bugs found are in bugs.md, none fixed; several lose work. |
| 6a. Scenarios: search, dialogs, menus, settings, themes | #97 | 37 scenarios recorded on macOS; Linux and Windows recordings come from CI. Four missing repaint requests (search across sessions, file search, update state, system monitor), a changed theme colour, a lowered terminal contrast floor and an Escape that no longer closes dialogs were each made to see scenarios fail. Bugs found are in bugs.md, none fixed. |
| 6b. Scenarios: old config folders, failures, window widths, feature coverage | #100 | 16 scenarios recorded on macOS; Linux and Windows recordings come from CI. A full run now fails unless every action, dialog, pane kind, drag and drop target occurs. Restores from folders written by 0.23.2, 0.24.0 and 0.25.0. Bugs found are in bugs.md, none fixed; one loses saved terminal output. |
| 7a. Scenarios for `app.rs` | #107 | What no scenario reached in `app.rs` got one: 243 in all. Bugs found are in bugs.md. |
| The bug fixes, brought in | #113 | Everything fixed for `master` so far, as the same commits, and the recordings that change with it: 307 scenarios. |
| 7b. Scenarios for the large UI files | not opened yet | 48 more scenarios, 354 in all. Lines nothing can reach are named in hand-checks.md; bugs found are in bugs.md. |

## Task 7b proof runs

One deliberate bug per new scenario file, then `git checkout` of the file.

| Scenario file | Broken | Failed |
|---|---|---|
| `session_list_more` | a split heading's `Unsplit All` wording | `session_list/unsplitting_all_from_a_heading` |
| `dialogs_more` | the switcher's `Conflicts: ` label | `dialogs/the_switcher_names_every_kind` |
| `panes_more` | the arrow in a diff pane's header | `splits/finding_in_a_diff` |
| `markdown_preview` | strikethrough dropped | `editor/markdown_text_of_every_kind` |
| `titlebar_more` | the green traffic light's colour | `windows/the_circles_of_the_title_bar` |
| `conflicts_more` | the `All Ours` wording | `conflicts/sides_of_unequal_length` |
| `settings_more` | the `Lines per scroll tick:` wording | `settings/leaving_the_shell_to_the_app` |
| `rows_more` | a row menu's `Duplicate` wording | `session_list/duplicating_from_another_rows_menu`, `session_list/a_copy_of_a_tab_without_a_folder` |
| `git_menus` | the menu's `View diff` wording | `git/a_plain_file_that_lost_its_first_line` |
| `finder_more` | `No matching files` | `search/finding_files_outside_every_workspace`, `search/finding_files_of_a_folder_that_went` |
| `leftovers` | the unreadable Markdown tab's wording | `failures/a_markdown_tab_of_a_file_that_cannot_be_read` |

Three more breaks first ran against the wrong scenarios and passed. Run against those that show the text, each was noticed:

| Broken | Failed |
|---|---|
| the session search's `No matches` | `session_list/searching_every_session` |
| the Duplicate button's `Duplicate: <program>` hover text | `session_list/duplicating_what_runs` |
| the `Rename` entry of a row's menu | `tabs/renaming_tabs`, `session_list/a_rows_menu`, `session_list/labelling_tabs`, `menus/menus_left_without_picking` |
