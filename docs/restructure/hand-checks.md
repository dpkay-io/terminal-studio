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
