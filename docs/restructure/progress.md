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
| 7b. Scenarios for the large UI files | #116 | 48 more scenarios, 355 in all. Lines nothing can reach are named in hand-checks.md; bugs found are in bugs.md. |
| 7c. Recordings proven and locked | #117 | A deliberate bug for each scenario file that had none; one more scenario, 356 in all; a CI job that fails when a recording changes without the label `recording-change`. |
| 8. Frame benchmark | #120 | `tests/frame_bench.rs` times whole frames in five cases; `scripts/compare-bench.sh <ref>` compares two builds. Baseline against itself three times, all passed; a 1 ms sleep per frame fails it, and so do a few clones per list row (by the allocation count). |
| 9. Structure limits | #120 | `tests/structure.rs` with lists that only shrink (19 long files, 41 layer crossings, 35 long functions, and the raw controls of each file), plain threads named file by file, Clippy limits on long functions and raw controls with today's violations marked, unused code removed. |
| 10. Base controls | #120 | `ui_kit` has `IconButton`, `Button`, `TextField`, `Toggle`, `Chip`, `Badge`, `Swatch`, tooltips and text styles, one file each, in place of `buttons.rs` and `text.rs`; each is tested against the egui it replaced. What has no component yet is listed, site by site, in `controls.md`. No recording changes. |
| 11. Structure components | #120 | `TabStrip`, `ListRow`, `SectionHeader`, `EmptyState` and `scroll_area` in `ui_kit`, used by the right panel's tabs, the palette, the git and side panels and the empty panes. Each draws as the code it replaced; no recording changes. |
| Two bug fixes, brought in | #120 | #118 (the pointing hand on everything to click) and #119 (long names cut in the palette, tabs that brighten, readable titles), both for `master`. `Toggle`, `ListRow` and `TabStrip` do what the files they brought did. One more scenario (a theme pointed at), 357 in all; 26 recordings follow. |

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

## Task 7c proof runs

One deliberate bug for each scenario file without a row above (45), in the production code it covers. In the first runs all bugs were in one build, each behind a test of an environment variable, and one was switched on for a run of its file's scenarios; no recording was made from such a build. All of it was taken out again (`git checkout`). Areas are the folders of the recordings.

