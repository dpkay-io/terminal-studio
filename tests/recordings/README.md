# Recordings

What the app draws, saves and sends to its shells in a set of scenarios, one text file per scenario and system: `<os>/<area>/<name>.txt`. A change that should not change anything must leave them as they are; one that should shows here what it changes. They show what the app does at the steps a scenario records, not everything it does: see [what they do not show](#what-they-do-not-show).

```
cargo test --features testkit --test scenarios                       # run all, compare
cargo test --features testkit --test scenarios -- smoke/ tabs/       # only those with one of these in their name
cargo test --features testkit --test scenarios -- smoke/ --record    # keep what they record now
cargo test --features testkit --test scenarios -- --repeat 20        # each 20 times; every run must be the same
```

What a run recorded is in `target/tmp/scenarios/<os>/`, with a `.log` beside it: what the scenario printed, every byte each terminal was fed, and when it was resized. What Windows' console makes of a shell's output is only there. A run also fails when a filter matches nothing, a scenario records nothing or ends before its end, or any thread of the app panics.

CI plays every scenario twice, and those whose recording is new or changed in the pull request up to 20 times (fewer when there are many: play them 20 times on your own computer). It uploads that folder when anything fails (`scenarios-<system>`). Look at every line that changed before you copy one here.

## Changing a recording

The recordings are locked: a pull request into `restructure` may add files here, but not alter or remove one, or turn one into something else, such as a symlink. The CI job `Recordings unchanged` (`.github/workflows/recordings.yml`) fails on that, also for this file.

Where the app is meant to behave differently, the pull request gets the label `recording-change`, which skips the job, and says why each recording changes. Look at every changed line before recording a scenario again: it must follow from that reason. A change that should not change anything never gets the label; if a recording of it differs, the change is what is wrong.

The harness is in `src/app/testkit`, the scenarios in `src/app/testkit/scenarios`.

`components/` records no app: each specimen of the component gallery (`src/ui_kit/gallery`) alone, brought to its state by a test pointer, one file per component: its states in the first theme, then what differs in colour in each other one. Only what is drawn and the pointer are written, so a new component adds a file and changes none.

A run of all scenarios (no filter) also fails unless every action, dialog, kind of pane, drag payload and drop target occurred in one of them (`scenarios/coverage_of_features.rs`, which says what counts; each run's `.features` files are beside what it recorded). An action counts when its keys are pressed or the palette runs it, **whether or not anything came of it**: a chord that did nothing is still counted, and a recording of it shows only that nothing changed. So each action a scenario is there for needs its own check of its effect (an assertion, or a recorded step that would differ without it).

`restore/` starts from the config folders in `tests/fixtures/config/`: `0.23`, `0.24` and `0.25` were written by those versions' own code (a test added to a checkout of the tag, driving the app without a window), with their folders replaced by `@WORK@`, and with values that are not the defaults (window and panel sizes, a folded panel, the split ratio, the workspace order), so that a value that is not read shows; `custom-keys/keybindings.json` by 0.25.0's `KeybindingsConfig::save`. Never edit them by hand to make a scenario pass.

## How to read one

Each step has these sections; one with nothing to say is left out.

| Section | What it holds |
|---------|---------------|
| `drawn` | Each window, thing by thing in the order it is painted. Places are `left,top width×height` in points, to a hundredth; colours `#rrggbb`, with `aa` when see-through. `within` is the part of the window that is drawn into: the rest is cut off |
| `shell` | Every byte typed into each shell since the last step |
| `files` | Files and folders made, changed or deleted since the last step, anywhere in the scenario's scratch folder: the app's data folder (`data/`), the scenario's own (`work/`), the home folder (`home/`), the rest. A folder's name ends in `/` |
| `window` | Size, place and pointer of each window; when it is drawn again if nothing happens (the clock stands still, so this is exact); what the app asked of it, and what a new one was opened with |
| `desktop` | File pickers, links and folders the app asked the system for |
| `clipboard` | The clipboard, when it changed |
| `state` | Tabs, splits, sessions, panels and open dialogs, as the app keeps them |

A step is recorded once the app is at rest: nothing under way, all of it drawn, and 1.2 s gone by, or a little more until every blinking cursor is shown. Two kinds of step are not:

- `… (one frame)` (`record_frame`): the very next frame, before anything has come to rest. Only what is drawn.
- `…: just before 150 ms` and `…: just after 150 ms` (`record_around`): both sides of the moment a wait of the app is over.

## What is written down differently from what it is

Two runs of the same program must give the same text. Most of that comes from how a scenario runs: the clock stands still until the scenario moves it, every scenario has the same folder each time, and it draws with egui's own fonts. So times and scrollback file names are recorded as they are.

These are all the rules that change what is written. Add one only for something that can differ between two runs of the same program, as narrow as it can be, with a test, and list it here.

| Rule | Why | Where |
|------|-----|-------|
| In `session.json`, the lists `group_layout.groups`, `last_pane_per_group` and `shown_md_tabs` are sorted, and fields are in alphabetical order | The app keeps these three in hash maps, so they are saved in any order. All other lists keep theirs | `files.rs` |
| `.zst` files are shown unpacked | The text matters, not how it was compressed | `files.rs` |
| Links are named, not followed, and the test's own programs (`bin/`) are left out | A link may lead anywhere | `files.rs` |
| `.git` folders are left out | Git's own times, and hashes made from them. What the app makes of them is drawn | `files.rs` |
| The same request to a window several times in a row is written once | The app repeats some every frame, and how many frames a wait takes depends on the machine | `recorder.rs` |
| A terminal's mesh is read back into text and boxes. A glyph that belongs to no character on a terminal's screen is `U+FFFD` | A mesh holds places in the font texture, which depend on what was drawn before | `terminal_drawing.rs` |
| A box in a mesh is given without its soft edge, half a pixel all round | That is the part in the full colour | `terminal_drawing.rs` |
| Any other mesh is given point by point, one of more than 16 points as a checksum of the same | Nobody would read more | `mesh_pieces.rs` |
| When a window is drawn again is rounded to a millisecond, and `drawn without pause` means it still wants another at once however often it is drawn while the clock stands still (`LOOKS_WITHOUT_PAUSE`) | egui computes some of these times in `f32`, and asks for a frame or two by itself after any input | `repaints.rs`, `rest.rs` |

On Windows the harness waits until a terminal shows what its console does (`console_screen.rs`). Two things a console can't know, and they may differ in exactly those: the text the app restored into the terminal, as the terminal wraps it now, only where the console has nothing; and the lines a terminal shows again when it gets taller, which makes it stand that many rows lower than the console. Those must be the lines it held in that place when it was last at rest. Nothing of this changes what is written down.

Left out because nobody can see it: what is fully transparent, and what is cut off entirely. A window that shows what it did in the last step says so in one line.

## Who has to ask for a frame

Outside a scenario the app is drawn only for input, or when it asked. A thread that changes something and does not ask is a bug nobody sees until the mouse moves, so here it is an error. Drawing and background work take turns (`turns.rs`): no thread hands anything to the app while frames are drawn, and after each piece of work frames are drawn until nothing moves. If the thread did not ask during its turn, none of them may show anything new. Nothing else excuses it: not another thread's request, not an animation, not a frame the app wanted anyway. How fast the threads are does not matter.

A frame that follows another without input, work, or time going by may show something new only if the last one asked for it at once.

New work on a thread needs a turn, from its first change to its request: `spawn_tracked` gives it one, a worker started with `spawn_worker` calls `testkit::turn` itself (both in `util.rs`). **Work without a turn is usually not noticed**: what it changes is drawn along with something else, and the scenario passes. So Clippy refuses every other way to start a thread (`clippy.toml`). It can't see whether a worker takes its turns: check that when you write or move one.

There is no exception, and none of the app's regular looks at something (its polls) is an excuse.

An image, or anything the graphics card paints by itself, can't be put into words: the scenario fails. The one exception is a picture egui makes itself (the gradients of its colour picker): the recording says `picture` and where, not what is in it.

## What they do not show

- Anything between two recorded steps: flicker, a wait that got longer or shorter, an animation on its way. Use `record_frame` and `record_around` where that matters.
- What a frame costs, how many were drawn, and how fast anything is.
- The same request to a window repeated.
- Work in the background that changes nothing on screen, also when it should have asked for a frame.
- A change on screen nobody asked to have drawn, if it came with input or as time went by, or if its thread asked too early: before the change, or for a later frame than it should. (Any other fails the scenario, see [above](#who-has-to-ask-for-a-frame).)
- What happens when a thread changes something in the middle of a frame: here they take turns.
- What `run()` in `lib.rs` does before the app starts: the main window's settings, the one-instance lock, logging, the choice of renderer.
- Which font a letter comes from, and its shape. Scenarios use egui's own fonts, not the system's.
- The colour the window is cleared with, and everything the graphics card does.
- macOS: the menu bar, full screen, and what goes through AppKit.
- Frames in which only `logic` runs, as for a minimized window.
- What the app tells an input method, and what screen readers get.
- The real clipboard, pickers, updater, network and system monitor.
- File permissions and times, and what is inside `.git`.
- Errors that are only logged.
