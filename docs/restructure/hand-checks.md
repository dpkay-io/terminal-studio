# Hand checks

Things that tests and CI cannot check, to be tried by hand in the running app before the restructure is merged into `master`.

| Check | Platform | Task | Result |
|-------|----------|------|--------|
| Drag a tab, a file and a workspace card from one window onto the other (the recorded scenarios drag within one window: the system keeps the pointer in the window a drag started in) | macOS, Windows, Linux | 4 | |
| Drag a workspace card out of the window and let go over the desktop: it opens in a window of its own | macOS, Windows, Linux | 4 | |
| The window buttons: minimise, then restore from the Dock or taskbar and check it draws again; zoom / maximise (macOS goes through AppKit, which no test reaches) | macOS, Windows, Linux | 4 | |
| Type Japanese or Chinese with the system's own input method into a terminal. The recorded scenarios find that composed text is dropped there (bugs.md): see whether a real input method does the same | macOS, Windows, Linux | 4 | |
| The system's own file pickers (Save As, Open Folder…): they open where the app says, with the name it gives, and what is picked is what opens or is saved. The recorded scenarios answer them themselves | macOS, Windows, Linux | 5a | |
| Show in Finder / File Explorer from the file tree opens the file manager on that file. The recorded scenarios only see that it was asked for | macOS, Windows, Linux | 5a | |
| Push to a real remote over SSH and HTTPS, one that asks for a password or passphrase: the app fails with a message and does not hang (the scenarios push to a folder) | macOS, Windows, Linux | 5b | |
| Keep a linked note open in Obsidian or another editor and type in both: neither loses text (the scenarios write the file as a whole) | macOS, Windows, Linux | 5b | |
| The menu bar: Settings…, View and Help hold the items `src/app/macos_menu.rs` lists, each with its shortcut; titles and ticks follow what is shown; a click does it, and the shortcut still reaches a text field. The scenarios hand the app the picked item and never build the menu | macOS | 6a | |
| A real update from the title bar pill: download, install, restart into the new version with the tabs back. The scenarios only say each state and see what would be asked of the updater | macOS, Windows, Linux | 6a | |
| The system monitor in the title bar moves with the machine's real load (the scenarios give it fixed figures and never start its polling) | macOS, Windows, Linux | 6a | |
| The custom colour picker of a workspace: its square and hue strip show their shades, and dragging in them changes the colour smoothly (a recording says a picture is there, not what is in it) | macOS, Windows, Linux | 6a | |
| "Open log folder" in Settings opens the folder with today's log | macOS, Windows, Linux | 6a | |
| Look over the themes on a real display, the light two first (contrast is measured from the shapes, not from pixels; the faint places are in bugs.md) | macOS, Windows, Linux | 6a | |
| The system's UI font and the fallback fonts: text is drawn in them, and Chinese, Japanese, Korean and symbols are not boxes. Under a scenario `fonts::definitions()` returns egui's own fonts before the lookup, so that every machine draws the same; the lookup also blocks before the first frame and asks for no repaint, so there is no late answer to see | macOS, Windows, Linux | 6a | |
| On a tiling window manager, make the window smaller than 640×400 and watch the app's CPU use: under the harness's tiling window it repaints without pause (bugs.md) | Linux | 6b | |
| Start this build on a real config folder of the installed older version (a copy of it): tabs, splits, extra windows, notes, names and zoom are as they were. The fixtures were written by the old code driven by a test, on macOS only | macOS, Windows, Linux | 6b | |
| Quit from the Dock menu or by logging out (macOS asks the app to terminate): it saves and closes as ⌘Q does | macOS | 7a | |
| Start with a window left smaller than the minimum in `session.json`, or wider than the screen: it opens at the minimum, or maximised | macOS, Windows, Linux | 7a | |
| Drag each edge and corner of a floating window without the system's frame: the pointer changes and the window resizes | Windows, Linux | 7a | |
| Minimise the window while a command prints, restore it: nothing is lost and it draws again | macOS, Windows, Linux | 7a | |
| Run `claude` in a terminal, quit, start: the tab resumes the conversation. After leaving `claude`, a restart no longer resumes it (the scenarios never run a real Claude process) | macOS, Windows, Linux | 7a | |

## Lines no test can reach

Found with `scripts/coverage.sh` in the files over 600 lines that are not under `src/app/ui/` (nor `git_diff.rs`, `markdown.rs`). Named by function; `render_window_body`, `logic` and `ui` are in `src/app.rs`.

