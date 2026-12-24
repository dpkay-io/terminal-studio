# Bugs found during the restructure

The restructure must not change how the app behaves. Bugs found along the way are written down here, to be fixed on their own, not inside a restructure step.

| Bug | Where | Found in task | Status |
|-----|-------|---------------|--------|
| A failed Windows resource compile is silent: the warning goes to stderr, where Cargo does not read it | `build.rs` | 1 | Open |
| With an extra window open the app redraws without pause, also when nothing happens: `last_title_sent` is one field for all windows, so each window's title replaces the other's in every frame, and every title sent asks for another frame | `src/app/ui/titlebar.rs`, `last_title_sent` in `src/app.rs` | 3 | Open. The recording shows it (`smoke/start_type_split_save`, "drawn without pause") |
| A folder the app begins to watch (a new terminal, `cd`) shows its files late: the watcher's thread hands them over and asks for no frame, so the file browser says "(empty directory)" until the cursor blinks or the mouse moves. The same when it stops watching one | `sync_cwds` in `src/app/watcher.rs` | 3 | Open. The harness knows it by name (`NEVER_ASKS` in `src/app/testkit/rest.rs`) |
| A terminal whose size changed shows it late: it is resized after it was drawn, and no frame is asked for, so lines that wrap differently or come back out of the history show only once the shell prints, the cursor blinks or the mouse moves | the end of the PTY resize step in `src/app.rs` (`take_settled`) | 3 | Open. The harness lets only that frame through (`LastFrame::follow` in `src/app/testkit/repaints.rs`) |
