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
| `src/app.rs` | `render_window_body` (Ctrl+C sending an interrupt) | off macOS only (`COPY_KEY_INTERRUPTS`) |
| `src/app.rs` | `render_window_body` (both `unreachable!()` arms of the split chords) | the enclosing match allows no other action |
| `src/app/state.rs` | `App::new` (AppKit set-up) | needs the real AppKit app; the menu bar and window checks above cover it |
| `src/app/state.rs` | `App::new` (starting the system monitor's polling) | scenarios give it fixed figures; hand check above |
| `src/app/state.rs` | `spawn_session_inner` (the first pane joining a split that has none) | `erase_group` removes a split when its last pane goes, so with no panes there is no split |
| `src/app/state.rs` | `open_workspace_in_new_window` (a workspace that is gone; a first pane that is not found) | the id comes from a card drawn from the store, the pane id from the list searched |
| `src/app/state.rs` | `save_windows`, `load_windows`, `save_session`, `restore_session` (no data folder; serialising fails) | `session_data_path` and the rest give a folder whenever there is a home; plain structs serialise |
| `src/app/state.rs` | `activate_pane` (no such pane) | every caller passes an id it has just read from the panes |
| `src/app/state.rs` | `navigate_to_workspace` (a workspace in a window with no pane) | the quick switcher lists only workspaces that have panes |
| `src/app/state.rs` | `restore_closed_session`, `restore_session` (the session just spawned not found) | `spawn_session_inner` has pushed it |
| `src/app/state.rs` | `restore_session` (no active session though one was spawned ahead) | the spawn makes it the active one when there is none |
| `src/app/state.rs` | `track_active_pane_group` (an active pane id naming no pane) | closing a pane moves or clears the active id |
| `src/app/state.rs` | `extract_selected_text` (no selection) | its one caller asks `has_selection_in` first |
| `src/app/state.rs` | `resolve_drag_in_window` (a window index past the end) | a drop is resolved in the frame it was found in; windows close afterwards |
| `src/app/state.rs` | `create_note_pane` (workspace id 0) | `WorkspaceStore::next_id` starts at 1 |
| `src/app/scrollback_saver.rs` | `Worker::handle` (`Msg::Shutdown`) | `run` leaves its loop on it before `handle` |
| `src/app/scrollback_saver.rs` | `Worker::pass` (a session gone, or no longer tracked, between being found due and captured) | `observe_all` drops dead ones first; only the UI dropping one in that instant |
| `src/app/git_worker.rs` | `GitWorker::spawn` (a job that panics, a thread that cannot start) | no job panics on purpose, and the OS does not refuse the thread |
| `src/app/git_worker.rs` | `GitWorker::spawn` (the scenarios' answering arm) | exists only for the harness |
| `src/app/watcher.rs` | `watcher_thread` (the watcher or its channel failing) | needs the OS to refuse a watcher |
| `src/app/scrollback_saver.rs` | `ScrollbackSaver::round_trip`, `send` | the thread would have to have died or hung |
| `src/app/macos_menu.rs` | `entry_of`, `perform`, `validate`, `set_title`, `show`, `new_menu`, `new_item`, `install`, `sync_macos_menu` | AppKit objects; the menu bar check above |
| `src/shortcuts.rs` | `alt_modifier_label`, `default_bindings` (the other systems' chords) | compiled branch of Windows and Linux |
| `src/shortcuts.rs` | `log_os_conflicts` (the message's arguments) | evaluated only with a logger installed |
| `src/theme.rs` | `ensure_term_contrast_inner`, `adjust_toward`, `ensure_readable` (no colour reaching the contrast) | white or black always reaches it for the ratios asked |

## Dead code found

Nothing in the app reaches these. Left as they are; removing them is a change of its own.

| File | Code |
|------|------|
| `src/theme.rs` | `current_id` |
| `src/app/drag.rs` | `DropTarget::TabBar` and `PaneArea`, and `DragPayload::Session`, are made only by tests; their arms in `resolve` and `resolve_group` |
| `src/app/drag.rs` | the three fallbacks of `resolve_group` and `resolve`: a tab not found in the split that holds it, a `(None, _)` payload that is neither a session nor a file, and the final `_` arm |
| `src/app/state.rs` | the arms of `execute_drag_action` for those (`ReorderTab`, `ExtractFromSplitAndInsert`, the `Insert…Pane` ones outside a split), `insert_pane_entry`, the `InsertTerminalInGroup` arm, `create_terminal_pane_for_session`, the session and workspace arms of `create_pane_for_payload` |
| `src/app.rs` | `PaneContextAction::Close`, `MoveToTab`, `SplitHorizontal`, `SplitVertical` in `render_window_body` (never made); the loop over the always empty `divider_drags`; the `MergeOperation::None` arms |
| `src/app/git_diff.rs`, `src/app.rs`, `src/app/ui/dialogs.rs` | `show_stage_all_confirm` is never set to true, so the "Stage all" question never shows |

## Reachable, not covered yet

`scripts/coverage.sh` still lists these. Not looked into one by one, unless a reason is given: some may turn out to be unreachable or dead.

- `src/app.rs`, in `logic` and `ui`: a quit asked by macOS, the minimum size at start, a session without a tab, memory trimmed after 30 minutes, more than 64 Markdown files, a second window's Markdown tabs, a finished long command before a shell's first prompt, a reload of a file that is not UTF-8, a diff arriving after its tab closed, diffs re-coloured on a theme change, an emptied global search, a drag resolved after its pane went
- `src/app.rs`, in `close_pane_full`, `capture_closed_session`, `capture_closed_unstarted_session`, `handle_frameless_resize` (off macOS only)
- `src/app.rs`, in `render_window_body`: what `coverage.sh` lists beyond the rows above, among them custom chords on arrow keys (a terminal takes the arrows first), a minimised window, "Searching…", the Markdown tab header, restored panes with no split layout, links with the pointer off the text, Save As of an untitled buffer that fails, conflicted files without markers or unreadable
- `src/app/state.rs`: `ensure_active_pane_visible` (a split with panes and none shown)
- `src/app/watcher.rs`: `sync_cwds` (an empty folder path, a watch the system refuses), `process_fs_events` (an event with no path to walk up, a new Markdown file over 1 MiB, other event kinds); `watcher_thread` (a `.git` watch that is refused)
- `src/renderer/terminal_pass.rs`: a selection ending on a wide character at the bottom edge, a scrollbar with no room or dragged with no pointer
