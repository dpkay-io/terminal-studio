# UI differences

Every place where the app looks or acts differently after a restructure step is listed here, so that each one is either accepted or put back.

| Difference | Where | Task | Decision |
|------------|-------|------|----------|
| Log lines name their source as `terminal_studio_app::…`, before `terminal_studio::…`. Diagnostics only: nothing in the window changes. A `RUST_LOG` filter that names a module (`terminal_studio::app=debug`) must use the new name; `terminal_studio=debug` still works | Log files, `RUST_LOG` | 1 | Accepted: the library must not share the program's name |