| Scenario file | Broken | Failed |
|---|---|---|
| `across_windows` | going to a workspace another window shows opens it here | `windows/an_empty_window_gone_to_from_a_folder_in_it` and 2 more |
| `closing` | quitting with no tab open asks first | `tabs/quitting_with_nothing_open` |
| `conflicts` | "Both" keeps theirs before ours | `conflicts/taking_both_and_all` |
| `dialogs` | a click outside closes no dialog | `dialogs/leaving_the_unsaved_changes_dialog` and 8 more |
| `drag` | a tab held over the left or right edge of a pane splits on the other side | `drag/a_tab_onto_panes` and 3 more |
| `editor` | a saved file still counts as unsaved | `editor/asked_before_replacing` and 3 more |
| `failures` | a save that works again leaves its warning up | `failures/a_data_folder_that_cannot_be_written` |
| `files` | a folder another program changed is not listed again | `files/changes_by_another_program` |
| `git` | unstaging a rename unstages only the new name | `git/staging_and_unstaging` |
| `git_history` | the message of a refused commit is not kept | `git/a_commit_a_hook_refuses` |
| `keyboard` | Escape in another box counts as the find bar's | `tabs/other_boxes_over_the_find_bar` and 1 more |
| `keys_more` | the workspace chords work in a further window too | `terminal/workspace_chords_in_a_further_window` |
| `layout` | the title bar's hints and extras never give way | `layout/427_points_wide` |
| `limits` | one terminal more than allowed may start at once | `failures/terminals_opened_too_fast` |
| `menus` | closing several saved tabs does not ask | `menus/closing_every_tab_of_a_split` and 1 more |
| `menus_by_keyboard` | a pick in the workspace filter leaves its list open | `menus/menus_by_keyboard` |
| `mouse_more` | a terminal the filter hides is drawn all the same | `terminal/a_terminal_the_filter_hides` |
| `notes` | linking leaves the app's own note file in place | `notes/linking_and_unlinking` and 2 more |
| `panel_more` | the watcher asks for no frame | `files/a_folder_that_becomes_a_repository` and 5 more, for that reason |
| `panel_states` | a further window takes the main window's Markdown files | `files/a_markdown_file_named_in_a_further_window` |
| `rebound` | `keybindings.json` is not used | `settings/actions_on_chords_of_your_own` and 2 more |
| `restore` | the saved width of the right panel is not restored | `restore/from_0_25` and 2 more |
| `restore_more` | the focused terminal's conversation is not resumed | `restore/a_conversation_in_the_tab_in_front` |
| `same_frame` | a tab closes before what was typed in that frame reaches it | `tabs/a_new_file_pasted_into_as_its_tab_closes` and 6 more |
| `saved_by_hand` | a saved command is not typed again | `restore/commands_and_conversations` and 1 more |
| `saving_more` | a file that is no longer text reads as empty | `editor/a_file_rewritten_as_something_else_than_text` |
| `search` | the previous match goes to the next one | `search/finding_in_a_file` |
| `search_names` | a file is found by the first 12 letters of its name only | `search/names_of_every_kind` |
| `search_switching` | the closed sessions are not filtered by what is typed | `search/searching_closed_sessions` |
| `session_list` | sorting by name minds the case | `session_list/sorting_the_rows`, with the check added below |
| `settings` | fewer closed sessions than the least can be kept | `settings/settings_of_the_session` |
| `settings_beyond` | asking to restart into an update does nothing | `settings/updating_from_settings` |
| `smoke` | a restored terminal does not keep the file of its saved output | `smoke/restored_output` |
| `splits` | a split's menu does not turn it from side by side to top and bottom | `splits/resizing_and_flipping` |
| `tabs` | going somewhere new after Back keeps what was ahead | `tabs/back_forward_and_last`, with the check added below |
| `tabs_of_windows` | a tab asked for is left hidden by the filters | `windows/reopening_what_the_filter_hides` and 5 more |
| `terminal` | a plain paste keeps its line feeds | `terminal/pasting` |
| `terminal_heavy` | typing does not scroll back to the newest output | `terminal/heavy_output_while_typing_and_splitting` |
| `terminal_input` | the arrows ignore the application cursor keys | `terminal/keys_in_the_form_asked_for` |
| `terminal_more` | a bell does not flash its pane | `terminal/what_programs_ask_for` |
| `themes` | text is not made readable on its background | `themes/a_light_theme_saved` |
| `unusual_text` | a long folder path is cut one character earlier | `terminal/a_closed_session_far_down` |
| `window_more` | a window that starts too small stays so | `windows/a_window_that_starts_too_small` |
| `windows` | a further window comes back smaller | `windows/windows_come_back` |
| `workspaces` | no workspace card stays in place | `workspaces/sorting_and_filtering_cards` and 3 more |

`coverage_of_features.rs`, `git_steps.rs` and `mod.rs` hold no scenarios.

Bugs that were not noticed at first, and why:

| Broken | Why nothing failed | Now |
|---|---|---|
| sorting by name minds the case | every name in `sorting_the_rows` was in lower case | the scenario renames a row with a capital and checks the order |
| going somewhere new after Back keeps what was ahead | `back_forward_and_last` never went anywhere new after Back | the scenario does, and checks where Back leads |
| a terminal's drag is reported only inside the terminal | `mouse_more` presses outside a terminal, it never drags out of one | nothing to add: with only this bug in, of all 355 scenarios only `terminal/a_drag_a_program_follows` fails |
| no chord counts as taken by the system | the settings scenarios give the system no chord | nothing to add: `failures/a_chord_the_system_takes` fails |
| the workspace filter's list closes only on a click outside | a pick closes the list itself (`ui.close()`) | no effect to see; the row above breaks the close |
| Unsplit reports the wrong tab to bring to the front | `apply_unsplit` takes the focus from the split's own front tab | no effect to see |
| output no longer puts a scrolled-back view where it was | no scenario cleared the history while scrolled back: `alacritty_terminal` 0.26 keeps the view through ordinary output (`Grid::scroll_up`), and the app's own restore acts when the output puts the view back to the newest (`ESC[3J`, which `clear` sends, or `ESC c`) | a new scenario: with only this bug in, `terminal/clearing_while_scrolled_back` fails (0 lines up instead of 10) |
| restored output keeps trailing empty lines | the capture leaves none (`scrollback_capture.rs`); none of the scenarios restores a file that has some | not added: only a file from elsewhere could have them |

## Task 8: how much the frame benchmark varies

Measured on the Mac (macOS, Apple silicon), `scripts/compare-bench.sh HEAD`, one build against itself: three comparisons before the benchmark counted allocations and three after.

