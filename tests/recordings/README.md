# Recordings

What the app draws, saves and sends to its shells in a set of scenarios, one text file per scenario and system: `<os>/<area>/<name>.txt`. A change that should not change anything must leave them as they are. A change that should shows here exactly what it does.

```
cargo test --features testkit --test scenarios                       # run all, compare
cargo test --features testkit --test scenarios -- smoke/             # only those with this in their name
cargo test --features testkit --test scenarios -- smoke/ --record    # keep what they record now
cargo test --features testkit --test scenarios -- --repeat 20        # each 20 times; every run must be the same
```

What a run recorded is in `target/tmp/scenarios/<os>/`, with a `.log` beside it of what the scenario printed. CI uploads that folder when a recording is missing or different (`scenarios-<system>`). Look at every line that changed before you copy one here.

The harness is in `src/app/testkit`, the scenarios in `src/app/testkit/scenarios`.

## How to read one

Each step has these sections; one with nothing to say is left out.

| Section | What it holds |
|---------|---------------|
| `drawn` | Each window, thing by thing in the order it is painted. Places are `left,top width×height` in points, to a hundredth; colours `#rrggbb`, with `aa` when see-through. `within` is the part of the window that is drawn into: the rest is cut off |
| `shell` | Every byte typed into each shell since the last step |
| `files` | Files made, changed or deleted since the last step in the app's data folder (`data/`) and in the scenario's own (`work/`) |
| `window` | Size, place and pointer of each window, and what the app asked of it |
| `desktop` | File pickers, links and folders the app asked the system for |
| `clipboard` | The clipboard, when it changed |
| `state` | Tabs, splits, sessions, panels and open dialogs, as the app keeps them |

## What is written down differently from what it is

Two runs of the same program must give the same text. Most of that comes from how a scenario runs: the clock stands still until the scenario moves it, every scenario has the same folder each time, and it draws with egui's own fonts. So times and scrollback file names are recorded as they are.

These are all the rules that change what is written. Add one only for something that can differ between two runs of the same program, as narrow as it can be, with a test, and list it here.

| Rule | Why | Where |
|------|-----|-------|
| In `session.json`, the lists `group_layout.groups`, `last_pane_per_group` and `shown_md_tabs` are sorted, and fields are in alphabetical order | The app keeps these three in hash maps, so they are saved in any order. All other lists keep theirs | `files.rs` |
| `.zst` files are shown unpacked | The text matters, not how it was compressed | `files.rs` |
| `.git` folders are left out | Git's own times, and hashes made from them. What the app makes of them is drawn | `files.rs` |
| The same request to a window several times in a row is written once | The app repeats some every frame, and how many frames a wait takes depends on the machine | `recorder.rs` |
| A terminal's mesh is read back into text and boxes. A glyph that belongs to no character on a terminal's screen is `U+FFFD` | A mesh holds places in the font texture, which depend on what was drawn before | `terminal_drawing.rs` |
| A box in a mesh is given without its soft edge, half a point all round | That is the part in the full colour | `terminal_drawing.rs` |

Left out because nobody can see it: what is fully transparent, and what is cut off entirely. A window that shows what it did in the last step says so in one line.

Not recorded at all: when the app asks to be drawn again, and egui's ids.
