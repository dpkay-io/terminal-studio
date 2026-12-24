# Bugs found during the restructure

The restructure must not change how the app behaves. Bugs found along the way are written down here, to be fixed on their own, not inside a restructure step.

| Bug | Where | Found in task | Status |
|-----|-------|---------------|--------|
| A failed Windows resource compile is silent: the warning goes to stderr, where Cargo does not read it | `build.rs` | 1 | Open |