| Case | Frame, ms | Allocations a frame | Largest difference in time | Recorded | Slower from |
|---|---|---|---|---|---|
| `idle` | 0.068 | 627 | 9.0 % (0.007 ms) | 9 %, floor 0.01 ms | +14.7 % (the floor) |
| `typing` | 0.51 | 9068 | 1.1 % | 2 % | +5 % |
| `heavy_output` | 0.50 | 9156 | 2.2 % | 3 % | +5 % |
| `fifty_tabs` | 0.116 | 1170 | 1.9 % | 2 % | +5 % |
| `four_terminals` | 0.52 | 8936 | 1.7 % (6.1 % once) | 2 % | +5 % |

The recorded values are in `scripts/bench-variation.txt`, which the script reads; a change within 5 % passes whatever is recorded. `idle`'s frame is so short that noise alone went past 5 %, so it also has a floor of 0.01 ms. On 0.068 ms that floor is 14.7 %: a smaller slowdown of `idle`'s time passes (its allocations are still held to 5 %). The 6.1 % of `four_terminals` came once, while another program was running tests, and the second measurement cleared it.

**Allocations.** Every run of one build counted the same number in every case, so the recorded variation is 0: more than 5 % and more than 10 allocations a frame fails. The bytes are shown, not judged. Two label clones, a path clone under the session lock and a labels clone, added by hand to every row of the session list, moved `fifty_tabs`' time by -0.3 % and +1.2 % and its count by +12.8 % (1170 to 1320): it failed for its allocations. The counting allocator is in the benchmark's program only; with and without it, 16 alternating runs gave `idle` 0.0672 / 0.0696 ms, `fifty_tabs` 0.1149 / 0.1177 ms and `four_terminals` 0.518 / 0.527 ms. Both sides of a comparison count.

