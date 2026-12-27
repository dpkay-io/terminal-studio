# Terminal Studio — Codebase Reference

GPU-accelerated terminal multiplexer in Rust using egui/eframe (wgpu renderer). Tiling terminal interface with workspaces, file browsing, git integration, and markdown preview.

## Build & Run

```
cargo build              # dev (opt-level 1)
cargo run
cargo build --release    # opt-level 3, LTO=true, codegen-units=1
cargo test               # all unit tests (1815 on macOS)
cargo test --release frame_cost -- --ignored --nocapture   # terminal frame cost
RUST_LOG=debug cargo run # enable debug logging
```

The Rust version is pinned in `rust-toolchain.toml` (1.99.1); local, CI and release builds all use it. Rust 1.100.0 couldn't compile `objc2 0.4.1`, which eframe 0.28 pulled in on macOS; eframe 0.37 no longer does. Move the pin in its own PR once build + clippy pass on the new version.

## Module Map

### Core

| File | Responsibility |
|------|---------------|
| `src/main.rs` | Entry point; eframe setup, 1280×800 viewport, decorations=false; calls `SingleInstanceGuard::try_acquire()`; tries renderers in order (wgpu, then glow) |
| `src/renderer_choice.rs` | Renderer order, `--renderer=` override, `wgpu_options()` / `power_preference()` (the integrated GPU on Linux unless `WGPU_POWER_PREF` says otherwise; eframe's choice elsewhere), `wgpu_backends()` (no Vulkan on an X server without the Present extension, e.g. Xinerama over two screens: Mesa's Vulkan X11 swapchain sends Present requests unchecked, libxcb then shuts the shared X connection and winit panics, so not even glow could start after it; a set `WGPU_BACKEND` wins), `winit_uses_x11()` (winit's own Wayland-first rule), and `another_renderer_may_help()`: no glow retry when the window system or app creation failed (that would mask the real error with winit's "EventLoop can't be recreated") |
| `src/app.rs` | `App` struct; implements `eframe::App`: `logic()` (quit request, close confirmation, restart into an update, the saver's session saves — eframe also runs it while every window is minimized or hidden, when `ui()` is skipped) and `ui()` (everything else; draws the main window into its root `Ui`, then each extra window's viewport via `render_window_body(ui)`); render dispatch to UI submodules |
| `src/theme.rs` | Design language tokens: spacing (SP_0–SP_6, `f32`) with `margin_same/xy/sides()` (egui margins are `i8`), radii (R_NONE–R_LG, `u8` like egui's `CornerRadius`), `frameless_text_edit()` (no frame, padding kept), `scroll_style()` (egui's edge fade, coasting and rubber band off), `apply_widget_metrics()` (button padding, widget height, default text sizes, animation time, panel grab: egui 0.28's values, pinned), `TextTiers::on()` (a bar's primary / secondary / tertiary text, each AA on its colour: title bar, info bar), `rgba_unmultiplied()` / `with_alpha()` (every translucent colour; egui 0.28's linear-space premultiply), typography (FONT_*), alpha/blend constants, 15-theme palette, semantic colors, WCAG contrast helpers |
| `src/workspace.rs` | `WorkspaceStore` (`find(id)`, `find_for_cwd()` — most specific folder), `Workspace`, `WindowId` — JSON persistence. When the file was lost (`lost`), new ids start at the time now (`first_id`, kept in the file), so notes, tabs and windows of a lost workspace never become a new one's |
| `src/notes/store.rs` | `NoteStore`: the UI side of the notes — each note's text, saves sent `SAVE_DEBOUNCE` (400 ms) after typing pauses (at most `SAVE_MAX_DELAY`, 2 s), outside edits taken in (merged with edits not saved yet), `set_link()` (`None` = the app's own file again), `status()`, `flush()` on quit/restart and on drop. Never touches files on the UI thread; `sync()` runs every frame and, when nothing changed, only hashes the workspaces' ids and names (a link change asks for new watch targets itself) |
| `src/notes/worker.rs` | `NoteWorker` / `Worker`: the one `note-sync` thread that reads and writes note files. Per note: last text, stamp, version; a save built on an older version or racing an outside edit is merged, never overwritten; polls every `POLL_INTERVAL` (1 s); relink merges new file + old file + unsaved edits and sets the own file aside as `<name>.md.bak`; never writes over a file it could not read; only a relink moves a note to or from a linked file |
| `src/notes/merge.rs` | `merge_note_texts(theirs, ours)`: theirs as is, plus every paragraph of ours it doesn't contain (trimmed text match), so shared text appears once; CRLF-aware. Pure |
| `src/notes/target.rs` | `NoteKey` (workspace id / `None` = Other), `NoteTarget` (own vs linked), `own_note_path()`, `backup_path()`, `sanitize_name()` |
| `src/notes/links.rs` | `NoteLinks`: `notes/links.json` (`{"general": path, "<id>": path}`) |
| `src/notes/disk.rs` | `read_note()` / `write_note()` / `stamp()` (mtime + length + file or not: a folder put in a note's place has a stamp, so its removal is noticed); ≤ `util::MAX_TEXT_FILE_BYTES`, UTF-8 only; an emptied own note removes its file, a linked file is never removed |
| `src/notes/legacy.rs` | One-off move of the old `notes.json` into note files |
| `src/pane_tree.rs` | `PaneNode` tree (Leaf/Split), `SplitDir`, `split_rect()` — recursive pane splitting within tabs |
| `src/logging.rs` | `LogLevel` enum, `LogGuard`; non-blocking daily-rotated file logging via tracing-appender; 7-day retention cleanup; `load_configured_level()` partial settings parse |
| `src/single_instance.rs` | `SingleInstanceGuard`: Windows `CreateMutexW` / Unix `flock`; bypass with `--no-singleton` |
| `src/app_files.rs` | The app's own JSON files: every one is read (`load()` / `load_from()`: a damaged or unreadable one is kept under another name) and written (`save()` / `save_to()` / `save_text()`) here, so a problem is never only a line in the log. `problems()`: what was lost at the start (`Lost`) and whose latest save failed (`Unsaved`, gone once a save works); `revision()` changes with them and asks the window (`show_in()`) for a frame. Shown by `ui/app_files_notice.rs`. A failed save's text is kept and tried again (`save_again()`: the scrollback saver every 5 s, and at the end); `read()` returns it meanwhile. `give_up()`: a file that can't be used is kept under another name; when that fails, before the first save, which fails too until it works, so nothing is ever written over a file that could be neither read nor kept |
| `src/util.rs` | `load_json()` (`JsonFile`: read, missing, damaged — with its copy, the one an earlier start made or a new one that never replaces another — or unreadable, after a few tries; it never moves or removes anything), `safe_json_load()`, `set_aside()` (moves a file or folder to its `free_backup_path()`: `<name>.bak`, or `<name>.<time>.bak` when that is taken, so nothing set aside is ever replaced), `atomic_write()` (keeps the file's permissions), directory expansion, panic handler, `is_markdown_path()` / `MARKDOWN_EXTENSIONS` / `PLAIN_TEXT_EXTENSIONS`, `reveal_in_file_manager()` (a file not written yet is shown by its folder) |
| `src/egui_test_frames.rs` | Tests only: `run_ui()` / `run_pass()` run one headless egui frame and clear its texture uploads (epaint asserts they are never dropped unapplied) |
| `src/x11_probe.rs` | `default_display_has_present()`: asks `$DISPLAY`'s X server (`XQueryExtension`, libX11 loaded at runtime, its own connection closed at once) whether it has Present, before wgpu picks a backend; `None` without libX11 or a server, and off Linux |
| `src/os_cursor.rs` | The pointer's screen position asked of the OS (CoreGraphics / `GetCursorPos` / X11 `XQueryPointer` via runtime-loaded libX11), and `to_window_points()`. Needed while files are dragged in from another app: winit 0.30 gives hovered/dropped files no position and the window gets no mouse moves then |
| `src/macos_key_repeat.rs` | macOS only: a held key repeats instead of opening the accent menu, whose choice never reaches a winit window (the app's own default for `ApplePressAndHoldEnabled`; the user's `defaults write` wins) |

### Terminal & PTY

| File | Responsibility |
|------|---------------|
| `src/terminal/selection.rs` | `GridPoint` (grid line: 0 = top of the live screen, negative = history, so a selection survives scrolling), `TermSelection` (anchor/head, `on_screen()` clipping), `selected_text()` (the whole selection, also what is scrolled out of view), `SelectionAutoscroll` (`step()`: lines to scroll this frame while a drag holds the pointer past the top or bottom edge, faster further out, frame-rate independent). Pure. A wide character is taken whole, with its combining marks (`cell_text`); `word_at()` crosses wide characters |
| `src/terminal/cell_text.rs` | `push_cell_text()` (a cell's character with its combining marks; nothing for the second half of a wide one), `marks()`, `is_second_half()`: the one reading of a cell for copying, scrollback, search and drawing |
| `src/terminal/mod.rs` | `Session` struct wrapping `Term<EventProxy>`; `EventProxy` (`EventListener` impl); `TermSize` (`Dimensions` impl) |
| `src/terminal/tests.rs` | 12 terminal emulator tests using `alacritty_terminal` APIs |
| `src/pty/mod.rs` | `SessionManager`: spawn/resize PTY sessions; `ShellKind` enum (Windows: Bash is Git Bash / MSYS bash only, listed when found; WSL is its own entry, listed when a distro is installed); each session gets dedicated reader/writer threads |
| `src/pty/bash_locator.rs` | Which bash.exe "Bash" runs on Windows (pure rules + `windows_sys_probe`, cached): Git for Windows' `bin\bash.exe` (registry `GitForWindows` InstallPath, Git folders on PATH, the usual install folders), then an MSYS bash on PATH, never the WSL launcher (`System32` / `WindowsApps` `bash.exe`) unless nothing else exists. Git Bash runs as a login shell (`--login -i`, `CHERE_INVOKING=1` keeps the start folder) with a prompt hook that reports `file:///C:/…` (OSC 7), not MSYS's `/c/…` |
| `src/pty/reader.rs` | Dedicated reader thread per PTY: tee-parses OSC 7 with `vte 0.13`, feeds rest to alacritty `Processor` in 4KB chunks (`advance_chunk`: feed, keep a scrolled-up view in place, bump the content generation) under the session's output gate; each chunk's write lock is released with `unlock_fair` so a waiting frame gets it. With "Scroll on output" on (`Session.follow_output`) new output scrolls to the bottom |
| `src/pty/shell_integration.rs` | Shell prompt integration helpers; OSC 7 injection for bash/zsh/fish |
| `src/pty/foreground.rs` | Platform-specific foreground process detection (Windows toolhelp / Linux /proc / macOS `ps` plus `macos_args`). `ForegroundProcess.args_known`: false when the arguments are a guess (macOS without exact ones, a Windows program known by name only) or not all of them (`Arguments`: an empty one was left out, or one is not text) — such a command is never run again |
| `src/pty/macos_args.rs` | macOS only: a process's exact arguments (`sysctl KERN_PROCARGS2`; own processes only, not `sudo`'s); `ps` prints them joined by spaces |
| `src/pty/console_job.rs` | Windows only: a job that ends the terminals' `conhost.exe` once the app **and** every shell are gone, so an app that crashed, was ended by force or restarted into an update leaves no hidden console. Each shell holds the job open too: a console ended with the app would leave its programs running. Shells are never in the job (a window opened from a terminal outlives the app) |
| `src/pty/process_tree.rs` | `ProcessTree` (Windows; pure): the program running under a shell, and all its descendants. Windows gives a parent only by process id and reuses ids, so a process counts as a child only if it started no earlier than its parent (start time unknown: not a child; the console job uses the same rule) — else a system process could be saved as the terminal's command (`& wininit.exe`) and typed into it after a restart. Shells are looked through, Git Bash too: its `bash.exe` starts the real one |
| `src/pty/foreground_worker.rs` | `ForegroundWorker`: background thread polling foreground detection every 500ms; UI reads from cache. Each terminal's Claude conversation: by the Claude process's `~/.claude/sessions/<pid>.json` (certain; takes the id from a terminal that guessed it), else the newest one in its folder no other terminal holds (a guess never takes another terminal's id). Asks for a frame when a program has changed |
| `src/renderer/mod.rs` | Re-export of `terminal_pass` |
| `src/renderer/terminal_pass.rs` | `TerminalView`, `TerminalGeometry` (`nearest_cell()`: the cell under or nearest a point, also outside the grid), `TerminalSnapshot` — cell rendering using `alacritty_terminal` grid API. Each session keeps the snapshot it was last drawn from (`SessionEntry.render_snapshot`); a frame waits at most `LOCK_WAIT_BUDGET` (2 ms) for the lock, else paints that snapshot — never a blank terminal. The cells are copied again only when `term_mesh::ContentKey` changed, and painted as the snapshot's kept mesh; cursor, selection and scrollbar are drawn over it each frame. `caret_rect()`: where the cursor is, for input methods |
| `src/renderer/term_mesh.rs` | A terminal's cells as one kept mesh: `ContentKey` (content generation, scroll position, size, theme: when to copy cells again), `PaintKey` (that copy, position, cell size, font size, pixels per point, `AtlasStamp`: when to rebuild), `cell_shapes()` (background runs, each glyph at its grid position, bold twice, wide centred, underline/strike runs), `tessellate()`. `AtlasStamp`: a probe galley laid out each frame comes back as the same `Arc` until egui clears its font atlas, which a kept mesh points into. `AtlasGrowthFix` (an egui plugin, registered on first use): text laid out later in a frame can make the atlas taller after a kept mesh was painted, so each pass's output rescales those meshes' texture coordinates before egui tessellates |

### App State & Logic (`src/app/`)

| File | Responsibility |
|------|---------------|
| `src/app/state.rs` | Core app state initialization; session/pane/workspace restoration from persisted JSON; `pane_group()` / `pane_workspace()` (`pane_group_by()`, pure): a pane's workspace — its folder first, then the workspace recorded on it, then the one it was opened in, never a deleted one (a new file not saved yet: the one it was made for, whatever folder Save As would start in); the single source for tab grouping, the workspace filter and every workspace colour (row, tab, split header, title bar). `shown_group()` / `shown_workspace()`: the focused pane's workspace, which the title bar and the highlighted workspace card show |
| `src/app/fonts.rs` | Font definitions: the OS's UI font first for UI text (San Francisco `SFNS.ttf` at its Text optical size, `UI_OPTICAL_SIZE`; Segoe UI; on Linux the desktop's font — GNOME's `gsettings` font-name or KDE's kdeglobals `[General] font=`, resolved by `fc-match` — then `fc-match sans-serif`, then Ubuntu / Noto Sans / Cantarell / DejaVu Sans, else the bundled Inter Regular in `assets/fonts/`, OFL 1.1, Linux builds only; each helper capped at 1 s), looked up on a `font-lookup` thread started in `main` (`prefetch`), then egui's fonts, then memory-mapped system fallbacks per OS (symbols, dingbats ✓✕✗, CJK, Hangul) so those don't render as boxes. Every font file is checked with egui's parser (skrifa) before egui gets it — egui panics on one it can't read — and the next candidate is used. Monospace (terminal, code) is egui's, unchanged |
| `src/app/pane_state.rs` | `PaneState`: pane list management, active pane tracking, next ID counters, tree management; `shown_pane_ids_into()` (the tab each split on screen shows, into a reused buffer); `terminal_pane_of()` (the pane showing a terminal: the focused one when it does — Copy / Paste flash it); `pane_sections_into()`: each pane's left nav section, the one map the nav order and the session list's sections both read; `focus_clicked_split()`: a click focuses its split unless the click closed it; `take_split_change()`: whether a split was made, or a tab joined one while there were splits (`split_focused_group` / `add_pane_to_group` / `move_pane_to_group` mark it) |
| `src/app/deferred_terminals.rs` | `start_shown_restored_sessions()`: a restored session waits as `DeferredTerminal` until a split shows it — any split, not only the focused one — then starts with its saved output, name and pending command. One that can't start keeps its tab with all of that and starts later (`not_started.rs`) |
| `src/app/not_started.rs` | `NotStarted` (`Soon`: more than the spawn guard's five in five seconds; `TooMany`: 30 run; `Failed`: tried again on Try Again or when shown again; `Stopped`: the breaker tripped): why a restored session on screen is not running, and what its tab says; `NotStartedTabs`, per window (`WindowView`). Pure |
| `src/app/spawn_guard.rs` | `SpawnGuard`: at most 5 sessions start per 5 s (`check()`: a refusal is a strike, three windows of them trip it until a restart); `next()` tells a restored session when it may start, which is no attempt |
| `src/app/editor_texts.rs` | `EditorTexts`: the text each file / note editor pane's text box edits this frame, copied out (`get_or_load`) only when the box is drawn — hidden tabs and previews copy nothing — and written back only when the box reported an edit (`into_edited`) by `App::apply_edited_texts()`, before anything asked for in that frame saves or closes a tab; `pane_text()` reads a pane's text without copying |
| `src/app/pane.rs` | `PaneEntry`, `SessionEntry`, `PaneContent` enum, `TermSelection` (re-exported from `terminal::selection`); `FileEditorState::write_to_disk()` (the one save path), `has_unsaved_changes()`, and `apply_edit()` / `apply_file_text()` / `mark_saved()`, which compare the buffer to a hash of the file's text so undoing back to it clears the `*` |
| `src/app/tab_focus.rs` | What is shown after a tab leaves a split, one rule for every close (split ✖, ⇧⌘W, tab bar, session list, close all, an exited shell) and for a tab dragged out: a split that loses the tab it showed shows its tab used last (`last_active_at`); the focus moves only when the focused tab closed — to its split's new tab, or, when that split is gone, the tab used last anywhere. Ties: a tab already shown, then the newer one; tabs the list's filters show first. `PaneState::most_recent_of()` / `leave_group()` / `remove_tabs()` (pure), `App::remove_closing_tabs()` / `focus_after_tabs_closed()` |
| `src/app/close_guard.rs` | `request_close_tab()` / `TabClose`: every single-tab close (header ✖, ⇧⌘W, pane menu, session list ✕/middle click/menu) asks "Save changes?" first when the tab has unsaved edits; a close only asks (`AskedClose`): `run_asked_closes()` does it at the end of the window's frame, once what was typed in that frame is in the tabs; `has_unsaved_changes()` / `unsaved_count()` |
| `src/app/save_as.rs` | `save_files()`: saves the tabs asked for in this frame, a new file through the system's Save As picker (`ask_for_file()`, on its own thread), `finish_save_as()`: what was picked, in the frame of the window it was asked in (`SaveAsAnswers`) |
| `src/app/saved_output.rs` | `HeldOutput`: a file of saved terminal output that the saver doesn't delete until it is read (a closed tab's, read on a thread); one that can't be read, or that nothing else could store, is moved out of the folder instead of deleted (`KeptOutput::move_out()`, which the saver tries every 5 s and with each session write) |
| `src/app/closed_session_saves.rs` | `ClosedSessionSaves`: the threads that record closed terminals for Recently Closed; the app's end waits for them. Each reads its terminal at once, but records it only on its `Turn`, so they are listed in the order they were closed (one that hangs holds up the others for 3 s at most) |
| `src/app/zoomed_split.rs` | Zoom pane (⇧⌘Z / Ctrl+Shift+Z, the palette): the focused split fills the window for now (`PaneState.zoomed_group_id`, per window, not saved); `drawn_layout()` is what is drawn. It ends when the focus goes to another split, the split is gone or only one is left (`settle_zoomed_split()`). Its bar shows ❐ (show all splits) in place of ⊡ |
| `src/app/split_terminal.rs` | `split_beside()`: the terminal in a new split beside a tab, for every way to split: that tab's folder (a tab without one: where any new tab starts), and the shell of its terminal, else the configured one; made in the new tab's scope |
| `src/app/markdown_loads.rs` | `MarkdownLoads`: the Markdown files programs name, read on a thread for the right panel of the window whose terminal named them |
| `src/app/folders_on_show.rs` | `folders_on_show()`: the folder of each window's focused tab, watched beside the terminals' folders, and asked for as soon as it is on show (a file's tab may be alone in its folder) |
| `src/app/save_guard.rs` | `save_file_pane()`: the one way a tab is saved to its own file (⌘S, "Save" when closing). It reads the file first and asks (`PendingReplace`) before a save that would destroy something: another version than the edits began from (`FileEditorState::saved_text_hash`, `unseen_file_text`; both kept over a restart), text that isn't UTF-8, or a file that can't be read. Without unsaved edits a changed file is loaded instead of written |
| `src/app/file_text.rs` | Every read of a file tab's text, on its own thread: `read_file_pane()` (opened, dropped, changed on disk, "Use File's Version"), `apply_file_reads()`, `read_stale_files()`; `shown_text()` (`�` for what isn't UTF-8). An earlier read never replaces what a later one, or a save, has set |
| `src/app/session_state.rs` | `SessionState`: session list management, find/add/remove operations |
| `src/app/settings.rs` | `AppSettings`, `CursorStyle` enum; user settings (theme, fonts, cursor, scrollback, `nav_stable_rows` — left nav rows that stay in place, default 7, 0–100; `workspace_stable_rows` — workspace list rows that stay in place, default 5, 0–100; `workspace_color_on_titlebar`, default on; `show_tab_bar`, default off; `info_bar_position`, default Bottom); JSON persistence (`save()`: whether it worked); after a lost file the most closed terminals are kept, as closing one deletes those beyond the number; `sanitized()` clamps hand-edited values on load |
| `src/app/input.rs` | `key_to_pty_bytes()`: keyboard→PTY byte translation (Ctrl+A–Z, arrows, function keys, modifiers); `paste_bytes()` (bracketed paste when the program asked, of the control characters only tab and line breaks: any other could end it early), `shell_quote_path()`. The arrows, Home and End follow the application cursor mode (`TermMode::APP_CURSOR`); Ctrl+Space, 2, [, \, ], 6, / and - send their control characters; without bracketed paste a line break is pasted as Enter (CR) |
| `src/app/term_mouse.rs` | Mouse reports to the program in a terminal: `MouseModes` (what it asked for: clicks, drags, every move, the wheel), `MouseReports` (one report per cell moved over; a drag and its release go to the terminal pressed in, also outside it; per window: `WindowView.mouse_reports`), Shift keeps the mouse for the app, Alt / Ctrl go with the report |
| `src/app/term_typing.rs` | `type_into_terminal()` / `press_terminal_key()`: everything typed or pasted into a terminal goes through here; one that submits a command (`submits_a_command()`) starts its time, so that the finished mark follows |
| `src/app/term_ime.rs` | Input methods in a terminal (Japanese, Chinese, Korean, dead keys): `TerminalIme`, the text being composed drawn at the terminal's cursor (`TerminalGeometry::caret_rect()`), typed once chosen; off on macOS while Option is held. Per window (`WindowView.terminal_ime`); given up in a frame in which no terminal listens (`end_frame()`). A focused terminal must not call `request_focus` again: each call ends the composition (`pane_renderer::hold_keyboard()`) |
| `src/app/empty_preedits.rs` | `EmptyPreedits` (egui plugin): drops an input method's empty compositions that say nothing new (under Wayland each can cause the next, a redraw without end) |
| `src/app/typing_order.rs` | `TypingOrder` (egui plugin): a click that follows typing in the same frame waits for the next one, per window, so the text lands where it was typed. `order_now()` does it early for the main window, before `raw_input_hook` takes the navigation keys out |
| `src/app/title.rs` | `effective_title()`: workspace+session title formatting; `session_title()`: a user-given (pinned) name word for word, else `effective_title` — behind `App::session_label()`, the one terminal name for rows, split headers, window title and saved sessions |
| `src/app/run_again.rs` | `command_to_run_again(program, shell)`: the line that starts a terminal's program again (restore, duplicate), quoted for the shell it is typed into (PowerShell or Unix-like). `None` when it can't be right for certain: guessed arguments, a control character (typed, a tab completes a file name), ones Windows PowerShell or Git Bash (Unix-like paths) would change, Command Prompt, WSL. Restored terminals start in the configured shell, which the saved line is written for |
| `src/app/feedback.rs` | `FlashManager`, `FlashTarget`, `FlashKind`: subtle UI flash feedback (copy, paste, error) with auto-fade |
| `src/app/markdown.rs` | `render_markdown()` / `render_markdown_zoomed()` (every size × the pane's zoom, `RenderCtx::px`): headers, bold, code blocks, lists, blockquotes, links |
| `src/app/persistence.rs` | `AppSession`, `SavedPane`, `SavedPaneContent`, `SavedSession`; JSON serialization; session restore. `load_session()`: with a `session.json` that can't be used, `active_scrollback/` is set aside with a copy of it, since the next save prunes what the JSON doesn't name (if it can't be set aside, `ScrollbackSaver::set_aside()` moves the files out one by one with each session write and never prunes one still there). A restored session that was never opened keeps its scrollback file across saves (`SavedPaneContent::DeferredTerminal.scrollback_file`); running sessions' files are written under a per-save stamp so they never overwrite it |
| `src/app/multi_window.rs` | `ExtraWindow`, `WindowState`, `WindowView`; egui multi-viewport for workspaces. `ask_to_close()` / `take_closing()`: a window leaves `extra_windows` only when the frame is over, as a frame goes through the windows by their position (one that shut itself or another in mid-frame crashed the app). `DeferredSaves`: a save asked for during an extra window's frame (its view is swapped into `App` by `App::with_window_view`) waits until the view is swapped back, so it never writes one window's state as another's. Each window keeps the title it last sent (`WindowView.last_title_sent`): sending one asks for a frame, so windows sharing it never stopped drawing |
| `src/app/window_splits.rs` | `WindowSplits`: each window's own splits. The list of tabs is the app's, which splits there are and which tabs each holds is a window's, and a tab is in one window at a time. `PaneState` holds the splits of the window being drawn (`swap_splits()`); `PaneState.elsewhere` says which tabs the others hold (`learn_tabs_elsewhere()`, `other_window_of()`, `where_tabs_are()`), `adopt_new_tabs()` puts a tab no window has into the focused split (new tabs; in the main window also a closed window's: `leave_rest_to_main()` keeps those out of the others), `tabs_taken()` / `take_tabs_from()` let the window a tab was in go of it, `focus_to_repair()`; saved per window (`saved_layout()`, `restored()`, `keep_ids_new()`: split ids are never shared between windows). Pure |
| `src/app/window_tabs.rs` | The app's side of it: `settle_windows()` between two windows' frames, a tab or workspace asked for elsewhere brings that window forward with it focused (`focus_in_its_window()`, `window_of_workspace()`, `focus_asked_window()`), `open_workspace_here()` ("Open here": every tab the workspace has), `let_filters_show()` (the session list's filters never hide what was just asked for; beside other splits all workspaces are shown; each window's filter is saved with its splits), no window stays on a deleted workspace |
| `src/app/window_state.rs` | OS window state: minimized/fullscreen reads that are right per platform, maximize/fullscreen toggles, `minimize()`. On macOS, minimize and zoom go through AppKit (`macos_objc`): `ViewportCommand::Minimized(true)` sets egui's cached flag, nothing clears it there, and eframe 0.37 then never draws the restored window again |
| `src/app/quit.rs` | `App::quit_app()` / `close_main_window()`: every quit (the quit dialog, the main window's close button, macOS ⌘Q) closes the main window, which ends the app, from whichever window it is asked in. The quit dialog is drawn in every open window |
| `src/app/restart.rs` | Restarting into an installed update: the Restart pill / Settings button only ask for it (`request_restart`), and the main window's frame saves and restarts (`restart_if_due`), since a restart exits at once and a save from an extra window's frame would wait |
| `src/app/workspace_ui.rs` | What the workspace dialogs hold and the checks their buttons follow (pure): `ColorChoice` (preset swatch or custom), `WorkspaceDialog`, `WorkspaceEditDialog`, `OpenFolderDialog` / `FolderEntry` / `EntryCheck` — one or more folders, `add_folders()` (a second pick or drop joins the open dialog), names and colours free of the store and of each other |
| `src/app/workspace_colors.rs` | `PRESET_COLORS`, `pick_distinct_colors()`: each new workspace's colour is the candidate (presets first, then 24 hues × 3 tones) farthest in OKLab from every colour in use and every one picked before it; presets win close calls. Pure |
| `src/app/open_paths.rs` | Opening what was picked or dropped: `pick_paths_async()` (`PathPick`: folders or files, multi-select system picker on its own thread; the choice is sorted like a drop), `process_open_requests()`, `show_open_folders()`, `open_folders()` (saves/updates each workspace, one terminal per folder via `spawn_terminal_pane`, first folder focused), `open_file_in_editor()` — the one path that opens a file in an editor (file browser, Markdown, palette, git, drops) |
| `src/app/notes_link.rs` | `run_note_link_actions()`, the note file pickers (Markdown or text files; on a `note-file-picker` thread; the path is canonicalised there so a symlink stays a link), `NoteFilePicks`, `link_picked_note_files()`, `notes_header_info()` |
| `src/app/preview_shortcut.rs` | Toggle Markdown preview (⇧⌘M / Ctrl+Shift+M, command palette): the right panel's notes while the keyboard is in them (text box or preview, which takes the keyboard when clicked), else the active Markdown file editor or notes pane, else the shown notes (`preview_target()`, pure); works while typing; `toggle_pane_preview()` (shared with the panes' buttons), `preview_tips()` (the toggles' hover text with the chord) |
| `src/app/pending_open.rs` | `OpenQueue` / `OpenRequest`: folders and files to open from a background thread (picker, sorted drops), tagged with the window they were asked in; each window's frame takes only its own |
| `src/app/os_drop.rs` | Files and folders dragged in from the OS. `zone_at()`: over a terminal = paste its shell-quoted paths there, anywhere else = open (files in the split dropped on); pointer unknown = paste into the focused terminal or open. `sort_dropped()` (folders / text files ≤ 16 MB / skipped) runs on a thread; the hovered zone is lit up and labelled |
| `src/app/worker_manager.rs` | Thread lifecycle management; cleanup helpers |
| `src/app/scrollback_saver.rs` | `ScrollbackSaver`: saves running sessions' scrollback in the background and does every write of `session.json` (the UI thread only builds the JSON). A changed session is captured once its output is quiet for `SETTLE` (10 s) or changing for `MAX_STALE` (60 s), read in slices of at most `SLICE_BUDGET` (1 ms) per read lock while output waits on the session's output gate; a capture a resize tore is dropped. After each session write it prunes the scrollback folder to the files the JSON names plus each session's latest. `adopt()` keeps a restored session's file as its latest; `capture_all_now()` + `flush()` back `App::save_session_final()` (quit, restart). Sessions are tracked by a `SaverTracking` guard on `SessionEntry` |
| `src/app/scrollback_capture.rs` | `extract_grid_as_ansi()`, `AnsiCapture` (the same capture a few lines at a time; lines are independent, so any step size gives the same bytes) |
| `src/app/claude_session.rs` | Claude Code conversations: id lookup (`sessions/<pid>.json`, or by folder skipping ids other sessions hold), `claude_project_dir_name()` (Claude's own rule: every non-alphanumeric UTF-16 unit → `-`, names over 200 chars can't be derived), `resume_plan()` / `ClaudeResume` — the one place restore, reopen and deferred start decide `claude --resume "<id>"` (transcript found in its folder, else in any project folder, run in the folder the transcript says it began in) or `claude --continue` (only when no other Claude session shares the folder), else nothing (logged) |
| `src/app/term_selection_drag.rs` | `drag_terminal_selection()`: each frame of a terminal drag-select, the head follows the pointer (`nearest_cell`) and the view scrolls while the pointer is past an edge, also with the mouse still; ends when the button is released. `cancel_terminal_selection()` |
| `src/app/new_pane_scope.rs` | `NewPaneScope::from_filters()`: the workspace and label a new tab (terminal, duplicate, New File) gets — the session list's filters first, else the active workspace — so a filtered list never hides the tab just opened (which made the split switch back to an existing tab); `untitled_file_pane()` |
| `src/app/term_context_menu.rs` | The terminal's right-click menu (Copy, Paste, Search, Select All), drawn every frame it is open — outside the terminal's input handling, which stands down while any floating layer (the menu itself) is open; `copy_terminal_selection()` / `paste_into_terminal()`, shared with ⌘C / ⌘V; `copy_key_target()` (pure): ⌘C copies the terminal holding a selection (`selection_session()`), else sends the focused one ^C (`input::INTERRUPT_BYTE`, off macOS, where ⌘C is never ^C). Copy / Paste flash the pane of the terminal copied from / pasted into |
| `src/app/key_capture.rs` | `KeyOwners`, `terminal_takes_navigation_keys()`: the terminal takes Tab, arrows and Escape from the raw input only while nothing else owns the keyboard — a file editor, an overlay, the notes, a floating layer, or any other focused widget (`other_widget_focused()`: egui's focus is not the active terminal — a search / filter / rename field, or a button Tab moved it to; the terminal's key loop stands down by the same test), so every field keeps its arrow keys, Tab moves on and Escape gives the keyboard back. `text_box_focused()`: egui keeps a `TextEditState` for it. `is_typed()`: typing, which the terminal drops when another widget drawn then had the keyboard at the end of the last frame (`widget_with_keyboard`; egui has already taken it away from that box on Escape or Enter). Escape during a tab drag cancels the drag and never reaches the terminal |
| `src/app/layout_shortcuts.rs` | `App::apply_layout_shortcut()` / `AppAction::arranges_layout()`: split, close tab, show/hide side panels, previous/next and numbered tabs, switch to last session (Ctrl+Tab) — the one handler for the terminal key loop and for an active file editor (which otherwise keeps its keys for typing); `run_held_layout_keys()` runs the Ctrl+Tab that `raw_input_hook` keeps away from a focused file editor or notes box; extra windows hold it in `hold_extra_window_keys()` and park the keyboard for that frame (egui has already read the Tab as a focus move), then `restore_parked_focus()` gives it back. `remember_keyboard()`: at the end of each window's frame, whether another widget has the keyboard |
| `src/app/actions.rs` | `App::run_action(action, ctx)`: the one place every action runs, whatever asked for it (a shortcut, the command palette, a chord on a key the terminal takes): `focus_split_towards()`, `move_tab_towards()`, `step_workspace()`, `release_keyboard()` (Focus terminal, which also closes the find bar, and Focus next / previous split) |
| `src/app/global_shortcuts.rs` | `run_global_shortcuts()`: the shortcuts that work wherever the keyboard is, also with no tab open; Escape closes the find bar or the search in all sessions only when nothing is open over it and it was not pressed in another box, which it leaves. `run_text_box_shortcuts()`: from an editor or a note also the ones that don't touch its text (`AppAction::works_while_writing()`), and Focus terminal from any box; also with no tab open. `panels_are_drawn()`: runs between the panels and the shortcuts |
| `src/app/global_search.rs` | `toggle_global_search()` / `close_global_search()`: the search in all sessions, whose box takes the keyboard when it opens, in the window it was asked in |
| `src/app/next_frame.rs` | `NextFrame`: what a shortcut, a menu or the palette asked for that a window does in its next frame (new terminal, new file, split, unsplit, a file to open or reveal, the search box that takes the keyboard: `SearchBox`…). Per window, so what is asked for in one never happens in another |
| `src/app/text_box_chords.rs` | Shortcuts egui's text box would delete text on (Ctrl+Shift+W, close tab, also deletes a word: egui ignores the Shift) and those that type a character (`Shortcut::types_text`: Alt without Ctrl or ⌘; Alt+Shift+R on Linux, any ⌥ chord of the user's own on macOS) are held before the panels draw and given back before the app reads its shortcuts, so every handler still sees them and no text box in a panel does |
| `src/app/focus_history.rs` | `FocusHistory`: the tabs a window focused, oldest first, and where Back / Forward walked to (`MAX_ENTRIES` 200). `observe()` once per window frame (a focus Back moved to is the entry under the cursor, so it isn't recorded again; a new focus after Back drops the forward part), `back()` / `forward()` (the nearest usable tab that isn't the focused one), `forget()` (closed tabs; neighbours that become the same tab merge), `can_go_forward()`. Pure |
| `src/app/back_navigation.rs` | `HistoryStep`, `App::track_focus_history()` (each window frame: observe, then the mouse's back / forward buttons), `go()`, `history_target()` (forgets closed tabs, then the nearest one the session list's filters show), `can_go(step)` (greys out ← / →), `step_history()` (pure: closed tabs leave the history, hidden ones are skipped but kept), `HistoryStep::for_action()` (the one action → step mapping: shortcuts, palette). Per window: `WindowView.focus_history`, swapped like `nav_order`. Ctrl+Tab is separate |
| `src/app/unsplit.rs` | `Unsplit` (`Split(group)` / `All`): leaving split mode without closing anything — a split's tabs join its layout sibling (which takes its space), or every tab joins the focused split. The split unsplit is what hides: the split it joins keeps the tab it shows and takes the focus. Asked for by the info bar's ⊡ (right-click: Unsplit All), a left nav split header's right-click menu, ⌥⇧⌘\ / Ctrl+Alt+Shift+\ (Unsplit; Unsplit All has no default chord) and the command palette; `App::apply_unsplit()` runs it after the splits are drawn and saves the layout |
| `src/app/nav_order_sync.rs` | `refresh_nav_order()`: feeds the window's `NavOrder` once per window frame (also while the left panel is hidden); `numbered_tab_targets()`: what ⌘1–9 open — the focused split's rows in left nav order (the whole list without splits), filtered like the list; under any sort but Auto, the focused split's tabs in their order. The Time sorts' order (`session_time_order`, no rows kept in place, held like the list). `note_split_change()`: switches the window's session list to Splits after a frame that made a split or gave one a tab (`PaneState::take_split_change`), called where each window's frame ends |
| `src/app/workspace_order_sync.rs` | `refresh_workspace_order()`: feeds the window's workspace list order (`NavOrder<u64>`) once per window frame — the session list's rule on workspaces: the top `workspace_stable_rows` cards never move on their own, one switched to from below them (`switch_group` stamps `last_activated`) moves to row 1; held while the pointer is over the list. Saved as `AppSession.workspace_order` (extra windows: `SavedWindowNavOrder.workspace_order`); with none saved it starts from the old sort (open tabs first by recency, then by name) |
| `src/app/pty_resize.rs` | `PendingResizes`: a terminal's grid follows its pane once the pane keeps a new size for `SETTLE` (150 ms; ConPTY clears the screen on every resize). A pane back at its grid's size cancels the wait, so a size it only passed through is never applied (that left the grid wider than the pane, cutting text off on the right). `grid_dim()`. Pure |
| `src/app/wheel_scroll.rs` | `wheel_lines()`: lines a wheel event scrolls a terminal — a trackpad (`Point`) 1:1 with the fingers, "Lines per scroll tick" for wheel notches (`Line`) only, a screen per `Page`. Pure |
| `src/app/view_toggles.rs` | `VIEW_TOGGLES`, `App::toggle_view()` / `view_is_open()`: the view's show/hide actions (sidebar, explorer, switcher, recently closed, settings, shortcut sheet, and the tab bar, which has no titlebar button) — the single path for titlebar buttons, shortcuts, command palette, the macOS menu bar and the Settings checkbox |
| `src/app/macos_fullscreen.rs` | macOS only: in native full screen AppKit puts the title bar winit adds for the switch (title + traffic lights) in a child strip window (`NSToolbarFullScreenWindow`) that slides down under the menu bar on hover, over the app's title bar. On every entry (and at launch for a restored window) that strip is emptied and made click-through; window style and the menu bar are left alone |
| `src/app/macos_menu.rs` | macOS only: adds Settings… to the app menu, a View menu (Hide/Show Sidebar, Hide/Show Explorer, Hide/Show Tab Bar, Switcher, Recently Closed Sessions) and Help → Keyboard Shortcuts, each showing its current shortcut. The menu never claims those keys (an item disables itself while AppKit matches a key press against its own chord), so the app's own key handling stays the only one. Clicks are queued and run by the focused window's frame |

### File System & Git (`src/app/`)

| File | Responsibility |
|------|---------------|
| `src/app/watcher.rs` | `WatchState`, `WatchCommand`, `WatchResult`; background file system watcher (notify crate); debounced git refresh. `unwatch()`: on Linux, letting go of a folder would also end every watch below it, so one inside a folder still watched is left to it, and those below the others are watched again. `ResultSender`: every result sent asks for a frame, so none waits for the pointer to move |
| `src/app/file_browser.rs` | `FileEntry`, `DirData`, `SubdirCache`; directory tree listing; file entry sorting/caching; `.gitignore` parsing |
| `src/app/ui/git_panel.rs` | `GitPanel`: the Git Diff tab, drawn from what the app hands it; what was clicked comes back as `PanelAction`s. The operation under way with Continue / Abort beneath it (so every button is in view at any width), what git refused last (`GitProblem`, with a ✕ and, for a file that seems to be in conflict still, "Mark as Resolved Anyway", above the lists), then Conflicts, Committed, Staged, Changes: one row code for all lists (`Rows`). "Working tree is clean" only of a repository that was read |
| `src/app/git_actions.rs` | What the panel's actions do (`run_git_action()`), `change_repository()`, `apply_git_results()` (each frame: states, diffs, how changes and commits went), opening a file's diff once no second click can come (`open_clicked_diff()`, per window). A file just staged shows as such at once (`files_being_staged`) until the answer for its repository is there, whatever it is. A diff is out of date (`FileDiffState.to_read`) once its repository's state was read again; `read_shown_diffs()` (each window's frame) has only those on screen read |
| `src/app/git_change.rs` | `Change` (stage, unstage, revert, delete, ignore, continue, abort, push) and how git makes it (`make()`), `Outcome`. Stage All and Unstage All (`move_all()`) go by the folder while there is no conflict and by name while there is, leaving conflicts alone; a name git refuses holds up no other (`run_apart()`, which ends at a reason that is about no name). A file with conflict markers in it can't be staged but by a second word (`anyway()` → `MarkResolved`); ↺ goes back to what is staged, the staged row's Revert to the last commit; a rename is unstaged by both names; a rebase that stops at its next conflict went on (`StoppedAgain`). Files are named with `git_cmd::by_name()`: a name is never a pattern |
| `src/app/git_state.rs` | `GitState` (changed files, `Operation` under way: merge / rebase / cherry-pick, read from the git folder, also of a worktree or submodule; `marker_lens()`: the conflict markers' length where `.gitattributes` gives one) or why git can't say |
| `src/app/git_file_diff.rs` | `FileDiff::read()`: a file at `HEAD` and now, its hunks and coloured lines, or a `notice` why there is nothing to show (not text, too large, a repository of its own, git's error). Given the `fingerprint` of the one shown, it colours and returns nothing when that still is what there is |
| `src/app/git_commits.rs` | `commit()` (a refused one gives its message and git's reason back), `last_commit()`, `unpushed()` |
| `src/app/git_cmd.rs` | Every run of git: `git()` returns what it printed or why it failed in words, stopped after the time its `Patience` allows. `by_name()`: a file as a literal pathspec, never by git's option for it, which hooks would inherit; `in_parts()`: names in as many commands as they need |
| `src/app/git_test_repo.rs` | Tests only: `TestRepo`, a throwaway repository |
| `src/app/git_diff.rs` | The inline and side-by-side diff views and the diff pane's toolbar (↑ ↓ change arrows always shown, greyed out with "No changes" when there is nothing to step to); `DiffContent` + zoom for the inline / side-by-side views |
| `src/app/conflict_parser.rs` | Conflict markers to blocks and back, byte for byte: every line keeps its ending (CRLF, no last newline), the common text of the `diff3` styles is on neither side, markers have the length the caller gives (`MARKER_LEN`, seven, unless `conflict-marker-size` says otherwise; others are text). A conflict in which it is unclear which line is the `|||||||`, `=======` or `>>>>>>>` is counted in `unclear` and not offered. Pure |
| `src/app/conflict_pane.rs` | `ConflictResolverState`: opening a conflicted file and writing each choice into it, only while the file still holds what the pane shows; otherwise nothing is written and the pane shows the file as it is now (`changed_outside`). `App::resolve_conflict()`, `open_conflict_resolver()` (an open pane is brought up to date; a file that is gone, has no markers or is not text says so in the git panel). A link stays one: its file is written |
| `src/app/git_dialogs.rs` | `GitDialogs`: the git panel's open dialogs (commit, push, revert, delete), per window (`WindowView.git_dialogs`), each with the folder and repository it was opened in (`GitPlace`): it acts there, wherever the terminal is by the time it is answered. `App::keep_refused_commit_of()` keeps a refused message of a window that closes |
| `src/app/commit_dialog.rs` | `CommitDialog`: message, Amend, and the refused commit it was opened with. `FailedCommits` keeps the messages of commits git refused, per repository, until they are committed or emptied (closing the dialog keeps them as edited; not over a restart). Git's reason and the Amend tick come back only while the last commit is still the one the refused commit was made on. An amend waits until the dialog knows the last commit (its own answer channel), and the worker amends nothing else (`Amend::Only`). Pure apart from its `App` methods |
| `src/app/gitignore_file.rs` | `pattern_for()`: a file's name as a pattern that matches it alone (from the top folder: `/a.txt`); `add_pattern()`: appends a line to a `.gitignore`; what the file holds stays byte for byte, one that can't be read is an error |
| `src/app/git_worker.rs` | `GitWorker`: the git thread (reads and quick changes in the order asked for; a read asked for twice is done once), one that reads diffs (`diff()`: each pane waits for its own answer, one at a time) and a thread for each change that may take long (`takes_long()`: push, continue; and commits), listed in `under_way()` until the state after it is read. After every change, also a refused one, the repository is read again. `take_results()` |
| `src/app/git_paths.rs` | `git status --porcelain` paths are relative to the repository root, wherever the terminal is: `status_base()` (UI: the root the watcher found, `DirData.git_root`; `App::active_git_base()`), `repo_root_or_self()` / `locate()` (workers), `git_relative()` (`/`-separated) |
| `src/app/workspace_git_worker.rs` | Workspace-scoped git worker for per-workspace git state tracking; `read()` looks at one workspace's state in place (the cards copy only what changed) |
| `src/app/diff_parser.rs` | `DiffHunk`, `DiffLine`, `DiffViewMode`, `SideBySideLine`; unified diff format parser; `new_file_hunks()` (a new file as all-added lines) |
| `src/git/parser.rs` | `FileChangeKind` enum, `GitFileStatus` struct; `git status --porcelain` parser (C-style unquoting, every unmerged pair, both names of a rename) |

### Search

| File | Responsibility |
|------|---------------|
| `src/search.rs` | `SearchState`, `SearchMatch`, `TextSearchState`; in-session terminal text search with match navigation. `FoldedLine`: a line folded for comparing that remembers each column, so highlights stay right past wide characters and letters whose lower case is longer (İ) |
| `src/search_worker.rs` | `SearchWorker`, `GlobalSearchResults`; background thread for cross-session fuzzy search |
| `src/file_search_worker.rs` | `FileSearchWorker`, `FileSearchResults`; background thread for file path fuzzy search |

### UI Components (`src/app/ui/`)

| File | Responsibility |
|------|---------------|
| `src/app/ui/titlebar.rs` | Window title bar with workspace color tint, update pill, toolbar, focus tracking; `TITLEBAR_BUTTONS` (each button's id, icon — a glyph or a drawn `titlebar_icons::ButtonIcon` —, hover text (`ButtonTip`: the panel toggles say Show / Hide for what a click does now), view toggle and hint side), drawn on every platform by one path from `TitlebarLayout`, only the window controls differ (traffic lights / – □ ×); `TitlebarText` (from `theme::TextTiers`): title, hints, the hinted buttons and ← in colours that keep WCAG AA (4.5:1) on the tint (`theme::text_on` / `faded_text_on`; a greyed-out ← fades to an icon's 3:1, `faded_icon_on`). The plain buttons (sidebar and explorer toggles, wall clock, ⚙, and – □ off macOS) are drawn by `titlebar_icon()` in those colours too (`TitlebarText::toggle_icon`: an open one keeps the accent, made readable on its fill); the hover colour every button shares is made AA on `surface1`. `button_face()`: a button's click area and hover fill, which takes the pointer even when disabled (a click never falls through to the drag area). `HistoryButton`: Back ← and Forward →, each greyed out with its own hover text when there is nowhere to go |
| `src/app/ui/titlebar_layout.rs` | `TitlebarLayout::new(&TitlebarNeeds)`: every title bar item's rectangle, all platforms (pure). Left: sidebar toggle (the corner), switcher (+hint), recently closed; middle: Back ←, Forward → and the title, centred on the bar as one group (`TitlebarNeeds.title_w`; a long title slides left up to the left buttons and is cut at the right ones); right: update pill, system monitor, ⌨ (+hint), ⚙, explorer toggle (the corner). Too narrow: hints give way, then the system monitor, then the pill, so the title keeps `TITLEBAR_MIN_TITLE_W`; narrower still (zoomed in) the buttons narrow. Nothing overlaps |
| `src/app/ui/titlebar_icons.rs` | `ButtonIcon` (`Glyph`, `Panel(PanelSide)`, `WallClock`): title bar icons drawn as vector shapes. `PanelIcon`: a window outline split where the panel sits, the panel part filled while open and empty while hidden, pixel-aligned; `ClockIcon`: face and hands at 12 and 3. Geometry pure, `paint()` only draws it |
| `src/app/ui/app_files_notice.rs` | The line under the title bar while one of the app's own files could not be read or can't be saved (`app_files`): what, why, where the old file is kept; Show in Finder, ✕ (hides it until something else goes wrong) |
| `src/app/ui/update_pill.rs` | Titlebar update pill: label and click action per `UpdateStatus` (available, downloading, installing, restart) |
| `src/app/ui/failure_box.rs` | `failure_box()`, `failure_box_to_answer()` (with a ✕ and a button that does it anyway): what git refused and why, ten rows at once and the rest scrolled to (in the git panel, from its start; a commit in its dialog, from its end, where a hook says what is wrong) |
| `src/app/ui/notes_header.rs` | `NotesHeader`: the one notes header (side panel and notes pane): the shared title row (`preview_header::TitleRow`: title ellipsised, whole on hover, a click on it does nothing — only ▼ collapses the side panel's notes; Markdown preview toggle 👁 beside it, Markdown notes only), ⚠ only while saving/linking has a problem (shown only when the whole title still fits; the ⚙ takes the problem's colour either way), notes file button ⚙ before the caller's buttons. ⚙ menu (`menu_entries()`, pure): Notes file — Default / the linked file (radio), Choose a File…, Create a New File…, Copy Path, Show in Finder |
| `src/app/ui/preview_header.rs` | The title row every Markdown view shares: `TitleRow` (title + 👁 `PreviewToggle`, an optional `TitleBadge` only while the whole title fits), `PreviewHeader` (a Markdown file pane's header: its name + 👁, as a note's), `PreviewTips`, `HeaderResponse`, `open_in_pane_button()` (the ⬜ on the side panel's notes and Markdown tab headers) |
| `src/app/ui/zoom_badge.rs` | `zoom_input()` (⌘ / Ctrl + scroll or a pinch with the pointer over a pane, nothing under a popup), `zoom_badge()` (bottom-right "125%" pill while not 100 %; click = back to 100 %) |
| `src/app/ui/not_started_view.rs` | What a restored terminal shows while its shell isn't running: why, and Try Again (also Enter, when the tab has the keyboard) when that can help; scrolls in a small split |
| `src/app/ui/note_preview.rs` | `render_note_preview(ui, text, zoom)` (a note as Markdown, via `markdown::render_markdown_zoomed`; a hint when empty), `NOTES_PLACEHOLDER`. Preview state: side panel `notes_panel_preview` (per window, saved), notes pane `NoteEditorState.show_preview` (saved; a new pane starts as the side panel is) |
| `src/app/ui/note_text_box.rs` | `note_text_box()`: the box a note is written in, shared by the right panel (one box for every workspace's note) and the notes pane. egui keeps undo by box, so each note's history is kept apart (up to 100 KB of text), and dropped once its text changed any other way than by typing in this box (a link, another program, another box) |
| `src/app/ui/pane_labels.rs` | `tab_display_text()`, `tab_tooltip_text()`, `ws_color_for_pane()` (the colour of `pane_workspace`), `pane_cwd()`: display text, tooltip, colour and path derivation for a pane — the one source for the session list row, the split header and dialogs, so an edited file reads `* name` (`! name` after a failed save) everywhere; `note_title()` ("Notes · <workspace>", "Notes · Other") for every place a note is named. No rendering |
| `src/app/ui/tab_bar.rs` | The optional row of tabs above each split (`settings.show_tab_bar`, off by default; Settings, View menu, command palette, ⌥⇧⌘T / Ctrl+Alt+Shift+T). One tab per tab the split holds, in its order: click shows it, double-click renames a terminal, ✕ / middle click close it like the split's ✖, right-click gives the session-list row's menu (`App::pane_menu`), drag reorders it, moves it into a gap in another split's tab bar (`DropTarget::GroupTabBar`) or splits it off at an edge. Actions run through the session list's `process_tab_actions`; the info bar below keeps the split buttons |
| `src/app/ui/info_bar.rs` | The pane header for each split: identity text (ellipsised, full text on hover), position toggle, hide, split ⊞ ⊟, unsplit ⊡ (only while there are splits; right-click: Unsplit All), ✖ closes the tab the split shows (right-click: close all tabs in the split, confirmed when more than one). A bar too narrow for all of them leaves out buttons, the most needed last (`MOST_NEEDED`: ✖, ⊡, hide, position, ⊟, ⊞), never drawing past its split; `info_bar_layout()` places the buttons and gives the text the rest. Position/hidden is per split (`EditorGroup.info_bar`, saved with the group layout; unset follows `settings.info_bar_position` (default Bottom), which is the place the user last moved a bar to — hiding one doesn't change it, and a revealed bar goes there). A hidden bar's ℹ reveal button only appears while the pointer is in the pane's top-right corner. `info_bar_colours()`: the bar's colour (focused split a little lighter) and its text and icon colours (`theme::TextTiers`), worked out on that exact colour so every icon reads on any workspace colour |
| `src/app/ui/split_divider.rs` | The divider between two splits: line + grab dots on hover, drag to resize (`ratio_at()`: at the pointer, minus where it was grabbed — egui reports a drag only past its threshold, the divider also taking clicks), right-click menu "Switch to Top and Bottom" / "Switch to Side by Side" (`flip_label()`), hover text saying both. Drawing only records `SplitEdit`s (`Resize` / `Flip`); `App::apply_split_edits()` applies them after the splits are drawn (`apply_to_layout()`, pure; a flip saves the session; the older in-tab trees still resize) |
| `src/app/ui/pane_renderer.rs` | `RenderCtx`, `PaneContextAction`; recursive pane tree renderer; terminal/editor/diff/notes dispatch. Document panes (file editor, its Markdown preview, notes pane, diff) read `document_zoom()` and draw `document_zoom_badge()`; text styles are scaled inside their scroll areas (headers stay as they are); zoom requests are applied after the group is drawn, with a repaint. `split_takes_the_keyboard()`: a primary press in a split's content (not on a popup over it, not within the grab strip of its edges) focuses it, so starting a text selection focuses that terminal; on its bar or edges only a click does, so a tab dragged from a split's bar or a divider dragged never moves the focus |
| `src/app/find_in_tab.rs` | `App::toggle_find()` (⌘F and the command palette): the find bar of the focused terminal, or of a file or note; a restored terminal that isn't running has none, nor has a window with no tab; `close_find()` |
| `src/app/content_zoom.rs` | `PaneZoom` (each pane's zoom, kept in `PaneState.zoom`, closed panes forgotten each frame; saved with the pane as `SavedPane.zoom` once it has settled for `SAVE_SETTLE` (1 s), `restored_zoom()` clamps a saved value), `zoomed()` (0.5–3×; the exact value is kept, so small wheel steps at any frame rate add up), `shown_zoom()` (within `SNAP_TO_DEFAULT` of 100 % shows and draws as 100 %), `scale_text_styles()`, `ZoomRequest`, `percent_label()`. Terminals never zoom; the conflict resolver's lines do (its toolbar doesn't). ⌘= / ⌘+ / ⌘- / ⌘0 zoom the whole window (`window_zoom`), separately. Pure |
| `src/app/window_zoom.rs` | Whole-window zoom (egui's `zoom_factor`): ⌘= / ⌘+ in, ⌘- out, ⌘0 back to 100 % (Ctrl off macOS), as the app's own exact-match shortcuts (`AppAction::ZoomWindow*`). `disable_builtin_shortcuts()`: egui's built-in zoom keys ignore Shift/Alt and fire after the frame (⇧⌘- split *and* zoomed out), so they are off; egui's quit key is off where it is Ctrl+Q (the terminal's) |
| `src/app/ui/command_palette.rs` | Command palette: action search/filter/dispatch; keyboard-driven execution |
| `src/app/ui/find_bar.rs` | `FindBar`: the find bar over a terminal, file, note or diff (box, ▲ ▼, "3/12"; Enter / F3 only while the box has the keyboard). It takes the keyboard as it opens and from its own tab, never from a dialog or another text box the user went to. What it finds in is the caller's |
| `src/app/ui/open_folders_dialog.rs` | The Open Folder dialog: one folder gets the full form (path, "inside workspace" note with Open-instead, shell, Save as Workspace, name, colour); several get a compact row each (tick, colour swatch that expands the colour choices inline, name, path) |
| `src/app/ui/new_label_dialog.rs` | `NewLabelDialog`: the New Label dialog (name and icon; Enter creates, the name box takes the keyboard) |
| `src/app/ui/color_choice.rs` | `color_choices()`: the preset swatches plus a custom swatch whose picker opens inline — every workspace dialog uses it. Dialogs float on egui's `Tooltip` layer and egui popups open on `Foreground`, behind them, so nothing here is a popup. The chosen swatch shows a ✓ (`SWATCH_CHOSEN_GLYPH`); a custom or automatic colour outside the presets is shown chosen on the custom swatch |
| `src/app/ui/dialogs.rs` | Modal dialogs: new session, new workspace, close confirmation, "Save changes?" for one unsaved tab, git commit/push, about. `request_close_all()` asks when a close covers more than one tab or any unsaved one; one saved tab closes at once. Close-all and quit say how many files have unsaved changes |
| `src/app/ui/replace_file_dialog.rs` | "Replace “name”?": Replace File / Use File's Version (only for another version; the edits go once it has been read) / Cancel; Enter answers nothing |
| `src/app/ui/settings_overlay.rs` | Settings panel: theme picker, cursor style, font size, scrollback, keybinding editor |
| `src/app/ui/search_bar.rs` | Reusable search input widget; persistent focus tracking |
| `src/app/ui/debounce.rs` | `Debouncer<T>`: time-based debouncing for input fields |
| `src/app/ui/left_panel/session_list.rs` | The single session navigator: split sections (each split's header ends in +, a new terminal in that split; its right-click menu lists every shell and New File for that split above Unsplit — `new_tab_menu_items()`, shared with "+ New"; `SessionListActions.new_in_split`, run through `PaneState::aim_new_tab_at`), three-state row highlighting, row chrome and interactions, "+New" menu (Open Folder… picks several), fuzzy filter, workspace filter dropdown; rows drawn from the window's sort (`list_sort`, ⇅ before Duplicate; a row under two labels is drawn twice, each copy with its own widget ids, and a rename opens in the copy it was asked from — `RenameSite`); the lists and maps it sorts and groups with each frame are kept in `SessionListBufs` and the filter matcher on `App`, so they are built only while they grow (each row's label text is still built per frame); dragging a row onto another follows `list_sort::row_drop`: Auto places it in the left nav only within its section (`DropTarget::NavRow`), Auto and Splits move its tab to that place in the row's split — reordered there or moved in from another split (`DropTarget::GroupTabBar`, as the tab bar does); sorted lists take no row drop; a line shows where. Section names end in … with the whole name on hover. Row menu: Rename (pins the name on the session — `Session::pin_title` — so prompt hooks and programs can't replace it; an empty name goes back to the automatic one; a restored session not started yet is renamed too, and the pin applies when it starts; saved with the session and closed-session records), Copy path, Show in Finder/File Explorer (`util::REVEAL_IN_FILE_MANAGER_LABEL`) |
| `src/app/ui/left_panel/sections.rs` | `section_labels_into()` (each split's name into a kept buffer: Left / Right / Top / Bottom borrowed, Split N built only for three or more), `RowState`: split-section grouping and naming, row prominence. Pure — no `egui::Ui`, so it is unit-testable |
| `src/app/ui/left_panel/nav_order.rs` | `NavOrder<Id>`, `NavItem<Id>` / `NavPane`, `SectionKey`: the left nav row order (also the workspace list's, by workspace id). Per split section, the top `nav_stable_rows` rows never move on their own; a session activated from below them (or new once they are full) moves to the section's row 1. Read from each pane's `last_active_at`; activations are held while the pointer is over the list, then applied oldest first; a pane changing section goes to the end of its new one at once (panes moving together keep their order), then follows the rule there if the move activated it. `place()` / `would_move()`: a row dragged next to another of its section. Saved as `AppSession.nav_order` (extra windows: `window_nav_orders`). Pure |
| `src/app/ui/left_panel/list_sort.rs` | `SessionSort` (Auto, Time, Name, Workspace, Labels, Splits) / `WorkspaceSort` (Auto, Time, Name), saved by name (unknown → Auto); `SortedRows::sort()`: the groups and order each sort draws (Auto = the nav order in split sections; Splits = each split's tab order; Workspace / Labels = headed groups by name / label-list order, rows in Auto's order, a row under each of its labels, each copy numbered — `copies_of()`, `rename_copy()`; Name A–Z ignoring case, also beyond ASCII; Time most recent first), read through `SortSource` (rows in place: no name or label copied) into buffers kept across frames; `GroupHeader` holds ids, its text read when drawn (`SortInput::header_name`); `workspace_order()` (Auto / Time borrowed, Name sorted into a kept buffer), `row_drop()`, `numbers_follow_the_list()`. `OTHER` is `pane_labels::OTHER_GROUP_NAME`. Pure |
| `src/app/ui/left_panel/sort_menu.rs` | `sort_menu_button()`: the ⇅ (`SORT_ICON`) menu of a list's sorts, the current one ticked, hover "Sort: <current>"; returns whether the pick changed it |
| `src/app/ui/left_panel/workspace_section.rs` | Workspace cards in the window's `workspace_order`, or by the window's `workspace_sort` (⇅ before the collapse arrow); the focused tab's workspace (`shown_group`) highlighted; collapse toggle; color swatch; git branch/diff badges. Cards are kept in `WorkspaceListBufs` and refreshed in place each frame |
| `src/app/ui/side_panel.rs` | `show_snap_to_hide()`: the left and right panels — dragged past their minimum width they shut (egui's `show_collapsible`) and reopen at the width they had before the drag; the width is stored only once the pointer is up. A toggle shows or hides them at once (egui's slide is skipped), and a double-click on the edge leaves them open (egui would toggle) |
| `src/app/ui/right_panel_size.rs` | `right_panel_width_range()`: the right panel may take up to `RIGHT_PANEL_MAX_SHARE` (80 %) of the space beside the left panel, at least `RIGHT_PANEL_MIN_W`; `restored_right_panel_width()`. Pure |
| `src/app/ui/left_panel/context_menu.rs` | Right-click context menu: rename, edit color, delete, duplicate, open in new window |

### UI Kit (`src/ui_kit/`)

| File | Responsibility |
|------|---------------|
| `src/ui_kit/buttons.rs` | `IconButton`, `ActionButton`, `IconButtonStyle` (Default, Danger), `ActionButtonStyle`; themed button wrappers; `icon_color()`: an icon button is drawn in the caller's colour at rest (readable on what it sits on), the theme's text made AA on `surface1` while hovered (Default) or the error red (Danger); `color_swatch()` (✓ on the chosen one, in a colour that reads on it) |
| `src/ui_kit/containers.rs` | `dialog()`, `DialogConfig`, `DialogResponse`, `DialogAnchor`, `DialogWidth`; flex-box layouts; `popup_below()` (a popup list under a widget, items filling its width — every dropdown and the terminal menu) |
| `src/ui_kit/layout.rs` | Grid/flex helpers; responsive layout utilities |
| `src/ui_kit/lists.rs` | Scrollable list rendering with selection tracking |
| `src/ui_kit/overlay_keys.rs` | `escape_closes(ctx, id)`: Escape closes the overlay opened last; every dialog, the palette and the pickers ask it |
| `src/ui_kit/just_shown.rs` | `just_shown(ctx, id)`: the first frame something is open, per window: when a dialog's text box takes the keyboard (never a flag the windows share) |
| `src/ui_kit/dialog_enter.rs` | `enter_answers(ctx, id)`: Enter as a dialog's answer, never in the frame that opens it (that Enter was typed before the question was there) |
| `src/ui_kit/text.rs` | Rich text formatting, emphasis, code inline styling; `one_line_elided()` (one line ending in …) and `full_hover_text()` (a tooltip that never wraps, so it grows when its text does); `TextEditFontHint::font_with_hint()` (a text box's font and its placeholder in that same font) |

### Utilities & Infrastructure

| File | Responsibility |
|------|---------------|
| `src/shortcuts.rs` | `AppAction` enum (50+ actions; `works_while_writing()`), `ShortcutRegistry`, `Shortcut`, `ShortcutGroup`; keybinding resolution (exact: extra Shift/Alt never match). `consume_global()`: a global chord a focused text box edits with (`TEXT_EDITING_PRIMARY_KEYS`: ⌘A/C/V/X/Y/Z with any Shift/Alt, e.g. ⇧⌘Z redo vs Zoom pane) stays the text box's. A keybindings file gets the default chords of actions it doesn't bind, unless it uses that chord. `take_text_changing()`: the pressed shortcuts a text box would delete text on (`Shortcut::deletes_text`: Ctrl+H/K/U/W, Backspace or Delete with any modifier) or type a character on (`Shortcut::types_text`), with that character; taking a shortcut takes its character too. `consume_beside_typing()`: shortcuts taken from under a text box, but for those it edits with |
| `src/keybindings.rs` | `KeyBinding`, `KeybindingsConfig`; JSON-based custom keybindings; default binding set |
| `src/syntax.rs` | Syntax highlighting via syntect; language detection; theme building from app theme; `highlight_layout_job()` / `plain_layout_job()` share one text format (`code_format`: monospace, lines `theme::code_line_height()` apart), which the file editor's gutter, search highlights and scroll target also step by |
| `src/url_detector.rs` | `DetectedUrl`; regex-based URL detection in terminal output; clickable links |
| `src/md_detector.rs` | `DetectedMdPath`; markdown file detection and path tracking |
| `src/updater/mod.rs` | `UpdateStatus`, `UpdateChecker`; background GitHub releases API polling; dispatches the update by install kind |
| `src/updater/install.rs` | `InstallKind` (`Standalone` / macOS `Homebrew` / macOS `AppBundle`): detection, required release asset, leftover cleanup |
| `src/updater/standalone.rs` | Raw-binary self-replace (+ elevation, `--apply-update`); Windows, Linux, bare macOS binaries |
| `src/updater/download.rs` | Streaming release-asset download with progress |
| `src/updater/http.rs` | The updater's one HTTP client setup: user agent, per-request total timeout, connect timeout split across a host's addresses (an unresponsive server is skipped in seconds) |
| `src/updater/macos/mod.rs` | Install classification (`classify` over an `FsProbe`): Homebrew only when brew's `Caskroom/terminal-studio/<ver>/` symlink points at this bundle; cask/DMG constants, temp-path naming |
| `src/updater/macos/homebrew.rs` | Updates cask installs via `brew update` + `brew upgrade --cask --no-quit terminal-studio`, then verifies `Info.plist` |
| `src/updater/macos/app_bundle.rs` | DMG installs: mount release DMG, stage, verify, atomic `renamex_np(RENAME_SWAP)` of the whole `.app` (two-rename fallback); startup sweep of scratch dirs/mounts left by an interrupted update |
| `src/updater/macos/disk_image.rs` | Attach (retried while busy) / detach by device with `diskutil image`/`diskutil eject` on macOS 27+ (where `hdiutil` is deprecated) and `hdiutil` before; `hdiutil info -plist` lookup of attached images, mount-point check. An attach that timed out is watched (`LATE_ATTACH_WAIT`, 30 s, on the updater thread) and detached if the disk-image helper finishes it after the tool was killed (`detach_late_attach`) |
| `src/updater/macos/os_version.rs` | Running macOS major version via `sysctlbyname("kern.osproductversion")` (no subprocess, read once) |
| `src/updater/macos/process.rs` | Helper-process runner: output to unlinked temp files (no pipes, so quitting the app never breaks brew), timeout that kills the process group or detaches (brew) |
| `src/updater/macos/bundle_version.rs` | Reads `CFBundleShortVersionString` via `plutil`; semver `is_at_least` |
| `src/sys_monitor.rs` | `SysMonitor`, `SystemStats`; CPU/RAM/network monitoring via sysinfo; background thread |

## Key Types & IDs

- Pane IDs: `u32`
- Session IDs: `u32`
- Workspace IDs: `u64`
- Split IDs: `u32` (unique within `App.next_split_id`)
- `PaneContent` enum: `Terminal(session_id)` | `DeferredTerminal(workspace_id)` | `FileEditor(FileEditorState)` | `FileDiff(path)` | `NoteEditor(workspace_id)`
- `WorkspaceStore` is the source of truth for workspace data
- Terminal grid coordinates: 0-based; columns/rows are `usize` inside alacritty, `u16` at the PTY layer

## Core Architecture

**Terminal emulator:**
- Backed by `alacritty_terminal 0.26` — `Term<EventProxy>` holds the grid, parser state, and mode flags
- `EventProxy` implements `alacritty_terminal::event::EventListener`; handles `Title`, `PtyWrite`, `CursorBlinkingChange`
- `TermSize` implements `alacritty_terminal::grid::Dimensions` — wraps `(cols: usize, lines: usize)`
- OSC 7 (CWD) extracted by a tee `vte 0.13` parser (`CwdPerformer` in `reader.rs`) run on the raw byte stream before alacritty processes it
- Scrollback: alacritty's built-in scrollback, default **100 000 lines** (configurable up to 1M in settings; set via `Config::scrolling_history` in `Session::new`)

**Threading model:**
- UI runs on the main thread
- Each PTY has a dedicated `pty-reader-N` thread: reads bytes → tee CWD → alacritty `Processor::advance` under write lock (4 KB per lock, released with `unlock_fair`) → `ctx.request_repaint_after(8ms)`
- Each PTY has a dedicated `pty-writer-N` thread: drains `mpsc::Receiver<Vec<u8>>` → writes to PTY master
- UI sends input via `SessionEntry.pty_tx: mpsc::Sender<Vec<u8>>`; alacritty's `PtyWrite` events go through the same channel
- `Session` state is `Arc<RwLock<Session>>` — shared between reader thread and UI thread. `parking_lot`'s lock is fair: a parked writer makes new readers wait, so nothing may hold a read lock long (the scrollback saver reads in slices). `Session::content_generation()` is bumped under the write lock on every grid change; `Session::output_gate()` is held by the reader while feeding and by the saver while capturing (lock order: gate, then session; the UI never takes the gate)
- `alive` flag is `Arc<AtomicBool>` — signals reader thread to stop
- Background singleton threads (each uses `Arc<AtomicBool> alive` + `Arc<Mutex<>> results`):
  - `ForegroundWorker`: process detection polling (500ms)
  - `WatchState`: file system monitoring + git refresh debounce
  - `GitWorker`: git operations queue (stage/unstage/commit/push/diff)
  - `SearchWorker`: cross-session fuzzy search
  - `FileSearchWorker`: file path fuzzy search
  - `UpdateChecker`: GitHub releases polling (24h interval)
  - `ScrollbackSaver`: scrollback captures and `session.json` writes (1 s tick)
- Closing a tab: `closed-session-save` thread looks up its Claude conversation first (`claude_session::pick_claude_session_id` — the closing Claude deletes its session file as it exits), then captures the session's scrollback
  - `SysMonitor`: CPU/RAM/network stats

**Pane tree (in-tab splits):**
- `App.pane_trees: HashMap<tab_id, PaneNode>` — one tree per tab
- `PaneNode` is a recursive enum: `Leaf { pane_id, last_size }` or `Split { split_id, dir, ratio, a, b }`
- `render_node()` in `app.rs` recurses the tree, calling `split_rect()` to divide screen space and rendering each leaf
- 4px interactive dividers between splits (`ui/split_divider.rs`) support drag-to-resize (ratio clamped to [0.1, 0.9]; the divider follows the pointer from where it was grabbed) and a right-click menu that switches the pair side by side ↔ top and bottom (`SplitEdit::Flip`, saved at once)
- Keyboard shortcuts: `Ctrl+Shift+\` (horizontal split), `Ctrl+Shift+-` (vertical split), `Ctrl+Shift+W` (close pane), `Alt+Arrow` (focus movement), `Ctrl+Shift+[` / `Ctrl+Shift+]` (⇧⌘[ / ⇧⌘] on macOS: previous/next pane **within the focused split only**), ⌘1–9 (Ctrl+Shift+1–9: the focused split's rows in left nav order under the Auto sort, its tabs in their order under any other), `Ctrl+Tab` (every platform: switch to the last session, in any split), ⌘[ / ⌘] (`Ctrl+Alt+[` / `]`; the mouse's back / forward buttons; the title bar's ← / →: back / forward through the tabs this window focused, in their splits, nothing closes), `Ctrl+Alt+Shift+\` (⌥⇧⌘\: unsplit — the focused split's tabs join the split beside it, nothing closes). These work from a file editor too (`layout_shortcuts.rs`)
- Each split has an optional tab bar (`tab_bar.rs`, off by default) above its info bar, which sits under the pane by default. The left nav session list shows every tab either way — it groups rows into split sections and marks which panes are on screen. Rename / close / copy-path / reveal / labels are the same in both (`pane_menu`, `render_rename_field`, `process_tab_actions`)
- Drag-and-drop: dropping on the middle of a split joins that split; dropping in the outer third of any edge splits it (`edge_zone()` in `src/app/drag.rs`); dropping on a left-nav section header joins that split; dropping between left-nav rows of the same section reorders the list only
- OS drag-and-drop (`os_drop.rs`): files from Finder/Explorer pasted as paths over a terminal, opened anywhere else; the pointer comes from `os_cursor` (winit 0.30 Wayland reports no file drops at all)
- **Note:** `pane_trees` is not persisted to disk — splits reset on restart

**Multi-window (multi-viewport):**
- `App.extra_windows: Vec<WindowState>` — additional egui viewports
- Each viewport renders a specific workspace via `ctx.show_viewport_deferred(...)`
- Single-instance enforcement: `SingleInstanceGuard::try_acquire()` at startup (bypass with `--no-singleton`)

**Persistence:**
- JSON files in `%APPDATA%\terminal-studio\` (Windows) or `~/.config/terminal-studio/` (Unix)
- `session.json`: open panes, CWDs, active workspace, panel layout
- `workspaces.json`: workspace definitions (name, path, color)
- `notes/`: one Markdown file per workspace (`<name>.md`, `general.md` for Other) and `links.json` — the notes linked to a file of the user's choosing (an Obsidian page, any text file), edited both here and in other apps. The old `notes.json` is migrated once
- `settings.json`: user preferences (theme, font size, cursor style, scrollback)
- `keybindings.json`: custom keyboard shortcuts

**File watching:**
- `notify::RecommendedWatcher` with a channel-based event loop
- Only tracks non-hidden directories (no dotfiles)
- Git operations via `GitWorker` background thread; refresh debounce is 500ms

## Terminal Emulator Details

- Parser: `alacritty_terminal 0.26` internal parser (vte 0.15); OSC 7 tee-parsed by `vte 0.13` in reader thread
- Scrollback: 100 000 lines default (configurable up to 1M in settings UI; uses `Config::scrolling_history`)
- OSC 7 → set `cwd` + `prompt_ready`; OSC 0/2 → set `title` (via `EventProxy::send_event(Event::Title(...))`)
- Mouse events: SGR format (`?1006`) when `TermMode::SGR_MOUSE`; coordinates are 1-based
- Scrolling: `term.scroll_display(Scroll::Delta(n))` / `Scroll::Bottom`; `display_offset()` drives the renderer
- Mode flags read via `term.mode().contains(TermMode::XYZ)` — no separate bool fields on Session
- `cursor.point`: `grid.cursor.point.column.0` (usize) and `grid.cursor.point.line.0` (i32)

## Dependencies

```toml
# UI framework
eframe = "0.37"              # wgpu + glow, default_fonts, clipboard, links, persistence (no accesskit)
egui = "0.37"                # + monochrome_emoji_fonts (the emoji fonts 0.28 bundled)
serde + serde_json = "1"

# Terminal emulation
alacritty_terminal = "0.26"  # full terminal emulator (grid, parser, modes)
vte = "0.13"                 # tee parser for OSC 7 CWD extraction
portable-pty = "0.9"         # ConPTY (Windows) / openpty (Unix)

# Concurrency & error handling
parking_lot = "0.12"         # RwLock for session state
anyhow = "1"

# Logging
log = "0.4"
tracing-subscriber = "0.3"   # non-blocking file logging with env-filter + tracing-log bridge
tracing-appender = "0.2"     # daily rolling file appender

# File system & dialogs
notify = "6"                 # file system watching
rfd = "0.15"                 # native file/folder picker dialogs

# Search & text processing
fuzzy-matcher = "0.3"        # Sublime-style fuzzy scoring
regex = "1"                  # URL detection, search
base64 = "0.22"              # OSC 52 clipboard decoding
syntect = "5"                # syntax highlighting (Sublime Text grammars)

# Self-update
reqwest = "0.12"             # HTTP client (rustls, no OpenSSL)
semver = "1"                 # version comparison
self-replace = "1"           # replace running binary (Windows-safe)

# System utilities
sysinfo = "0.33"             # CPU, RAM, network monitoring
open = "5"                   # open URLs in browser
arboard = "3"                # clipboard access

# Windows-only
windows-sys = "0.52"         # DWM, toolhelp, CreateMutexW, window messages

# [patch.crates-io]
winit = { git = "https://github.com/rust-windowing/winit", rev = "39c4009c…" }
```

winit is patched to one commit on top of v0.30.13 (the open 0.30 backport rust-windowing/winit#4694, which brings in its own `dpi` 0.1.1). Without it, on Windows, dragging the window across monitors with different scaling flips it between the two scales and grows it on every crossing (winit#4041): flicker and a drag that fights the cursor; upstream reports a crash once the window passes the GPU's texture limit. `deny.toml` allows that one git source. Remove the patch and the `allow-git` entry once winit 0.30.14 (or an eframe on winit 0.31) has the fix.

## Conventions

**Colors:** Always use constants from `theme.rs`. Never hardcode RGB in `app.rs`.

```rust
// correct
use crate::theme::SURFACE_0;
// wrong
Color32::from_rgb(30, 30, 46)
```

**Platform-specific code:**
```rust
#[cfg(target_os = "windows")]
// ...
#[cfg(not(target_os = "windows"))]
// ...
```

**Design language tokens (all in `theme.rs`):**
- Spacing: `SP_0` (0) through `SP_6` (16) — use these, never hardcode pixel values
- Radii: `R_NONE` (0), `R_SM` (3), `R_MD` (6), `R_LG` (8)
- Typography: `FONT_HEADING_1` (22), `FONT_HEADING_2` (18), `FONT_STATUS` (16), `FONT_TERM` (14), `FONT_UI_LG` (14), `FONT_UI_MD` (13, body; egui's Body/Button), `FONT_UI_SM` (11) = `FONT_MIN` — no text smaller (also `GIT_FONT_SZ`; `ICON_*` are icon glyph sizes). Code lines: `CODE_LINE_HEIGHT` (1.5 on macOS, 1.35 elsewhere; the file editor only, never the terminal)
- Alpha: `ALPHA_CURSOR`, `ALPHA_SELECTION`, `ALPHA_OVERLAY_DIM`, `ALPHA_SCROLLBAR_*`, `ALPHA_FLASH`
- Blend factors: `BLEND_SUBTLE` (0.15), `BLEND_LIGHT` (0.30), `BLEND_MEDIUM` (0.50), `BLEND_STRONG` (0.75)
- Icons: `ICON_SM` (10), `ICON_MD` (14), `ICON_LG` (18), `ICON_STROKE`, `ICON_PAD`
- Semantic colors on `Theme`: `accent`, `accent_muted`, `accent_strong`, `success`, `warning`, `error`, `flash_bg`, `flash_success_bg`, `flash_error_bg`
- Flash feedback: use `FlashManager` in `app/feedback.rs` — call `flash.trigger(target, kind)`, render via `flash.render_on_rect()`

## Common Editing Tasks

**Add a new escape sequence:**
- CSI/SGR/ESC: alacritty_terminal handles these internally. Most standard sequences work out of the box.
- OSC: If you need to intercept a new OSC sequence before alacritty sees it, extend `CwdPerformer::osc_dispatch()` in `src/pty/reader.rs`.
- To add a custom response (e.g. device attribute): send bytes back via `EventProxy::send_event(Event::PtyWrite(...))` which alacritty calls automatically, or route through `pty_tx` directly.

**Add a new UI panel/section:**
- Create a new file in `src/app/ui/` and wire it from `src/app/ui/mod.rs`
- Render calls dispatch from `app.rs` → `App::ui()` → `render_window_body(ui)`; panels are added to the window's root `Ui` (`egui::Panel::left/right/top(..).show(ui, ..)`), never to a `Context`

**Add a new theme color:**
1. Add constant to `theme.rs`
2. Reference via `crate::theme::NEW_COLOR` in UI modules

**Add a new workspace field:**
1. Update `Workspace` struct in `workspace.rs`
2. Update `SavedSession` / `AppSession` in `src/app/persistence.rs`

**Add a new keyboard shortcut:**
1. Add variant to `AppAction` enum in `src/shortcuts.rs`
2. Add default binding in `src/keybindings.rs`
3. Handle the action in the appropriate UI module

**Add a new background worker:**
1. Create new file in `src/app/` following `git_worker.rs` pattern (job queue + background thread)
2. Register in `worker_manager.rs` for lifecycle management
3. Start/stop from `App` init/drop

**Add a reusable UI component:**
- Add to `src/ui_kit/` — buttons, containers, lists, layout, text are the existing categories

**Add platform-specific behavior:**
- Gate with `#[cfg(target_os = "windows")]` / `#[cfg(not(target_os = "windows"))]`

## Test Coverage

| File | Tests | Coverage |
|------|-------|---------|
| `src/theme.rs` | 34 | no UI text under 11 px, body 13 px, color roundtrip, tinted, short_path, header_bg, text contrast, all-theme validation, sRGB LUT, ensure_term_contrast, translucent colours equal egui 0.28's (every alpha), opaque/clear pass through, a dialog's error text at AA in every theme |
| `src/app/input.rs` | 39 (+1 Windows) | keyboard→PTY byte translation for all keys and modifier combinations, Ctrl+Tab detection and holding it back from text boxes, bracketed paste bytes, pasted text can't end the paste itself, application cursor keys, every control character, pasted line breaks |
| `src/app/term_mouse.rs` | 8 | what each mouse mode reports, one report per cell, drag and release belong to the terminal pressed in, modifiers, wheel, two buttons let go one by one, also in two terminals, a program that stopped listening |
| `src/app/term_typing.rs` | 1 | what submits a command |
| `src/app/empty_preedits.rs` | 1 | only the first empty composition after a real one is kept |
| `src/app/term_ime.rs` | 3 | composed text belongs to the terminal it is typed in, given up once no terminal listens, Option stays the Meta key on a Mac |
| `src/app/typing_order.rs` | 6 | a click after typing waits a frame, one before it does not, per window, nothing lost or reordered, put in order early only once |
| `src/app/layout_shortcuts.rs` | 8 | layout keys from an editor apply only from its own text box, the notes box or its preview, or no focus — never a rename or filter field; parked focus is seen where it was and given back unless something took it |
| `src/app/next_frame.rs` | 1 | only the search box asked for takes the keyboard, once |
| `src/app/ui/find_bar.rs` | 4 | (real egui frames) takes the keyboard from its tab as it opens, leaves it to another box the user went to, never takes it from a dialog and has it once that is gone; counts from one, fits a narrow tab |
| `src/ui_kit/just_shown.rs` | 2 | the first frame of each opening, per window |
| `src/ui_kit/dialog_enter.rs` | 1 | an Enter from before the dialog is no answer, the next one is |
| `src/app/text_box_chords.rs` | 3 | real egui frames: the close shortcut deletes a word unless it is held (the bug), held it deletes nothing and still closes, Ctrl+W without a shortcut still deletes a word |
| `src/app/pane_state.rs` | 87 | an open file is found whichever workspace it was opened in, a new buffer is no file; a new tab aimed at the split asked for (through the tab it shows, the split itself when it shows none or a stale one, nowhere when gone); each split's shown tab (into a reused buffer) (a tab dragged out or gone leaves the split showing its tab used last), previous active pane (last session), pane CRUD, tree operations (split/nested-split), remove, ratio mutation, size updates, group detach/erase/collapse, orphaned-layout pruning, Ctrl+Tab cycling within a group, per-split info bar position, moving one sets the default for new splits (others keep theirs), each pane's left nav section (a split missing from the layout gives none; one split holds every pane); split changes: a split made, a tab opened in or moved into a split while there are splits (not with one split, not a reorder), taken once; a terminal's pane is the focused one when it shows it; a click focuses its split, but not one the click closed (✖ on its only tab) |
| `src/app/drag.rs` | 78 | drag payload/target resolution, left nav row placement (tabs only), edge-zone geometry, split-edge drops, tab-bar drops (reorder, move to a gap in another split, open new things there), one-pane-per-session and per-file delegation, per-frame cross-window drop harvesting |
| `src/editor_group.rs` | 57 | group layout tree: split (either side), flip one split's direction (nested ones alone, ratio kept), remove, collapse, group id ordering, visiting group ids in layout order |
| `src/app/ui/left_panel/mod.rs` | 2 | the left panel keeps its outer width, so clearing egui's memory (every 30 minutes, and on a version change) never narrows it by its margins |
| `src/app/ui/left_panel/sections.rs` | 9 | split-section labels (into a reused buffer), three-state row prominence |
| `src/app/ui/left_panel/nav_order.rs` | 32 | dragged rows placed above/below (no-op spots, same section only, rule applies after, while held), stable top rows, pull to row 1 from below, new rows (room / full), close, hold then apply oldest first, 0 = recency sort, per-section counting, section moves (with and without activation, keeping their order, landing at once while held), restore (saved order, duplicates, unknown ids, unlisted by recency), ⌘1–9 targets |
| `src/app/key_capture.rs` | 9 | the terminal takes the navigation keys only when nothing owns them, a focused search field keeps its arrows (real egui focus), Tab from it to a button leaves the keys with egui until Escape gives the keyboard back (no trap), the terminal holding the keyboard is no other widget, each owner on its own, only Tab / arrows / Escape are taken; what counts as typing, Escape during a drag |
| `src/app/ui/side_panel.rs` | 6 | dragging past the minimum closes a panel (left and right), dragging inside the range only resizes, a snapped panel reopens at its old width, a snap keeps the width from before the drag, a toggle shows and hides it at once (no slide), a double-click on the edge keeps it open |
| `src/app/ui/left_panel/list_sort.rs` | 25 | buffers reused from a stale sort give the same result, names compare ignoring case beyond ASCII, a row drawn twice numbers its copies, a rename opens in the copy that asked, Auto unchanged after every other sort (both lists), a closed row gone from every sort, Auto = the nav order in split sections (one list without splits), Splits = each split's tab order (Other last), Name A–Z ignoring case (ties by id), Time most recent first, Workspace groups by name (Other last, rows in Auto order), Labels lists a row under each label (no label last, unused labels draw nothing), every sort lists every shown row (no empty group), row drops per sort (Auto list-only in its section, Auto / Splits move tabs into a split, none in sorted lists or onto rows in no split), ⌘1–9 follow the list only in Auto, workspace sorts, labels, saved by name (unknown → Auto) |
| `src/app/ui/left_panel/sort_menu.rs` | 3 | picking a sort in the menu changes it, picking the current one changes nothing, hover text names the current sort |
| `src/app/nav_order_sync.rs` | 2 | ⌘1–9 count the whole list without splits, the focused split with them |
| `src/app/workspace_order_sync.rs` | 7 | first order matches the old sort (ties never depend on store order), nothing saved seeds on the first refresh, saved order kept, top rows stay / a switch from below moves to the top, held while hovered, new and deleted workspaces |
| `src/app/pty_resize.rs` | 8 | applied once settled, same size keeps its start, a changing size restarts, back to the grid size cancels (right-edge clipping), grid size starts nothing, sessions independent / closed forgotten, dims never wrap, clock going back |
| `src/app/ui/right_panel_size.rs` | 5 | up to 80 % beside the left panel, the middle keeps its share, tiny/unknown space stays valid, wide saved width kept, minimum / not-a-number restore |
| `src/app/ui/info_bar.rs` | 13 | every icon and text at AA on every workspace colour and theme, focused or not, hovered on the hover fill (the purple-workspace bug); the bar takes its workspace colour; position serde, button layout order/overlap (with and without the unsplit button), text never under a button, buttons never leave their split at any width and a narrow one keeps those most needed, narrow split, reveal hot zone |
| `src/app/unsplit.rs` | 17 | tabs join the sibling in order and nothing closes, the unsplit split hides (focused or not) and the split it joins keeps its tab and takes the focus, the space goes to the split it was shared with, down to one split, no splits / unknown split / sibling missing do nothing, unsplit all in screen order into the focused split (its info bar kept, first on screen without a focus, off-layout splits kept, duplicates once, a stale front tab shows the tab used last, also when unsplitting one), fresh ids after, shortcut mapping |
| `src/app/window_splits.rs` | 8 | new tabs join this window, never another's; a closed window's tabs come to the main one, never to a further one; a tab taken leaves the window it was in (which shows what it has left); where a workspace's tabs are (this window, the main one, another); the focus goes to a tab of this window; saved in one order, restored with each tab in one window; split ids never shared with another window's, also with nothing saved of the main one |
| `src/app/tab_focus.rs` | 14 | a closed focused tab shows its split's tab used last (not its neighbour), an emptied split goes to the tab used last anywhere (brought to the front of its split), closing an unfocused tab or split moves no focus, several at once, filtered tabs first / hidden ones when nothing else, ties (shown, then newer), everything closed, stale focus, unknown and split-less tabs, leaving a split |
| `src/app/title.rs` | 21 | title formatting with workspaces, effective title, a pinned name shown as typed (even "zsh") |
| `src/app/run_again.rs` | 10 | arguments kept apart per shell (fish has its own escapes, zsh's `=ls`), control characters never typed, Windows paths, what Git Bash would change, PowerShell's own syntax, no line for guessed arguments or a shell that would change them, a real shell passes them on unchanged (sh; Windows PowerShell and Git Bash on Windows) |
| `src/pane_tree.rs` | 21 | leaf IDs, split/nested-split, remove (all cases), ratio mutation, split_rect geometry |
| `src/app/diff_parser.rs` | 20 | unified diff parsing, hunk extraction, line kind classification, a new file as one added hunk (each line once) |
| `src/app/git_diff.rs` | 4 | change position label, the ↑ ↓ arrows always shown ("No changes" without hunks), ↓ steps and stops at the last, a zoomed diff is taller and as wide as its longest line |
| `src/app/content_zoom.rs` | 11 | range, shown as 100 % near it while small steps still add up past it, broken factors ignored, percent label, text styles scale, per-pane zoom, closed panes forgotten, saved zoom restored within range, a change saved once it settles |
| `src/app/ui/conflict_resolver.rs` | 4 | every choice is in view in a narrow pane beside long lines (both views), a file without conflicts says so, a zoomed conflict is bigger (inline and side by side), the whole pane draws zoomed |
| `src/app/ui/zoom_badge.rs` | 5 | a Ctrl/⌘ wheel notch zooms at 60, 144 and 240 Hz (real egui frames), a pinch over the pane asks for zoom, elsewhere nothing, badge only while zoomed and a click resets, hover text says how |
| `src/app/ui/preview_header.rs` | 3 | title keeps its room before a badge, toggle hover text with the shortcut, a file header's 👁 beside its name (a click on the name does nothing) |
| `src/git/parser.rs` | 26 | git status --porcelain parsing, C-style unquoting (any octal escape), file status kinds, every unmerged pair, both names of a rename, a type change |
| `src/app_files.rs` | 8 | a save that works again clears only its own problem, a lost file named once, a damaged file noted with its copy and a failed save until it works, plain names and reasons, kept where it was last, a loss noted again changes nothing, only what was seen is forgotten, a failed save is read meanwhile and tried again, a file that can't be moved is never written over (Unix) |
| `src/app/saved_output.rs` | 4 | read back and held until then (by several), kept when it can't be read, nothing to keep when it isn't there, output nothing else holds is moved out once nobody reads it |
| `src/app/closed_session_saves.rs` | 5 | the end waits for every save, but not for ever; recorded in the order they were closed, however long each takes to read; one that fails holds up no other, one that never waited passes its place on, one that hangs holds up the others only so long |
| `src/app/save_as.rs` | 1 | each window takes its own answers, the main one also those of closed windows |
| `src/app/zoomed_split.rs` | 4 | the focused split fills the window until asked again, it ends when another split gets the focus, a split made from it is seen, a split alone or gone is not zoomed |
| `src/app/markdown_loads.rs` | 2 | each window takes its own files in order, those of a closed window are dropped |
| `src/app/ui/app_files_notice.rs` | 4 | what is not saved and why, what was lost and where it is kept, the text wraps beside its buttons and they answer |
| `src/workspace.rs` | 16 | after a loss no id is given twice (the file is unchanged without one), store CRUD, find_for_cwd, find_for_path, unique name, find by id |
| `src/notes/worker.rs` | 27 | load on watch, verbatim save on the latest version, merge when racing an outside edit or built on an old version, poll sends changes once (touch without change sends nothing), missing linked file kept + rewritten, unreadable files never written over, failed write reported and cleared, link merges file + note + unsaved edits and sets the own file aside, new linked file created, identical file untouched, unlink, failed link keeps the old file, a watch never undoes a relink, status recovery after re-tracking, rename moves / merges the own file, unwatched notes, emptied own note, links file + flush, real thread, deleted own file / deleted notes folder written again, a folder in a file's place fails until it is gone, a deleted linked file can still be unlinked |
| `src/notes/store.rs` | 15 | existing files load, saved after a pause (debounce/max delay), outside edits show up, unsaved edits merged with an incoming file, failed save retried, link merges and is remembered across restarts, unlink, same/own file no-op, failed link undone and reported, workspace rename, edits written on drop, no notes folder, note files (own, linked, links file) deleted while running keep the notes and are written again |
| `src/notes/merge.rs` | 11 | empty sides, identical, superset wins, paragraphs added once, idempotent, CRLF, indentation, non-ASCII |
| `src/notes/disk.rs` | 8 | missing file, stamps (a folder has one), emptied own vs linked note, folders / binary / huge files refused, error wording |
| `src/notes/links.rs` | 5 | round trip, unlink, missing/broken file, unknown keys, stable output |
| `src/notes/target.rs` | 4 | own paths, backup path, target kinds, file-name sanitising |
| `src/notes/legacy.rs` | 2 | old notes move into files (`.bak` kept), a broken old file is left alone |
| `src/app/ui/notes_header.rs` | 11 | no problem while saving fine, problem wording per state, ⚙ tooltip (file in use, leads with a problem), only Markdown notes preview, menu entries (default chosen until linked, Default unlinks, choose/create, copy/reveal the file in use, none without a notes folder), a menu row click, toggle beside the title / a title click does nothing / ⚙ opens the menu, a long title never pushes the icons out |
| `src/app/ui/note_preview.rs` | 2 | Markdown and empty notes both render, a zoomed preview is bigger |
| `src/app/ui/note_text_box.rs` | 7 | undo and redo step through what was typed, also after another note was shown (not when it changed meanwhile or is over 100 KB), never bring another workspace's note back (also when both read the same), keep what came from the linked file or another program |
| `src/app/notes_link.rs` | 1 | picked files are taken once, in order |
| `src/app/preview_shortcut.rs` | 3 | the notes being typed in come first, notes that can't preview never toggle a pane elsewhere, then the active pane, then the shown notes |
| `src/app/workspace_ui.rs` | 13 | open-folder dialog: Save as Workspace on outside workspaces / off inside one / existing kept, default names and colours free, several folders distinct from each other, duplicates listed once, saved-by-default folders get the first picks, clashes inside the dialog, blank name, adding folders keeps edits; save dialog defaults; colour choice swatch/picker |
| `src/app/workspace_colors.rs` | 10 | first preset when empty, a batch of 8 clearly different, never a used colour or a repeat, avoids a custom colour near a preset, farthest free candidate, prefers presets, deterministic, past every candidate, OKLab reference values |
| `src/app/pending_open.rs` | 3 | each window takes its own requests in order, closed windows dropped, shared across threads |
| `src/app/os_drop.rs` | 8 | zones (terminal pastes, other pane opens in its split, outside panes, unknown pointer), sorting folders/text/binary/missing/empty, size limit without reading, every zone paints, wording |
| `src/os_cursor.rs` | 4 (+1 Linux) | pixels and points to window points (zoom), no scale no position, OS pointer finite; Linux: no X display makes no connection, so nothing calls `XCloseDisplay(NULL)` (headless SIGSEGV) |
| `src/app/ui/open_folders_dialog.rs` | 4 | the first name field takes the keyboard (one and several folders), rows draw for saved/unsaved/nested, title, problem wording |
| `src/app/ui/color_choice.rs` | 4 | a swatch click inside a dialog-layer area picks it, the custom picker opens inline (no popup); an automatic colour outside the presets and a preset both show as chosen |
| `src/app/ui/titlebar.rs` | 9 | workspace tint only when enabled, the plain buttons (panel toggles, clock, ⚙, – □) at AA on every workspace colour and theme, idle, hovered and open, title text keeps AA on every workspace colour in every theme and on every untinted theme, every button is a view toggle in layout order (hover text in both states), ← at AA on every workspace colour and theme (greyed out: 3:1, and dimmer than enabled without a tint), a click on a greyed-out ← never reaches the drag area; Back and Forward are their own buttons |
| `src/app/ui/titlebar_layout.rs` | 15 | no overlaps at every width 427–2560 on both platforms with every hint/monitor/pill combination and title length, narrower than the buttons, closed sessions beside the switcher and never under ⌨ (the macOS bug), everything shown when there is room, extras give way in order (never a button), long hints give way, hidden extras take no room, panel toggles in the corners (explorer at the window controls, settings before it), buttons left to right, ← → just before the title, centred together on the bar, a long title slides left to the left buttons and is cut at the right ones, one that almost fits shifts only as needed, Forward → right after Back |
| `src/app/ui/split_divider.rs` | 7 | the menu names the other layout, a flip switches it keeping tabs, order and sizes (and back), a resize sets the ratio, edits for a split that is gone do nothing, the ratio puts the divider where asked within the minimum pane size (broken input kept), a real drag keeps the grabbed spot under the pointer past egui's drag threshold, a real right-click opens the menu and picking its entry asks for the flip |
| `src/app/ui/titlebar_icons.rs` | 6 | a panel icon fills its panel only while open, on its own side, left and right mirror, outline pixel-aligned and icon-sized at every scale, clock hands at 12 and 3 inside the face, every icon paints (panel: outline + divider, + fill when open) |
| `src/app/focus_history.rs` | 13 | walks back and forward in focus order, going back isn't recorded, a new focus after Back drops forward, skips unusable tabs, nothing to go back to (alone, hidden), no repeats / no focus, bounded, closed tabs forgotten (cursor to the nearest earlier tab), neighbours merge, a failed step changes nothing, the focused tab is never a target, Forward only after going back |
| `src/app/back_navigation.rs` | 4 | each history action has its step (nothing else does), a closed tab is skipped and forgotten, a hidden tab is skipped but kept, only hidden or closed tabs leave nowhere to go |
| `src/ui_kit/buttons.rs` | 5 | an idle icon takes its caller's colour (default and danger), a hovered one reads on the hover fill in every theme, an icon button clicks with a pointing hand; disabled, it never clicks or points; the chosen swatch's ✓ reads (AA) on every swatch colour |
| `src/main.rs` | 8 | civil dates for log names, the launcher's StartupWMClass is the window class, the .deb declares every library opened at start-up |
| `src/app/watcher.rs` | 16 | file system watch, git refresh debounce, directory caching, a state is that of every folder of its repository, a folder watched or let go asks for a frame, a renamed file refreshes its folder; letting go of a folder keeps one below it and the one it is in watched, a folder asked for is known as such |
| `src/terminal/tests.rs` | 14 | session dims, resize (bumps the content generation only when the size changes), content preservation, OSC title, a user-given (pinned) title outlasting the shell's, cursor, bracketed paste, mouse SGR |
| `src/search.rs` | 17 | text search, match finding, index navigation, columns past wide characters and letters that fold to several |
| `src/renderer/terminal_pass.rs` | 27 (+1 ignored benchmark) | terminal geometry, where the drawn cursor is, nearest cell inside and outside the grid, cell rendering, scrollbar hit-testing, reverse-video text on default colours stays visible; kept mesh: reused while nothing changed (cells not copied again), rebuilt on new output, on scrolling (no generation bump), when moved, on a scale change and when egui's font atlas fills up and clears, and keeps its glyphs right when the atlas grows later in the same frame; a theme is part of the content key; a busy lock paints the kept mesh (background only before the first draw); every glyph shaped (bold twice, one background run). `frame_cost` (`--ignored`): frame times unchanged vs one new line per frame, combining marks are drawn with their character, and those no font has are left out |
| `src/app/wheel_scroll.rs` | 4 | trackpad 1:1 whatever lines per tick, wheel notches × lines per tick (0 counts as 1), a page per page, no division by zero |
| `src/app/claude_session.rs` | 54 | Claude process detection, session id by pid / scan / folder (ids held elsewhere skipped), project folder names (`_` `.` spaces, non-ASCII per UTF-16 unit, Mac folders Claude wrote, too long), unsafe ids, resume found in its folder / any folder / for a long path, resumes in the folder the conversation began in, `--continue` only when allowed, resume command round trip |
| `src/pty/foreground_worker.rs` | 8 | Claude id cache, pruning, a pid match takes a guessed id, a folder guess never takes another terminal's |
| `src/app/term_context_menu.rs` | 8 | drawn every frame the layer stays visible (every other frame it doesn't — the see-through-menu bug), Copy click with a selection, Copy disabled without one, closed menu draws nothing; ⌘C copies the terminal holding a selection, else interrupts the focused one |
| `src/pty/reader.rs` | 11 | OSC 7 CWD tracking, OSC 52 clipboard, byte streaming, a fed chunk bumps the generation and keeps a scrolled-up view in place |
| `src/app/scrollback_capture.rs` | 17 | ANSI capture: colours, attributes, wide chars, trailing blanks, max lines, round trips; a capture in steps of any size equals one read |
| `src/app/scrollback_saver.rs` | 21 | output still to be read outlives a session that doesn't name it, save timing (settle, stale under constant output, saved), sliced capture (equals one read, the time budget decides how much one lock covers, dropped when resized, completes under constant output), passes write only changed sessions and ask for a session save, empty and dropped sessions, final capture writes only changed ones, saving off, adopt (and off), prune keeps referenced + latest (output only a damaged session file names outlives the next starts, and is never pruned while it can't be moved), names never reused, flush, tracking guard |
| `src/syntax.rs` | 17 | syntax highlighting, language detection, theme building, code lines `code_line_height` apart (highlighted and plain alike) |
| `src/app/git_worker.rs` | 7 | staging is told apart by repository; a repository read, one git can't read says why; a change is made from the top folder and read for the terminal's; a refused change is told and the state read again; a push is under way until it ends; a diff is read as often as asked for, and not sent when it is the one shown; a refused commit gives its message and the reason back |
| `src/app/git_change.rs` | 20 | stage / unstage (both halves of a rename, before the first commit), Stage All leaves conflicts alone, takes what it can (an odd name, an unreadable file) and gives up soon on a locked index, a hook may use patterns, markers shown as an example, a conflict is staged once resolved, a name gone on both sides, Unstage All keeps a merge under way, reverted to what is staged or as committed, a name that reads as a pattern is that file alone, refusals say why, a rebase that stops again went on, an empty cherry-pick, many names in parts, an ignored name is no pattern, a push nowhere |
| `src/app/git_state.rs` | 8 | merge, rebase and cherry-pick named (branch, short id, step), applying patches is no rebase, a later step of the same operation, a submodule's git folder, a folder git can't read |
| `src/app/git_file_diff.rs` | 9 | an edited, new, deleted, huge, non-text file, a link, a repository inside, git's errors, the user's git settings change nothing |
| `src/app/git_commits.rs` | 2 | a commit names what it was made on and amends nothing else, commits to push newest first whatever is configured |
| `src/app/ui/git_panel.rs` | 6 | every button in view at the default width during a merge, Continue only without conflicts, each list's buttons, only a repository that was read is clean, a problem stays until dismissed or done anyway, a file just staged is listed once |
| `src/app/git_paths.rs` | 3 | status paths rooted at the repository, `/`-separated relative paths, a subfolder's file located from the root |
| `src/app/ui/debounce.rs` | 9 | time-based debounce logic |
| `src/app/persistence.rs` | 46 | saved output outlives a session file that is damaged, unreadable or in a folder that can't be changed (then its files are named), a whole or missing one leaves it alone, session serialization, a file tab and a new buffer come back as they were, the scrollback files a saved state names, restore logic, a pane's zoom (100 % and old files: none), per-split info bar position, pinned session names, untitled buffers (old files load), left nav order and each extra window's (old files load empty), saved indices stay aligned after a pane that can't be restored, workspace list orders (old files load empty), a notes pane's preview (old files open for editing), the list sorts (old files load Auto), each extra window's list filter (old files: its own workspace) |
| `src/app/editor_texts.rs` | 4 | copied once per frame on first draw, never for panes not drawn, read without copying, only edited texts written back |
| `src/app/pane.rs` | 13 | pane content enum, editor save (written, untitled never written, failure keeps edits), undoing back to the saved text leaves nothing unsaved, a diff read again shows the file as it is and keeps its place, is read once at a time and ends up to date |
| `src/app/save_guard.rs` | 14 (1 Unix) | on real files, a save asks and leaves the file alone when another program changed it (also read behind unsaved edits, before the file loaded, over a restart, and when the change isn't UTF-8), when it isn't UTF-8 or can't be read; silent for an unchanged or missing file and the same text; a tab without edits never writes over a change; a folder in its place fails |
| `src/app/file_text.rs` | 10 | bytes that aren't UTF-8 are shown, a failed read (opens empty, later keeps the text, waits for a read after it), reads out of order, a file that keeps changing, none begun before a save counts, the file's version replaces the edits only once it is read and never what was typed since |
| `src/app/ui/replace_file_dialog.rs` | 3 | each button gives its answer, a version the editor can't show is not offered, title |
| `src/app/ui/tab_bar.rs` | 3 | drop gap from the pointer, hidden tabs keep their place in the order, empty bar |
| `src/pty/mod.rs` | 11 | shell detection, every shell name round-trips, Windows bash is a login shell in its start folder, Unix bash reports its folder with the host, session manager operations |
| `src/pty/bash_locator.rs` | 12 (+2 Windows) | Git Bash before PATH's bash, never the WSL launcher when another exists (System32 / WindowsApps, any case), MSYS bash on PATH, WSL launcher as last resort, Git roots from registry / PATH / defaults deduplicated, the prompt hook on a real bash 4+ (`C:/…`, `D:/My Files`, no variables left; skipped on older bash); Windows: this machine's registered Git Bash is the one chosen, the WSL distro lookup agrees with `wsl.exe --list` |
| `src/terminal/selection.rs` | 22 | screen rows to grid lines, either drag direction, click vs drag, clipping to the view (inside, taller, scrolled out, empty, narrower), stays on its text while scrolling, copies text taller than the view and part lines, lines no longer held left out; autoscroll up/down, while the pointer holds still, same speed at any frame rate, faster further out up to a limit, no jump after a stalled frame, turning around, broken input, wide characters and combining marks are copied once and whole, words across wide characters |
| `src/terminal/cell_text.rs` | 1 | a character with its marks, the second half of a wide one adds nothing |
| `src/app/new_pane_scope.rs` | 5 | a new file stays in view under every filter, label and active-workspace combination, also made in another workspace's folder, the filtered workspace's folder, the active workspace without filters, Other stays Other, an untitled buffer is empty, saved and in its scope |
| `src/app/open_paths.rs` | 1 | picked paths open like a drop: text files in the editor, folders in the dialog, binary and missing skipped, in the window asked in |
| `src/app/workspace_git_worker.rs` | 8 | workspace-scoped git state |
| `src/file_search_worker.rs` | 9 | file fuzzy search, result filtering, a cancelled search asked for again |
| `src/app/feedback.rs` | 7 | trigger/tick, flash expiry, alpha decay, duplicate replacement, color generation |
| `src/app/markdown.rs` | 15 | markdown rendering (headers, code, lists, blockquotes) |
| `src/md_detector.rs` | 7 | markdown path detection |
| `src/util.rs` | 16 (+2 Windows) | atomic write (permissions kept, Unix), JSON files read, missing or damaged (cut short, not UTF-8, zeros) with a copy kept once and never written over, one that can't be read left alone, what was set aside before is kept, directory expansion, git root, parent dir of a bare name, Markdown by extension, reveal falls back to the folder |
| `src/shortcuts.rs` | 40 | keybinding parsing, action resolution, layout chords never use a text-editing key, Ctrl+Tab = last session on every platform and not OS-reserved on macOS, each numbered tab action's index, a text box keeps the chords it edits with (every global chord checked), the first chord is the one shown, a keybindings file gets the defaults it doesn't bind, Go back / forward chords (⌘[ / ⌘] on Mac, Ctrl+Alt+[ / ] elsewhere, ⇧⌘[ still previous tab, Ctrl+[ never bound: Escape in a terminal), not OS-reserved, layout actions, only pressed shortcuts a text box deletes on are taken from it, one that types its letter takes the letter with it, each action works while writing under one rule |
| `src/app/multi_window.rs` | 5 | a window asked to close keeps its place until the frame is over, several close after one frame; saves outside a window's frame run at once; inside one they wait, per kind, and are taken once |
| `src/app/window_state.rs` | 10 | minimized read per platform (macOS: no window rect, never egui's cached flag), edge-resize handles only on floating windows, minimize goes through AppKit on macOS (never `ViewportCommand::Minimized`), not in full screen |
| `src/app/restart.rs` | 3 | an installed update restarts once, a Restart click always (retry after a failure), nothing otherwise |
| `src/app/quit.rs` | 2 | a quit from an extra window closes the main window (not itself); from the main window, the main window |
| `src/keybindings.rs` | 3 | keybinding config loading, JSON handling |
| `src/app/settings.rs` | 13 | lost settings keep every closed terminal, settings persistence, JSON config, rows that stay in place (default, old files, clamp), title bar workspace colour (default on, old files), workspace rows that stay in place (default 5, old files, clamp), tab bar off / info bar at the bottom by default (saved choices kept) |
| `src/search_worker.rs` | 7 | cross-session fuzzy search, a cancelled search asked for again |
| `src/pty/shell_integration.rs` | 5 | shell prompt integration helpers |
| `src/app/window_zoom.rs` | 5 | egui left alone zooms on ⇧⌘- (the bug), once off egui answers no default chord (no zoom, no close), Ctrl+Q reaches the terminal off macOS, the zoom actions zoom, the zoom keys match exactly (⌘+ by Shift+= or a keypad +; ⇧⌘- only splits) |
| `src/app/ui/command_palette.rs` | 7 | command filtering, action dispatch, unique labels, file finder and New file listed |
| `src/single_instance.rs` | 3 | singleton guard (Windows/Unix) |
| `src/logging.rs` | 10 | log level enum, serde roundtrip, cleanup edge cases, configured level loading |
| `src/updater/mod.rs` | 5 | cask version = Cargo.toml version guard, release parsing per install kind |
| `src/updater/install.rs` | 3 | required release asset per install kind |
| `src/updater/http.rs` | 1 | an unresponsive address (TEST-NET-1) is skipped for the next one within the connect timeout |
| `src/updater/macos/mod.rs` | 12 | bundle-root detection, classification matrix (custom appdir, copies the cask did not install, brew prefix choice), real symlink probe, temp-path owner |
| `src/updater/macos/process.rs` | 11 | stdout/stderr capture to files (never pipes), env, exit errors, kill vs detach on timeout, process-group kill, reaping, process liveness |
| `src/updater/macos/homebrew.rs` | 7 (+1 ignored E2E) | brew steps/args/env, never killed on timeout, post-upgrade version check (newer is fine), recovery hint when the app is gone |
| `src/updater/macos/app_bundle.rs` | 17 (+1 ignored E2E) | atomic swap, undeletable stale backup, ENOTSUP fallback, honest failed-restore message, leftover cleanup (kept when the app is missing), sweep after a cut-off update, real hdiutil-built DMG install, wrong/newer version, garbage image, unwritable folder |
| `src/updater/macos/disk_image.rs` | 13 | tool choice per macOS version (unknown keeps hdiutil), attach/detach arguments for both tools, real attach/detach, timed-out attach and detach-by-path-match with hdiutil and, where the app picks it, diskutil, busy retry (fake tool), mount-point check, an attach the helper finishes after its timeout is detached |
| `src/updater/macos/os_version.rs` | 3 | major-version parsing, unreadable versions, this Mac's version |
| `src/updater/macos/bundle_version.rs` | 4 | Info.plist version read via plutil, semver at-least |
| `src/app/ui/update_pill.rs` | 5 | titlebar pill label/action for every update status |
| `src/app/fonts.rs` | 12 (2 opt-in off macOS; +4 Linux) | the system UI font first in Proportional only, regular weight (OS/2 400; the bundled one too), small text in the Text optical size (wider than SF's Display default), a file that isn't a font is skipped for the next, the .deb carries the bundled font's licence; Linux: the desktop's font, then sans-serif, then the known fonts (each once), GNOME / KDE font settings parsed; egui fonts keep their order, fallbacks registered once and mapped once, missing/empty files skipped, common symbols + CJK render, every non-ASCII char in source string literals renders, literal scanner; the literal scanner reads `\u{..}` escapes |
| `src/renderer_choice.rs` | 14 | default/forced renderer order, `--renderer=` parsing, fallback only for renderer failures, a set `WGPU_POWER_PREF` wins, integrated GPU by default on Linux only, the wgpu options carry it; an X server without Present keeps wgpu off Vulkan (GL kept), a set `WGPU_BACKEND` wins, other displays keep every backend, X11 only without Wayland (empty variables unset) |
| `src/x11_probe.rs` | 0 (+2 Linux) | no server gives no answer (nothing closed), a server lists its extensions and not a made-up one |
| `src/app/state.rs` | 15 | pane workspace follows the folder, falls back to the opening workspace, none when deleted; a discard request runs the frame's UI once (egui would run it twice); egui's style follows the app theme, not the OS; the style keeps the app's widget metrics and placeholder colour, a pane of a deleted workspace is under Other |
| `src/ui_kit/containers.rs` | 1 | popup list items fill a list at least as wide as its anchor |
| `src/ui_kit/text.rs` | 2 | a placeholder is drawn in its text box's font (font id and text style) |
| `src/app/ui/pane_renderer.rs` | 13 | drop-preview geometry: join covers the leaf, each edge covers the matching half; the active text box id is read and written without taking egui's context lock twice (no deadlock, also while another thread asks for repaints); a press in another split's content focuses it, outside it or on a popup over it does not; on its bar or edge grab strip only a click does, a drag from its bar never; a text box that takes the keyboard shows its cursor at once; a terminal with the keyboard keeps it without ending a composition |
| `src/app/ui/pane_labels.rs` | 32 | per-content-kind display text (a note: "Notes · <workspace>"), tooltips (a note: where it is kept), pane directory, workspace colour, untitled buffer numbering, the workspace rule (subfolder, outside every workspace, no folder yet, folder over opened-in, files, notes, deleted) |
| `src/app/ui/dialogs.rs` | 1 | unsaved-changes note wording |
| `src/app/macos_menu.rs` | 10 | every titlebar toggle in the menu once, Mac placement and wording (Show/Hide titles, checkmarks, Settings… stays open), shortcut → key equivalent, exact-chord match (Shift not applied), menu state |
| `src/app/view_toggles.rs` | 1 | toggle list has no duplicates |
| `src/app/macos_fullscreen.rs` | 2 | only full-screen windows are touched, names NUL-terminated |
| `src/macos_objc.rs` | 4 | names NUL-terminated, nil receivers ignored, NSString round trip, class definition reused |
| `src/app/closed_sessions.rs` | 15 | a damaged or missing manifest keeps the saved output, a first closed session sets nothing aside, a new closed session never takes the number of an output that is there, manifest default and round trip, push evicts the oldest (and its scrollback file), remove, ids, compressed scrollback round trip, folder size, empty scrollback writes no file |
| `src/app/conflict_parser.rs` | 25 | conflict blocks (single, several, empty sides, at the start / end), marker labels, malformed markers left as context, empty file, each choice, an unresolved file the same byte for byte, CRLF and a missing last newline kept, `diff3` common text on neither side (also with a conflict inside it), text that only looks like a marker, two possible separators, bases or ends are not offered, markers of another length than the given one are text |
| `src/app/conflict_pane.rs` | 9 | each choice written at once, a file changed outside is shown and never written over, an aborted merge stays aborted, a deleted file is not brought back, a conflict it can't resolve is never counted as done, a failed write is not shown as made, opening it again shows the next conflict, a link stays one, a file with nothing to choose says why |
| `src/app/commit_dialog.rs` | 7 | refused messages wait in their own repository, latest first; one comes back whole while nothing was committed since, else the message alone; before the first commit; a choice made before the worker's answer stands; edited kept, emptied given up; Amend starts from the last message unless a refused one is there |
| `src/app/gitignore_file.rs` | 6 | a line of its own, no duplicates (CRLF, spaces after it), a space before a name is part of it, a file that is not UTF-8 keeps everything, missing vs unreadable, a name stands for itself |
| `src/app/ui/failure_box.rs` | 2 | the whole reason is there, and silence is said; an endless one is cut at the end that matters less |
| `src/app/cursor_blink.rs` | 11 | blink phases, input and pane switches restart the cycle, stops after the idle timeout (last wake-up on it), resumes on input, steady when not blinking, clock before the start |
| `src/app/git_cmd.rs` | 4 | what git prints, a failure in git's own words, a folder that is gone, a command past its limit is stopped and says so |
| `src/app/labels.rs` | 12 | built-in labels, custom ids, add / remove (built-ins stay), orphaned ids stripped, round trip, icon palette |
| `src/app/scrollback_inject.rs` | 7 | restored scrollback goes in before the shell's output (plain, coloured, large, chunked, separator, empty) |
| `src/app/not_started.rs` | 4 | only a limit keeps a session from starting, a failed one is tried again only when asked or shown again, one held back goes on by itself, the message names the limit and only output there is |
| `src/app/find_in_tab.rs` | 1 | each kind of tab has its find bar, a waiting terminal and a window with no tab none |
| `src/app/actions.rs` | 2 | workspaces step around the ends of the list; every split action has its direction |
| `src/ui_kit/overlay_keys.rs` | 2 | Escape closes the overlay opened last, then the one under it; one that closed by itself no longer holds it |
| `src/app/ui/not_started_view.rs` | 3 | only a failed one has the Try Again button (clicked in real egui frames), Enter does the same when the tab has the keyboard, nothing of it is outside a tiny split |
| `src/app/spawn_guard.rs` | 9 | one that waits is told when and costs no strike, nothing starts after the breaker tripped, spawns up to the limit, refused over it once per window, the window slides, bursts never trip, a runaway loop trips for good, clock going back |
| `src/pty/foreground.rs` | 4 (+2 macOS, +13 Windows) | foreground process with and without a pid, arguments with one left out or not text are not known; Windows: command-line splitting (quotes, escaped and doubled quotes, backslashes, empty ones), a real program started by a real shell is detected, a real Git Bash runs nothing at its prompt; macOS: a real program's arguments are kept apart, the child found in what `ps` prints |
| `src/pty/macos_args.rs` | 5 (macOS) | arguments kept apart and the environment left out, a program that changed its title has only that, broken answers give nothing, a real process's own, a system process does not tell |
| `src/pty/console_job.rs` | 0 (+1 Windows) | an app ended by force leaves neither its console, shell nor program (its ignored helper is that app) |
| `src/pty/process_tree.rs` | 10 | the program under a shell (also through inner shells, console hosts and Git Bash's two), a process older than its parent or of unknown age is never a child and never hides the real one, a prompt runs nothing, descendants once each, parent loops end |
| `src/pty/hangup.rs` | 5 | a closing tab's shell is hung up once, a disarmed handle never kills, clones share state, a failing kill is logged, a real PTY shell ends |
| `src/macos_hotkeys.rs` | 5 | macOS's own shortcuts read (⇧⌘3, ⌃⌘Space), unknown key codes skipped, unique key codes, the live system list |
| `src/macos_key_repeat.rs` | 1 | the accent menu is off once installed |
| `src/app/macos_quit.rs` | 2 | a macOS quit request is cancelled and reported once, names NUL-terminated |
| **Total** | **1815 + 4 ignored (2 macOS, 1 benchmark, 1 a program a test runs)** on macOS | macOS-only updater tests are cfg-gated; Linux/Windows run fewer. DMG tests are serialized (`hdiutil_lock`) and cache images in `target/test-dmg-cache` |

## Release Workflow

- Releases are created by `.github/workflows/release.yml`, triggered on `v*` tag push
- Builds run on 3 platforms: Windows (x86_64-pc-windows-msvc), Linux (x86_64-unknown-linux-gnu), macOS (aarch64-apple-darwin)
- Linux builds in `.github/workflows/linux-package.yml` (also run by CI on every pull request): compiled in an `ubuntu:20.04` container so the binary needs glibc 2.31 at most (`scripts/check-glibc.sh` fails the build otherwise; `scripts/check-glibc-test.sh` proves it reads both objdump formats), packaged by `scripts/package-linux.sh`, then started by `scripts/linux-smoke.sh` under Xvfb on Ubuntu 20.04/22.04/24.04/26.04, Debian 12/13, Fedora and Rocky 9 (default renderer order and glow must stay up 10 s). The `release` job waits for all of it. A library winit opens at run time (dlopen) belongs in `packaging/linux/control`'s Depends; `deb_declares_every_library_opened_at_start_up` lists them
- **Never create a GitHub release before all builds succeed** — the `release` job depends on `build`, and a `cleanup-on-failure` job deletes any pre-existing release if any build fails
- To release: push a tag (`git tag vX.Y.Z && git push origin vX.Y.Z`) — do NOT create the release manually; let the workflow handle it
- Homebrew cask is `Casks/terminal-studio.rb` in this repo (users tap it by URL). Bump its `version` together with `Cargo.toml` in the release PR; `cask_version_matches_cargo_version` and `scripts/release.sh` fail on a mismatch

## Known Quirks & Gotchas

- egui runs **one UI pass per frame** here (`state::limit_ui_passes`, `max_passes = 1`): UI code writes key presses to PTYs and spawns/closes sessions as it draws, so egui's re-run after `request_discard` would do it twice. A widget that asks for a discard shows with a one-frame-late layout instead, as in egui 0.28
- egui's dark/light style choice is pinned to the app theme (`state::apply_theme_visuals` → `ctx.set_theme`), so the OS switching theme can't swap in egui's unstyled default
- Menus close on any click inside them (egui 0.32+). A menu item that must leave it open (Labels: tick several) uses `egui::menu::SubMenuButton` with `PopupCloseBehavior::CloseOnClickOutside`. Popups go through `egui::Popup` (`Popup::is_id_open/open_id/close_id`); egui's memory popup methods are private
- Translucent colours: always `theme::rgba_unmultiplied()` / `theme::with_alpha()`, never `Color32::from_rgba_unmultiplied` (clippy.toml disallows it): egui 0.32+ premultiplies in gamma space, which made every low-alpha fill 3–4× fainter than the design
- egui's spacing, default text sizes and animation time are pinned in `theme::apply_widget_metrics()` (egui 0.29+ changed the defaults: wider button padding, 20 px widgets, 13 pt text); a new egui default the UI depends on belongs there
- A popup list under a widget goes through `ui_kit::popup_below()` (items fill its width, as 0.28's `popup_below_widget` did); a text box with both a font and a placeholder uses `.font_with_hint()` (egui 0.32+ draws `hint_text` in the body font). Placeholders are drawn in the text colour (`weak_text_color` = `override_text_color`, as in 0.28)
- egui 0.37 caps a checkbox's corner radius (at 30 % of its size), so checkboxes are rounded squares, not the near-circles of 0.28; only egui's experimental theme API could change that
- `TextEdit::frame` takes a `Frame`: use `theme::frameless_text_edit()` for a borderless box (`Frame::NONE` would also drop its padding)
- In unit tests, drive egui frames with `crate::egui_test_frames::run_ui/run_pass`, not `ctx.run_ui` directly (a dropped frame output with unapplied textures panics in debug)
- In tests, use `Session::new_for_test(id, cols, rows)` (3 args, no Context/pty_tx) — available only under `#[cfg(test)]`
- In production, `Session::new` takes 6 args: `(id, cols, rows, cwd, ctx, pty_tx)`
- Mouse SGR coordinates are 1-based (not 0-based like grid internals)
- The `vte 0.13` tee parser in `reader.rs` runs on the raw byte stream — it sees the same bytes as alacritty but independently; keep `CwdPerformer` stateless across calls (it resets `new_cwd`/`new_prompt_ready` each read loop iteration)
- The watcher skips dotfile directories; hidden files inside tracked dirs are still visible
- Foreground process detection is cached with a 500ms TTL in `ForegroundWorker`; UI thread never calls OS APIs directly
- Git status refresh is debounced at 500ms
- Windows DWM, toolhelp, and `CreateMutexW` APIs are accessed via `windows-sys`; keep all such calls behind `#[cfg(target_os = "windows")]`
- `pane_trees` is not serialized — split layout resets on restart
- `grid.cursor.point.line.0` is `i32`; negative values indicate scrollback rows
- `display_offset` is the number of scrollback lines currently shown above the viewport (0 = live view)

# More Instructions for development
- Everything should be gracefully handled 
- Everything should be delegated to correct worker thread to keep main thread as available and snappy as possible. 
- Every UI interaction should be optimized and be snappy and responsive always. 
- App should never crash and everything should be caught and handled gracefully. 
- There should not be any memory leak or missing cleanup pending. 
- Code quality should be top notch. 
- Everything should have its own single responsibilty code. 
- No file should be monolith and everything should be split correctly. 
- Code should be reused as much as possible. 
- Code should be scalable and maintainable. 
- Code should be optimized for performance. 
- We should have 100% test coverage for features/code/path. 
- Our whole end to end development stack should be 100% correct.
- Text should be always visible even with dark background

