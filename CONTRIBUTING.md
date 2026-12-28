# Contributing to Terminal Studio

Terminal Studio is **alpha** software. The architecture is still evolving, so contributions are most useful in this priority order:

1. **Bug reports** — the most valuable thing right now
2. **Compatibility fixes** — escape sequences or TUI apps that don't work
3. **Small, focused code changes** — please open an issue first for anything non-trivial

---

## Reporting a Bug

Open an issue using the [bug report template](https://github.com/dpkay-io/terminal-studio/issues/new?template=bug_report.yml).

Good bug reports include:
- OS and shell (e.g. Windows 11 / PowerShell 7, Ubuntu 24.04 / bash)
- The application or command that triggered the problem
- What you expected vs. what happened
- Steps to reproduce, or a minimal escape sequence if it's a rendering issue

---

## Suggesting a Feature

Open an issue using the [feature request template](https://github.com/dpkay-io/terminal-studio/issues/new?template=feature_request.yml).

---

## Sending a Pull Request

1. Fork the repository and create a branch from `master`.
2. Keep the change focused — one fix or feature per PR.
3. Run `scripts/check.sh` before submitting: it runs what GitHub will check (formatting, Clippy, tests), on your system and, with Docker, on Linux too. `scripts/check.sh --help` says how; on Windows use Git Bash.
4. Write a clear PR description explaining what changed and why.

For anything beyond a small bug fix, open an issue first so we can agree on the approach before you invest time in the implementation.

---

## Building and Testing

```
cargo build          # dev build (opt-level 1)
cargo build --release
cargo test           # all unit tests
cargo clippy         # lints
cargo run --example gallery --features testkit   # which components there are
scripts/check.sh     # everything GitHub checks, before a push
scripts/compare-bench.sh origin/restructure   # is a frame slower? before each pull request
RUST_LOG=debug cargo run   # with debug logging (Linux/macOS)
$env:RUST_LOG="debug"; cargo run   # Windows PowerShell
```

See [README.md](README.md) for platform-specific prerequisites.

Before building a button, a list row or a dialog, look in the gallery: it shows every component of `src/ui_kit/` in each of its states and in any theme, with the call that makes it. A new component takes these steps:

1. a page in `src/ui_kit/gallery/pages/`, a small file named after the component's, listed in `pages/mod.rs`;
2. `cargo test --features testkit --test scenarios -- components/<name> --record`, which writes its recording for your system (read it, then commit it);
3. the Linux recording: `bash scripts/check.sh linux`, then copy `target/check/recorded/linux/components/<name>.txt` into `tests/recordings/linux/components/`; the Windows one comes from CI (the `scenarios-windows` artifact).

Only new files appear, so no pull request label is needed.

`scripts/compare-bench.sh <ref>` times whole frames of this checkout and of `<ref>`, counts their allocations, and fails when a case got slower or allocates more. A step of the restructure is compared with `origin/restructure`; at the end of each phase it is also compared with the tag `restructure-bench-baseline`, which shows what small steps added up to. Run it on a quiet machine; CI only checks that the cases work, as shared runners are too noisy to time. `<ref>` must have the benchmark (`tests/frame_bench.rs`), which `master` does not have yet.

---

## Code Conventions

- **Colors**: always use constants from `src/theme.rs`. Never hardcode `Color32::from_rgb(…)` in `app.rs`.
- **Limits CI enforces**: a file has 600 lines of production code at most and a function 100 (those already over may not grow); threads start with `util::StartThread`; views build buttons, text boxes, fonts and colours through `src/ui_kit/` and `src/theme.rs`; the layers in `tests/structure/layers.rs` use only what they may (a new file needs a row there); unused code is deleted, not allowed for a whole file. `tests/structure.rs` and Clippy say what to change when one is broken.
- **Platform guards**: wrap Windows-specific code with `#[cfg(target_os = "windows")]`.
- **No new dependencies** without discussion — keep the build lightweight.
- **Tests**: new terminal emulator behavior should come with a test in `src/terminal/tests.rs`.