| File | Function | Reason |
|------|----------|--------|
| `src/app.rs` | `App::prefetch_fonts` | called by `main`, which starts the real app |
| `src/app.rs` | `logic` (a quit asked for by macOS) | needs the real AppKit app; the Dock quit check above covers it |
| `src/app.rs` | `ui` (a dead session no pane shows) | every path that removes a terminal's pane removes its session, and every spawn adds a pane (from reading them) |
| `src/app.rs` | `ui` (a session just initialised that is not found) | the ids come from the set of sessions, which removing one clears |
| `src/app.rs` | `ui` (a session still not initialised after the others) | the harness cannot time this: it takes a shell that reports an empty folder before the first look, and the harness draws first |
| `src/app.rs` | `ui` (no file watcher, four places) | the watcher can't be made to fail to start |
| `src/app.rs` | `ui` (an extra window's Markdown tabs, when a file is removed) | an extra window never gets such a tab (bugs.md) |
| `src/app.rs` | `ui` (a diff's answer for a pane that is not a diff) | a pane's content never changes its kind |
| `src/app.rs` | `handle_frameless_resize` (past the first test) | off macOS only; `windows/the_edges_of_a_window` plays it there |
| `src/app.rs` | `render_window_body` (Ctrl+C sending an interrupt, also from a Copy with nothing selected) | off macOS only (`COPY_KEY_INTERRUPTS`) |
| `src/app.rs` | `render_window_body` (both `unreachable!()` arms of the split and move chords) | the enclosing match allows no other action |
| `src/app.rs` | `render_window_body` (closing all Markdown tabs with none; unstage all, merge abort and continue with no folder) | those actions are offered only where the tabs or the folder are |
| `src/app.rs` | `render_window_body` (a first split made for panes that are not there; the split just made not found) | both ids were read from the list just before |
| `src/app.rs` | `render_window_body` (the active pane is gone) | `sync_groups_with_panes`, just before, leaves a live pane or none |
| `src/app.rs` | `render_window_body` (a terminal's lock is busy while its Markdown paths are looked for) | only while the reader thread holds it that instant; nothing is shown for it |
| `src/app.rs` | `render_window_body` (a session not found for the wheel; no cell under the pointer there) | the wheel counts only with the pointer over the terminal just drawn. Only the ✖ of a split's bar and the Close All of its menu close a tab between the drawing and the wheel, and that takes the pointer on them, outside the terminal or on the menu over it, or the keyboard, and then the terminal handles no input |
| `src/app.rs` | `render_window_body` (a focused split with no tab, or whose tab is not found, after a split chord) | a split with no tab is removed, and its tab is one of the panes |
| `src/app.rs` | `render_window_body` (no cell under a point inside the terminal, for mouse reports and selection) | the point was just found inside the area drawn, and `to_cell` finds a cell for every such point |
| `src/app.rs` | `render_window_body` (a choice for a pane that is not a conflict resolver) | the choice comes from that resolver, and a pane's content never changes its kind (a resolver closed in the same frame is played: `tabs/a_conflict_settled_as_its_tab_closes`) |
| `src/app.rs` | `render_window_body` (a clicked split with no tab) | a split with no tab is removed |
| `src/app.rs` | `render_window_body` (text edited for a pane that takes none; an untitled buffer that is not an editor; a Save As for a pane that is not an editor) | only a note or an editor reports text or a save, and a pane's content never changes its kind (one closed in the same frame is played: the `tabs/*_as_its_tab_closes` scenarios) |
| `src/app.rs` | `render_window_body` (the message of a conflict file that can't be read) | the log's arguments are evaluated only with a logger installed |
| `src/app/state.rs` | `App::new` (AppKit set-up) | needs the real AppKit app; the menu bar and window checks above cover it |
| `src/app/state.rs` | `App::new` (starting the system monitor's polling) | scenarios give it fixed figures; hand check above |
| `src/app/state.rs` | `spawn_session_inner` (the first pane joining a split that has none) | `erase_group` removes a split when its last pane goes, so with no panes there is no split |
| `src/app/state.rs` | `open_workspace_in_new_window` (a first pane that is not found) | the pane id comes from the list searched |
| `src/app/state.rs` | `load_windows`, `restore_session` (no data folder) | read only at start, and started with no home folder named the first shell begins in the real home folder of whoever runs the tests (saving with none is played: `failures/no_home_to_keep_data_in`) |
| `src/app/state.rs` | `save_windows`, `save_session` (serialising fails) | plain structs serialise |
| `src/app/state.rs` | `ensure_active_pane_visible` (a split that shows no tab) | a split is made with a tab and removed with its last one, and always shows one |
| `src/app/state.rs` | `restore_closed_session`, `restore_session` (the session just spawned not found) | `spawn_session_inner` has pushed it |
| `src/app/state.rs` | `restore_session` (no active session though one was spawned ahead) | the spawn makes it the active one when there is none |
| `src/app/state.rs` | `extract_selected_text` (no selection) | its one caller asks `has_selection_in` first |
| `src/app/state.rs` | `resolve_drag_in_window` (a window index past the end) | a drop is resolved in the frame it was found in. Windows close afterwards; one is removed in between only from a further window's own frame (deleting another window's workspace, or its Open Here), and that crashes before the drop is resolved (bugs.md) |
| `src/app/scrollback_saver.rs` | `Worker::handle` (`Msg::Shutdown`) | `run` leaves its loop on it before `handle` |
| `src/app/scrollback_saver.rs` | `Worker::pass` (a session gone, or no longer tracked, between being found due and captured) | `observe_all` drops dead ones first; only the UI dropping one in that instant |
| `src/app/git_worker.rs` | `GitWorker::spawn` (a job that panics, a thread that cannot start) | no job panics on purpose, and the OS does not refuse the thread |
| `src/app/git_worker.rs` | `GitWorker::spawn` (the scenarios' answering arm) | exists only for the harness |
| `src/app/watcher.rs` | `watcher_thread` (the watcher or its channel failing) | needs the OS to refuse a watcher |
| `src/app/watcher.rs` | `watcher_thread` (a `.git` folder found later is not inside a repository; the command channel closed without a shutdown) | the folder was just found to be one; dropping `WatchState` sends the shutdown first |
| `src/app/watcher.rs` | `watcher_thread` (more than 500 events held between two looks) | a burst of file changes does it, and which are dropped depends on the file system's timing: no test makes it happen reliably |
| `src/app/watcher.rs` | `sync_cwds` (a watch the system refuses) | needs the OS to refuse a folder that is there |
| `src/renderer/terminal_pass.rs` | `TerminalView::show` (a selection ending below the last row) | `TermSelection::on_screen` clips it to the view first |
| `src/app/pane_state.rs` | `close_leaf` (a tree that does not hold the pane it was picked for) | the tree is picked by looking for that pane |
| `src/app/pane_state.rs` | `move_pane_to_group` (the split a pane is in is not found) | `group_of` just named it |
| `src/app/pane_state.rs` | `split_focused_group` (the message when the focused split is not in the layout) | the log's arguments are evaluated only with a logger installed |
| `src/app/persistence.rs` | `load_recent_files` (no data folder) | read only at start, as `load_windows` |
| `src/app/persistence.rs` | `save_recent_files_to_path` (serialising fails) | a list of strings serialises |
| `src/app/scrollback_saver.rs` | `ScrollbackSaver::round_trip`, `send` | the thread would have to have died or hung |
| `src/app/macos_menu.rs` | `entry_of`, `perform`, `validate`, `set_title`, `show`, `new_menu`, `new_item`, `install`, `sync_macos_menu` | AppKit objects; the menu bar check above |
| `src/shortcuts.rs` | `alt_modifier_label`, `default_bindings` (the other systems' chords) | compiled branch of Windows and Linux |
| `src/shortcuts.rs` | `log_os_conflicts` (the message's arguments) | evaluated only with a logger installed |
| `src/theme.rs` | `ensure_term_contrast_inner`, `adjust_toward`, `ensure_readable` (no colour reaching the contrast) | white or black always reaches it for the ratios asked |
| `src/app/ui/left_panel/session_list.rs` | `new_tab_menu_items` (no shell besides the configured one) | `available_shells` finds the machine's shells, and every system the scenarios run on has several; by hand, on a machine with one shell, "+ New" shows no second separator |
| `src/app/ui/left_panel/session_list.rs` | `render_workspace_filter_dropdown` (the filtered workspace is gone) | `forget_deleted_workspaces` clears every window's filter before the list is drawn |
| `src/app/ui/left_panel/session_list.rs` | `render_label_filter_dropdown` (the filtered label is gone), `render_session_row` (a row's label that the registry lacks) | nothing removes a label while the app runs (`remove_custom` has no caller), and `strip_orphans` drops unknown ones at the start |
| `src/app/ui/left_panel/session_list.rs` | `render_normal_session_list` (an id of the nav order with no pane) | `refresh_nav_order` rebuilds the order from the panes earlier in the same frame, and nothing closes a tab in between |
| `src/app/ui/left_panel/session_list.rs` | `hit_test_nav_row_drop` (the pointer is over the row but has no position) | egui's `contains_pointer` needs a position |

## Dead code found

Nothing in the app reaches these. Left as they are; removing them is a change of its own.

| File | Code |
|------|------|
| `src/theme.rs` | `current_id` |
| `src/app/drag.rs` | `DropTarget::TabBar` and `PaneArea`, and `DragPayload::Session`, are made only by tests; their arms in `resolve` and `resolve_group` |
| `src/app/drag.rs` | the three fallbacks of `resolve_group` and `resolve`: a tab not found in the split that holds it, a `(None, _)` payload that is neither a session nor a file, and the final `_` arm |
| `src/app/state.rs` | the arms of `execute_drag_action` for those (`ReorderTab`, `ExtractFromSplitAndInsert`, the `Insert…Pane` ones outside a split), `insert_pane_entry`, the `InsertTerminalInGroup` arm, `create_terminal_pane_for_session`, the session and workspace arms of `create_pane_for_payload` |
| `src/app.rs` | `PaneContextAction::Close`, `MoveToTab`, `SplitHorizontal`, `SplitVertical` in `render_window_body` (never made); the loop over the always empty `divider_drags`; the `MergeOperation::None` arms |
| `src/app/pane_state.rs` | `focused_group_mut` (no caller) |
| `src/app/git_diff.rs`, `src/app.rs`, `src/app/ui/dialogs.rs` | `show_stage_all_confirm` is never set to true, so the "Stage all" question never shows |