**Mean and 95th percentile** are shown for a cost that only some frames have. They are warned about, never failed, when the median is within its limit and the mean rose by more than 10 % or the 95th percentile by more than 25 % (and by more than the case's floor). One build against itself on a quiet machine stayed within 3.4 % and 8.2 %; both `idle` warnings came while another build had the load at 17.

**What a step is compared with:** `origin/restructure`, and at the end of each phase also the tag `restructure-bench-baseline`, which shows what small steps added up to. The tag is set when this step is merged.

Measuring a comparison takes about 80 s after building, twice that when a case is measured again. Medians varied by up to 25 % while each timed frame followed a few milliseconds of waiting, so between frames the benchmark now waits only for the output it printed.

## Task 9: the structure limits and merges from master

The lists in `tests/structure/` hold what broke a rule when the limits came in, and only shrink. Two exceptions. Code that moves (the plan moves files) takes its entry to the new name while the list's total does not rise. A merge of `master` into `restructure` brings code written without these rules, so it may raise an entry or add one (and add `#[expect]`s, or a row in `tests/structure/allowed.rs`); the merge commit says which and why. A new source file from `master` needs a row in `tests/structure/layers.rs`. A new `ui_kit` or `theme` component may add to `raw_controls.txt`, and its commit says so.

`src/app/ui/git_panel.rs` is in `oversized.txt`: its six `#[expect]`s, one per function so that the rest of the file stays checked, take it from 600 to 606 lines. Task 28 takes both out.

Task 31 (the move to `crates/`): the structure test reads `crates/*/src` as soon as it exists and holds it to the file, function, dead-code, control and thread rules. It fails until each crate says `[lints] workspace = true` and the root has `[workspace.lints.clippy] too_many_lines = "warn"`. These are not added now: a `[workspace]` table would change how the checkouts under `target/` and `.claude/` build. The layer table covers the root `src/` only; the crates' own dependencies hold the layers after the move.

Left for later tasks:

- Marked `restructure: Task N`, but not named in that task's files in the plan: `app/ui/failure_box.rs` and `git_panel.rs` (Task 28), `app/term_ime.rs` (Task 17), `pty/mod.rs`, `pty/foreground.rs` and `terminal_pass.rs::show` (Task 29).
- Only tests make `DropTarget::TabBar`, `DropTarget::PaneArea` and `DragPayload::Session`: the old flat-list drop resolver in `drag.rs` and its `DragAction` arms in `state.rs` run in tests only. Task 26 decides; removing them takes their tests with them.

## Task 11: structure components

`ui_kit` has `TabStrip` (the right panel's tabs), `ListRow` (the command palette's rows; `list_item` is gone), `SectionHeader` (the settings' captions, the git panel's list titles, the workspaces' header; `collapse_arrow` also in the notes), `EmptyState` (the panes', switcher's, file list's and git panel's notices) and `scroll_area` (the side panel's lists, the previews, editors, diffs, conflicts and the palette). `animated_hover` moved to `ui_kit`. controls.md says how the big rows fit.

Left out of the plan's signatures: `TabStripResponse` has no context menu (the tabs have none), and `ListRow` takes `selected(bool)`, not `RowState`, which is the session list's three states with no second user yet (Task 24).

## Task 15: the first feature folder

`src/app/features/right_panel/` is the shape the later features copy (CLAUDE.md, "Features"). The view gets the parts of `App` it uses by name (`RightPanelParts`), never `App`, and returns actions. Where the frame applies them at two moments, `apply_<name>` hands back a type holding what waits.

Left for later tasks:

- Tabs that run no shell are still built by hand (`PaneEntry { .. }`) in `open_paths.rs`, `conflict_pane.rs`, `features/git/open_files.rs` (`new_diff_pane`), `split_terminal.rs`, `new_pane_scope.rs`, `state.rs`, `ui/dialogs.rs` and `ui/left_panel/context_menu.rs`; `PaneState::add_tab` (`new_tab.rs`) is the one way they can move to.
- `md_prefer_preview` and `auto_opened_md` are not the panel's alone: the editor and the terminal's links use them (Task 17).

## Tasks 16 and 17: the terminal's folder

`src/app/features/terminal/` (CLAUDE.md, "Features") has no `view`, `Data` or actions: the renderer draws a terminal and its input acts at once, in the events' order, so its parts are `App` methods over `TerminalState`. `input/mod.rs` holds the order of a frame.

What is pinned of that order, by scenarios: the focus report before the text typed in the same frame and text in the frame whose right press opens the menu (`terminal/several_events_in_one_frame`); the focused terminal read once per frame (`terminal/the_focus_moved_within_a_frame`: Alt and an arrow move the focus inside the event loop); whether a widget drags over a terminal asked before the selection drag (the last step of `terminal/presses_on_a_panel_edge`). Not pinned: that both are read before the mouse reports are settled, and that the selection drag runs before that; no input that tells those apart was looked for beyond the two above. The order of the shortcut steps before the terminal's own input (preview, global, an editor's layout keys, a text box's) is pinned only as far as existing scenarios happen to reach it.

Left for later tasks:

- `app/input.rs` (key bytes, paste bytes) stays: the file drop and the layout keys use it too.
- `render_window_body` still picks the active terminal and builds `TerminalGeometry` through the pane renderer (Task 20).

## Task 18: after the panes are drawn

`features/panes/` (`PanesDrawn` and `apply_panes_drawn()`), `features/editor/` and `features/git/open_files.rs` (CLAUDE.md, "Features"). `render_window_body` is 110 lines: what is left is before the panes and the dialogs (Task 20).

A frame takes one step of the waiting input (`typing_order.rs`): typing, one shortcut, an answer, or clicks. After a shortcut or a click everything but a click waits a frame; after an answer everything waits. So the split, unsplit and close requests of `apply_layout_requests` come from one key or one button at a time: no input was found that gives it two, and none that brings a button's request and a key into one `apply_panes_drawn`. Their order among themselves, keys winning over a put-off request, and a key's tab winning over a clicked split's rest on the code and the unit tests alone: no scenario of splits/ fails when splitting, unsplitting and closing are swapped. Divider edits against layout requests are not pinned either. Of saving, typed text and closing, only saving after the typed text is pinned (`tabs/a_save_asked_as_its_tab_closes`): the editor's ⌘S is no shortcut to `typing_order`, so it shares a frame with what was typed. Closing after the typed text and after saving is not: swapping either fails no scenario of tabs/ or terminal/, and no input reaches it, as a close is asked by a shortcut, a click or an answer, none of which `typing_order` puts into a frame with typing or ⌘S. The code keeps that order. A button's put-off split and a tab clicked before the next frame do still meet (`splits/a_tab_clicked_right_after_the_split_button_is_gone_to_after_the_split`).

Left for later tasks:

- `render_group_node` still takes its seven outputs one by one; `render_group_content` hands them over from `PanesDrawn` (Task 26).
- The sequence after the panes for the right panel (files, palette, notes and git, diffs, terminal) stays in `render_window_body` (Task 20).
- `apply_split_edits` keeps a fallback for split trees inside one tab, which nothing makes (hand-checks.md).
