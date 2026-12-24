# Bugs found during the restructure

The restructure must not change how the app behaves. Bugs found along the way are written down here, to be fixed on their own, not inside a restructure step.

| Bug | Where | Found in task | Status |
|-----|-------|---------------|--------|
| A failed Windows resource compile is silent: the warning goes to stderr, where Cargo does not read it | `build.rs` | 1 | Open |
| With an extra window open the app redraws without pause, also when nothing happens: `last_title_sent` is one field for all windows, so each window's title replaces the other's in every frame, and every title sent asks for another frame | `src/app/ui/titlebar.rs`, `last_title_sent` in `src/app.rs` | 3 | Open. The recording shows it (`smoke/start_type_split_save`, "drawn without pause") |
