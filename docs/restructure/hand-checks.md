# Hand checks

Things that tests and CI cannot check, to be tried by hand in the running app before the restructure is merged into `master`.

| Check | Platform | Task | Result |
|-------|----------|------|--------|
| Drag a tab, a file and a workspace card from one window onto the other (the recorded scenarios drag within one window: the system keeps the pointer in the window a drag started in) | macOS, Windows, Linux | 4 | |
| Drag a workspace card out of the window and let go over the desktop: it opens in a window of its own | macOS, Windows, Linux | 4 | |
| The window buttons: minimise, then restore from the Dock or taskbar and check it draws again; zoom / maximise (macOS goes through AppKit, which no test reaches) | macOS, Windows, Linux | 4 | |
| Type Japanese or Chinese with the system's input method into a terminal: whether composing works there at all (the recorded scenarios compose only in the rename box) | macOS, Windows, Linux | 4 | |
