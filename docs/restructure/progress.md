# Restructure progress

This file records each step of the restructure as it lands: what was done, in which pull request, and how it turned out.

| Task | PR | Result |
|------|----|--------|
| 1. Library target and CI | #82 | Merged. The Windows program keeps its version details. |
| 2. Openings for the harness | #83 | Clipboard, file pickers, links and the clock can be replaced in tests. |
| 5a. Scenarios: workspaces, session list, files, editor | #90 | 28 scenarios recorded on macOS; Linux and Windows recordings come from CI. Six missing repaint requests were each removed to see a scenario fail. Bugs found are in bugs.md, none fixed. |
| 5b. Scenarios: notes, git, conflicts | not opened yet | 27 scenarios recorded on macOS; Linux and Windows recordings come from CI. Six missing repaint requests were each removed to see scenarios fail. Bugs found are in bugs.md, none fixed; several lose work. |
| 6a. Scenarios: search, dialogs, menus, settings, themes | #97 | 37 scenarios recorded on macOS; Linux and Windows recordings come from CI. Four missing repaint requests (search across sessions, file search, update state, system monitor), a changed theme colour, a lowered terminal contrast floor and an Escape that no longer closes dialogs were each made to see scenarios fail. Bugs found are in bugs.md, none fixed. |
| 6b. Scenarios: old config folders, failures, window widths, feature coverage | not opened yet | 16 scenarios recorded on macOS; Linux and Windows recordings come from CI. A full run now fails unless every action, dialog, pane kind, drag and drop target occurs. Restores from folders written by 0.23.2, 0.24.0 and 0.25.0. Bugs found are in bugs.md, none fixed; one loses saved terminal output. |
