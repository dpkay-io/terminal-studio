# Controls not yet built from `ui_kit`

For the tasks that move the views onto components: what each control built by hand looks like today, and what `ui_kit` still has to gain for it. Line numbers are as of Task 10; search for the text if they have moved.

A component must draw a site as it is drawn now. Where two sites differ, that is two named variants, never a number or colour handed in.

## How to read the tables

- Size is the text size in points (10 `ICON_SM`, 11 `FONT_UI_SM`, 13 `FONT_UI_MD` and egui's default, 14 `FONT_UI_LG`/`FONT_TERM`). `HEADER_H` is 26, `BTN_W` 24.
- A framed button with nothing said has egui's look: the app's `R_MD` (6) corners, padding 4 by 1, at least 18 high (a `small_button` has no vertical padding and no minimum). `R_SM` is 3.
- A frameless one with no size of its own is as big as its text, at least 18 high.
- Cursor is today's. It is never a variant: a separate change to `master` gives every egui button, menu entry, list entry, checkbox, radio choice and drop-down the pointing hand, and is merged into this line.
- A control with nothing under "disabled" is never disabled by itself.

## Icon buttons

None of the raw icon buttons fits `IconButton::show_at`: all flow in the layout. A header square (`HEADER_H`) is `HeaderButton`; what the others still need comes with their first user: `enabled` and a hover text shown also while disabled (`git_diff.rs:30`).

The dropped-files zone (`os_drop.rs`) and the find bar's own frame and lines are painted by their views; their texts are laid out by `ui_kit` (`wrapped_sized`, `unwrapped_code`).

`FramedSearch`, `HeaderButton`, `IconToggle` and `TightButton` are types of their own, not forms of `SearchField`, `IconButton` or `Button`: as forms they would carry options only they use. `TightButton` is drawn by `button::draw` as `Button` is; the other three set up their own egui control, for its least size, its on state or its frame. For Task 25, `FramedSearch` fixes a 13 pt proportional font and takes the whole width: the palette types in monospace, the switcher in the body font and narrower.

| Site | What | Size of the button | Font | Colour | Cursor | Disabled |
|---|---|---|---|---|---|---|
| `app.rs:1696` | close in the Markdown tabs' menu, hover text | none, frameless | 11 | `overlay1` | hand | moved: `BareButton`, small (`features/right_panel/markdown_tab.rs`) |
| `git_diff.rs:30` | previous / next change | none, frameless | 13 | `text` | hand | `overlay0`, arrow, hover text still shown |
| `git_panel.rs:223` | refresh, hover text | none, frameless | 13 proportional | `text` | hand | |
| `git_panel.rs:538` | a row's button, hover text | none, frameless | 14 monospace | by caller | hand | |
| `notes_header.rs:255` | notes file menu, whole hover text | `HEADER_H` square, frameless | 13 | by state: warning or error, `accent`, `fg_muted` | hand | moved: `HeaderButton`, coloured |
| `preview_header.rs:223` | `header_icon_button` (used by other headers too) | `HEADER_H` square, frameless | 13 | default | hand | moved: `HeaderButton` |
| `failure_box.rs:51` | dismiss, hover text | none, frameless | 11 | `text` | hand | |

## Text buttons

| Site | What | Frame and size | Font | Colour | Cursor | Disabled | Component / variant to add |
|---|---|---|---|---|---|---|---|
| `app.rs:1814` | "+" save as workspace | egui's, `R_MD` | 11 | `accent_strong` on a plain button | hand | | moved: `SmallAccentButton` |
| `dialogs.rs:228` | close the switcher "×" | egui's, `R_MD`, `BTN_W` square | 14 | default | hand | | `Button` plain, square |
| `git_panel.rs:554` | text button, hover text | egui's, `R_SM` | 11 | `accent_strong` on a plain button | hand | | `Button` plain, tight corners |
| `git_panel.rs:572` | `filled_button` | filled by caller, `R_SM` | 11 | `text_on` the fill | hand | filled `surface1`, text `text_on` it, then egui's fade | `ToolbarButton` with a disabled look (this one) |
| `failure_box.rs:62` | "anyway" | egui's, `R_SM` | 11 | `text` | hand | | `Button` plain, tight corners |
| `open_folders_dialog.rs:124` | "Open … instead" | egui's, `R_SM` | 11 | default | hand | | moved: `TightButton` |
| `workspace_dialogs.rs:133` | "Delete" | egui's, `R_MD`, 1 px `error` outline | 13 | `error` on a plain button | hand | | moved: `DangerOutlineButton` |
| `settings_overlay.rs:535, 574, 613` | open log folder, check again, retry | `small_button` | 13 | default | hand | | `Button` plain, small |
| `settings_overlay.rs:582, 603, 626` | update, restart, check for updates | egui's | 13 | default | hand | | `Button` plain |
| `zoom_badge.rs:61` | "125%" pill, hover text | `surface1`, `border_subtle` outline, `R_MD`, width by label | 11 | `text` | hand | | moved: `PillButton` |
| `app_files_notice.rs:121` | dismiss and show folder | frameless | 13 | the notice's own | hand | | moved: `BareButton` |
| `session_list.rs:416` | header extras, hover text | egui's | 13 | default | hand | | `Button` plain |

## Menu and drop-down entries

All are egui's default button or selectable row with the default look, 13 pt, hand, unless said.

| Site | What differs | Component / variant |
|---|---|---|
| `git_panel.rs:413-455` | "Delete file", "Revert changes" in `error` | moved: `MenuItem`, `Danger::Strong` |
| `workspace_section.rs:458-477` (Open in New Window and the rest) | | `MenuItem`; only "Close all sessions" has moved |
| `workspace_section.rs:483, 580` | "Close all sessions" in `danger_fg` | moved: `MenuItem`, `Danger::Soft` |
| `session_list.rs:380, 389, 428, 486, 498, 507, 1094, 1098, 1704, 1714, 1719, 1854` | hover text on some | `MenuItem` |
| `session_list.rs:1765` | a label: ✓ or room for it, icon and name, in the label's colour made readable on `base_rgb`; the menu stays open | `MenuItem`, in the label's colour |
| `session_list.rs:1776` | "+ New label…" in `fg_path` | `MenuItem`, accented |
| `session_list.rs:1790` | "Close" in `danger_fg` | `MenuItem`, danger |
| `info_bar.rs:370, 374, 393` | | moved: `MenuItem` |
| `closed_sessions_picker.rs:270, 274` | | moved: `MenuItem` |
| `notes_header.rs:397` | hand, hover text | moved: `MenuItem` |
| `split_divider.rs:146` | hover text | moved: `MenuItem` |
| `file_browser.rs:368, 376` | | moved: `MenuItem` |
| `term_context_menu.rs:49` | at least 22 high, menu 140 wide; disabled without a selection | moved: `MenuItem`, `tall`, `enabled` |
| `containers.rs:121` | the dialog's own "×" | moved: `Dialog::closable` |

## Text boxes

| Site | Look | Component / variant |
|---|---|---|
| `search_bar.rs:56` | frameless, 11 pt, hint in the same font, icon before it; around both a painted box `SEARCH_BAR_H` (22) high: `bg_input`, `R_SM`, 1 px `border_focus` while focused, else `border_subtle` | moved: `SearchField` |
| `find_bar.rs:116` | framed, 13 pt monospace, fixed rect | its box: Task 25, which brings `FramedSearch` a monospace font, and a rectangle of its own for this one. ▲ ▼ are `IconButton`, the count `unwrapped_code` |
| `command_palette.rs:75` | framed, 13 pt monospace, dialog width | `SearchField` |
| `closed_sessions_picker.rs:71` | framed, 13 pt, `text`, full width | moved: `FramedSearch` |
| `dialogs.rs:245` | framed, body font, dialog width less 40 | `SearchField` |
| `dialogs.rs:1093` | commit message: 2 rows, monospace, full width | `TextField` multiline, which must give Enter back its new line |
| `session_list.rs:1640` | rename: own id, 13 pt, the row's text colour, the row's width | `TextField` with id, font, colour, width |
| `note_text_box.rs:75`, `pane_renderer.rs:499, 515` | the notes and code editors | stays egui's: the notes need `TextEdit`'s own output (cursor and undo history) |

## Controls the lint does not name

These do not show in `raw_controls.txt`.

| Site | What | Look | Cursor | Component |
|---|---|---|---|---|
| `preview_header.rs:196` | 👁 preview toggle (`Button::selectable`) | frame only while on or hovered, 16 pt, `text` on / `fg_muted` off, fixed size, hover text | hand | moved: `IconToggle` |
| `session_list.rs:374` | "+ New" (`menu_button`) | egui's, 13 pt, hover text | hand | menu button (12) |
| `session_list.rs:423` | "more" (`menu_button`) | egui's, 13 pt, hover text | hand | menu button |
| `left_panel/sort_menu.rs:23` | ⇅ (`menu_button`) with radio entries at `:27` | egui's, 13 pt, hover text | hand | left: egui's menu button, entries `ui_kit::radio`; a checked `MenuItem` is drawn otherwise |
| `session_list.rs:1730` | "Labels" (`SubMenuButton`), stays open on a tick | egui's | hand | `MenuItem` submenu |
| `notes_header.rs:371, 382` | file choices (`radio`) | egui's | hand while it would change something | left as `radio`: a checked `MenuItem` is a filled entry, which looks otherwise, and these show the hand only when picking would change something |
| `new_label_dialog.rs:43` | icon grid (`selectable_label`) | 18 pt, the chosen one filled | hand | an icon choice grid, or `Chip` with an icon |
| `app.rs:1687` | Markdown tabs' menu entries (`selectable_label`) | 11 pt | hand | moved: `MenuItem`, `small`, `checked` (`features/right_panel/markdown_tab.rs`) |
| `app.rs:1707` | "Close All (n)" in the same menu (`selectable_label`, never selected) | 11 pt, `error` | hand | moved: `MenuItem`, `small`, `checked(false)`, `Danger::Strong` |
| `session_list.rs:596, 677, 693` | filter drop-down entries (`selectable_label`), labels in their colour | 13 pt | hand | `MenuItem` checked |
| `settings_overlay.rs:406` | cursor style (`selectable_label` row) | egui's | hand | `Chip` differs in look: a segmented choice |
| `settings_overlay.rs:471, 515` | shell and log level (`ComboBox`), entries `:475, 487, 519` | egui's | hand | `drop_down()` in `ui_kit/choices.rs`; entries moved: `MenuItem::checked` |
| `settings_overlay.rs:26, 145, 368, 383, 448` | numbers (`DragValue`) | egui's | egui's resize arrows | number field (none planned yet) |
| `color_choice.rs:54` | egui's colour picker | egui's | egui's | stays egui's |

Painted by hand on `ui.interact` or `allocate_exact_size` (no egui widget draws them; they move with their rows):

| Site | What | Cursor |
|---|---|---|
| `titlebar.rs:916` (`button_face`) | every title bar button | hand unless disabled |
| `titlebar.rs:749` | macOS traffic lights | hand |
| `titlebar.rs:833` | update pill | hand |
| `session_list.rs:552, 634` | the two filter drop-down boxes, 22 high | hand |
| `session_list.rs:781, 990, 1206` | filter rows, split headers, session rows | hand; split headers arrow |
| `workspace_section.rs:277-360, 522` | workspace cards, ⚙, note icon, "Other" | hand on card, ⚙ and "Other"; nothing of its own on the note icon |
| `tab_bar.rs:164` | pane tabs | hand |
| `settings_overlay.rs:260` | theme swatches | hand |
| `dialogs.rs:517, 592` | switcher rows | hand |
| `closed_sessions_picker.rs:259`, `git_panel.rs:353`, `file_browser.rs:168-320` | list rows | hand |
| `split_divider.rs:71`, `app.rs:1958` | dividers | resize |
| `renderer/terminal_pass.rs:532` | the terminal's scrollbar, dragged; wider while the pointer is near | arrow |

## Structure components (Task 11)

What was drawn by hand when the task began. "Moved" rows are built by the component named; the rest name the component and what it still lacks. Line numbers are as of 056bf23.

### Tab strips

| Site | Size, spacing, font, colours | Hover, selected, cut-off | Input | Component |
|---|---|---|---|---|
| `app.rs:1465-1645` right panel: Directory, Git Diff, one Markdown file | 26 high (`HEADER_H`), no space between tabs, egui's `selectable_label`, 13 pt; `surface0` strip; `text` when active, else `fg_muted`; 2 px `accent` underline, `SP_2` in from each side, corner 1 | egui's fill while hovered or active; the text brightens with it (`hovered_tab_text`); no focus ring beyond egui's; names never cut: the strip scrolls sideways, a 14 px dark fade with ‹ › at a cut end | click; hover text on Directory and Git Diff (made every frame); one Markdown file has a × (`SP_1` after it, 26 square, frameless, 13 pt `overlay1`, hand, hover text) | moved: `TabStrip`, `TabTrailing::Close` |
| `app.rs:1646-1725` several Markdown files as one tab | the same tab, then ▴ / ▾ (11 pt `overlay1`); filled also while its menu is open, its text then `text`; underline only when a file is shown | as above | click opens or shuts a menu (`popup_below`): the files, scrolling past half the window (at least 120 high), each a 11 pt `selectable_label` with a frameless × (hover text "Close"), then "Close All (n)" in `error`; a click outside shuts it | moved: `TabStrip`, `TabTrailing::Menu`; the menu is in `features/right_panel/markdown_tab.rs` (`MenuItem`, Task 12) |
| `tab_bar.rs:43-332` pane tabs | painted, `TAB_W` / `TAB_W_ACTIVE`, the split's bar high, colour strip, top corners `R_MD` | hover fill fades in; ✕ on hover or active; name ends in …, whole name, folder and workspace on hover | click, double click renames, middle click closes, right click menu, drag | left: painted by `tab_bar.rs` in functions of their own; the name is `ui_kit::elided_sized`, ✕ `IconButton` |
| `git_diff.rs:71` Inline / Side by Side; `settings_overlay.rs:396` cursor style | rows of choices | | click | a segmented choice (`Chip` / `ToolbarButton`), not a tab strip |

### List rows

| Site | Size, spacing, font, colours | Hover, selected, cut-off | Input | How it fits `ListRow` |
|---|---|---|---|---|
| `command_palette.rs:133, 395, 485` commands and files | `DIALOG_ITEM_H`, `R_MD`; title 11 pt at `SP_3` (commands) or after the extension badge (files); path at the right edge; shortcut in a badge | `surface1` when selected, `surface0` hovered, both fading; hand. A name ends in …, a path starts with it; whole on hover | click; the moving mouse selects | moved: `ListRow` with `kind`, `subtitle`, `keys`, `whole` |
| `session_list.rs:779` search results | 20 high, `R_SM`, 11 pt monospace, `bg_row_active` / `bg_row_hover`, no fade | cut by characters, ending in …, no hover text | click | needs a compact, unfaded variant (Task 24) |
| `session_list.rs:1204` session rows | `SESSION_ROW_H`, `R_MD`; workspace bar, split marker, finished dot, name 13 pt, label icons, ↗, ✕ | three states (focused, on screen, neither), fade only for the last; ✕ fades in; name ends in …; hovering the row always shows its title, folder and workspace; label icons show their names | click and drag, middle click, right click, drop line, scrolled to | Task 24: a state type in place of `selected` (`sections::RowState` moves here if the looks stay), it needs a slot before the title for bar, marker and dot, and a closure after it that draws icons and ✕ and returns how much room it took, a rename field in the title's place, `Sense::click_and_drag` |
| `session_list.rs:552, 634` filter boxes (workspace, label) and their entries | painted, `SEARCH_BAR_H` (22) high, `R_SM`, `bg_input` with a border, 13 pt name, ▴ / ▾ | border lights while open; hand; name ends in …, whole on hover; entries are egui `selectable_label`s in a popup | click opens, a pick or a click outside shuts | a drop-down, not a list row (none yet) |
| `session_list.rs:990` split headers | painted, `HEADER_H`, 11 pt, a 2 px `accent` bar when focused, + at the right | name ends in …, whole on hover; accent fill under a drag that would move there | right click (splits only, not "Other"), +, drop target | a `SectionHeader` variant: painted, a focus bar, +, a drop target and a menu (Task 24) |
| `workspace_section.rs:240, 496` workspace cards and "Other" | a card is `HEADER_H` high, `GIT_ROW_H` more only with a git branch or changes (then the second line), `R_MD`, tinted by the workspace, border when highlighted, 13 pt name, note mark, ⚙, active bar; "Other" is 28 high, 14 pt, `surface0` / `surface2` with a border, ▶ before the name when highlighted. Neither is painted when out of sight (`is_rect_visible`) | a card's tint fades in on hover and the ⚙ brightens; hand; name ends in … (`ui_kit::elided`), and hovering the name always shows it whole | a card: click, drag and right click on the name, click on the ⚙, drag on the note mark. "Other": click anywhere, right click while it has sessions | Task 24: a card form (two title lines, tint for a fill, trailing ⚙ with a response of its own) |
| `git_panel.rs:332-400` changed files | a flowing row: status badge, name label (13 pt monospace), buttons at the right | name ends in … (egui shows it whole on hover) | click, double click, drag, right click, on the name only; a conflict: click and right click | Task 28: not one clickable rectangle, so it needs a flowing form, or stays labels and buttons |
| `file_browser.rs:90-345` folders and files | labels, 13 pt, truncated; chevron or icon before | hand; hover text: "Double-click to open terminal here" on a folder, the name on a file in the tree, the full path on a found file; a revealed file is strong `accent` on a fading fill | folders: click toggles, double click opens a terminal, right click. Files: click, drag, right click | stays drawn by `features/right_panel/directory_tab.rs`: no component draws a clickable label that is cut with …, and these rows have one user |
| `closed_sessions_picker.rs:146-280` closed sessions; `dialogs.rs:530-600` switcher entries | a `Frame` as tall as its two lines; `R_SM` for closed sessions, `R_MD` for the switcher | the selected closed session is filled `surface1`; a switcher entry is `surface0`, `surface1` when active, its letter's chip `blue`, else `overlay0`; no hover fill | click; right click on closed sessions | closed sessions: left, drawn by `record_row` (a `ListRow` is one line high). Task 25: a two-line row sized by its contents |
| `dialogs.rs:495-525` switcher column titles | a `Frame` tinted by the workspace (0.75 of its colour when chosen, else 0.55), `R_MD`, number chip and name | hand | click goes to the workspace | a clickable heading, one user: Task 25 |

### Section headers

| Site | Look | Input | Component |
|---|---|---|---|
| `settings_overlay.rs:234, 356, 505, 550` | capitals, 11 pt strong `fg_secondary`, `SP_2` under | | moved: `SectionHeader::caption` |
| `git_panel.rs:506` (Conflicts, Committed, Staged, Changes) | 13 pt strong, the list's colour; buttons at the right, `SP_4` in; `SP_2` under | the buttons | moved: `SectionHeader::new` |
| `workspace_section.rs:60` | `HEADER_H`, 13 pt strong, never cut; ▶ / ▼ (26 square, frameless, hand, hover text), then ⇅ | collapse, sort | moved: `SectionHeader::panel` |
| `session_list.rs:360` | `HEADER_H`, 13 pt strong, the title cut to the room the buttons leave | "+ New", Duplicate and Close All (in a "⋯" menu when narrow), ⇅ | Task 24: `panel` with the actions laid out first and the title cut |
| `notes_header.rs:95` | its own title row and icons | ⚙, 👁, ▼, pane | stays `NotesHeader`; its buttons are `HeaderButton` and `IconToggle`, its title row `TitleRow`; its ▼ is the panel header's `collapse_arrow` |
| `settings_overlay.rs:709` shortcut groups; `command_palette.rs:173` "RECENT FILES" | 13 pt strong `fg_path`, `SP_1` under; 11 pt `fg_muted` | | two more captions, one user each: not made variants |

### Empty states

| Site | Look | Component |
|---|---|---|
| `pane_renderer.rs:394` binary file | centred in the pane, 16 pt `overlay0` | moved: `EmptyState::fill`, `FillSize::Notice` |
| `pane_renderer.rs:1119`, `app.rs:2219`, `dialogs.rs:455` no tabs in a split, no sessions, none to switch to | centred, 14 pt `overlay0` | moved: `FillSize::Term` |
| `pane_renderer.rs:1225` filtered out | centred, 13 pt `overlay0` | moved: `FillSize::Body` |
| `file_browser.rs:272` empty or unreadable folder, no matching files; `app.rs:1874, 1899` searching, no folder | 13 pt italic `overlay0`, where the content would start | moved: `EmptyState::new` |
| `git_panel.rs:589` clean tree | `SP_4` down, centred across: 14 pt italic, 11 pt under it, `overlay0` | moved: `EmptyState::new(..).hint(..)` |
| `command_palette.rs:113, 166, 240`, `closed_sessions_picker.rs:141`, `note_preview.rs:15` | `SP_4` down, 11 or 13 pt, `overlay0`, `subtext0` or `fg_muted`; the preview's zooms | three more looks: for Task 25 to merge or name |
| `session_list.rs:305-325` search in all sessions | a line of 11 pt `subtext0` above the results: "Searching…", "No matches" or how many | not an empty state: a label, Task 24 |

### Scroll areas

| Site | Kind | Component |
|---|---|---|
| `session_list.rs:845` (sessions), `workspace_section.rs:215` (workspaces) | down; the bar takes no room and is not seen (set on the `Ui` around it) | moved: `ScrollKind::Panel` for the two lists; the session search results (`session_list.rs:752`) keep egui's bar and stay plain |
| `app.rs:2079`, `pane_renderer.rs:437, 616`, `command_palette.rs:124, 187, 254` | down, keeps its room (`auto_shrink` off) | moved: `ScrollKind::Page` |
| `app.rs:2091`, `pane_renderer.rs:454, 642, 743`, `conflict_resolver.rs:113` | both ways, keeps its room; the panes' editors and diffs do not animate | moved: `ScrollKind::Document` |
| `app.rs:1474` | across, thin bar, fades at the ends | moved: inside `TabStrip` |
| `tab_bar.rs:108` | across, bar always hidden | left: plain `egui::ScrollArea`, the only one of its kind |
| `app.rs:1680` (the Markdown files menu), `app.rs:1758`, `settings_overlay.rs`, `closed_sessions_picker.rs:146`, `dialogs.rs:448`, `failure_box.rs:105`, `not_started_view.rs:33`, `open_folders_dialog.rs:162`, `markdown.rs` | each its own options (direction, max height, stick to bottom, no minimum height) | plain `egui::ScrollArea` |

The line over the file tree (workspace name, ›, path) stays egui labels in `features/right_panel/directory_tab.rs`: `path_line` draws a path otherwise (not selectable, `full_hover_text`), and nothing else has this line.

## Painted badges

`git_panel.rs:500` (status letter, monospace), `command_palette.rs:407, 505` (extension and shortcut hint). The palette's two are now painted by `ListRow`; the status letter moves with the git panel's rows (Task 28).

## Every entry of the base list

`raw_controls.txt` at 6e8de0a, entry by entry. "Fonts and colours" are `FontId` and `Color32::from_rgb` calls, mostly for painted text; a text box's `FontId` counts there, not as a control.

| File | Base list | Moved to `ui_kit` | Controls left | Fonts and colours left |
|---|---|---|---|---|
| `app.rs` | 7 | 0 | 4 | 3 |
| `app/drag.rs` | 1 | 0 | 0 | 1 |
| `app/file_browser.rs` | 2 | 0 | 2 | 0 |
| `app/git_diff.rs` | 7 | 0 | 1 | 6 |
| `app/markdown.rs` | 4 | 0 | 0 | 4 |
| `app/os_drop.rs` | 2 | 0 | 0 | 2 |
| `app/state.rs` | 1 | 0 | 0 | 1 |
| `app/term_context_menu.rs` | 1 | 0 | 1 | 0 |
| `app/term_ime.rs` | 1 | 0 | 0 | 1 |
| `app/testkit/gestures.rs` | 2 | 0 | 0 | 2 |
| `app/testkit/input.rs` | 6 | 0 | 0 | 6 |
| `app/testkit/terminal_drawing.rs` | 1 | 0 | 0 | 1 |
| `app/ui/app_files_notice.rs` | 1 | 0 | 1 | 0 |
| `app/ui/closed_sessions_picker.rs` | 10 | 0 | 3 | 7 |
| `app/ui/color_choice.rs` | 1 | 1 | 0 | 0 |
| `app/ui/command_palette.rs` | 8 | 0 | 1 | 7 |
| `app/ui/dialogs.rs` | 3 | 0 | 3 | 0 |
| `app/ui/failure_box.rs` | 3 | 0 | 2 | 1 |
| `app/ui/find_bar.rs` | 3 | 0 | 1 | 2 |
| `app/ui/git_panel.rs` | 14 | 0 | 13 | 1 |
| `app/ui/info_bar.rs` | 6 | 0 | 3 | 3 |
| `app/ui/left_panel/session_list.rs` | 28 | 0 | 17 | 11 |
| `app/ui/left_panel/workspace_section.rs` | 14 | 0 | 8 | 6 |
| `app/ui/note_text_box.rs` | 1 | 0 | 1 | 0 |
| `app/ui/notes_header.rs` | 4 | 0 | 2 | 2 |
| `app/ui/open_folders_dialog.rs` | 2 | 0 | 1 | 1 |
| `app/ui/pane_renderer.rs` | 2 | 0 | 2 | 0 |
| `app/ui/preview_header.rs` | 2 | 0 | 1 | 1 |
| `app/ui/search_bar.rs` | 2 | 0 | 1 | 1 |
| `app/ui/settings_overlay.rs` | 7 | 0 | 6 | 1 |
| `app/ui/split_divider.rs` | 1 | 0 | 1 | 0 |
| `app/ui/tab_bar.rs` | 1 | 0 | 0 | 1 |
| `app/ui/titlebar.rs` | 8 | 0 | 0 | 8 |
| `app/ui/titlebar_icons.rs` | 1 | 0 | 0 | 1 |
| `app/ui/workspace_dialogs.rs` | 1 | 0 | 1 | 0 |
| `app/ui/zoom_badge.rs` | 2 | 0 | 1 | 1 |
| `renderer/term_mesh.rs` | 1 | 0 | 0 | 1 |
| `renderer/terminal_pass.rs` | 4 | 0 | 0 | 4 |
| `syntax.rs` | 1 | 0 | 0 | 1 |
| `theme.rs` | 8 | 0 | 0 | 8 |
| `ui_kit/buttons.rs` | 7 | 7 | 0 | 0 |
| `ui_kit/containers.rs` | 1 | 0 | 1 | 0 |
| `ui_kit/dialog_enter.rs` | 1 | 1 | 0 | 0 |
| **Total** | **183** | **9** | **78** | **96** |

Task 10 added six entries in `ui_kit` itself, the egui behind the components: `button.rs` 1, `icon_button.rs` 1, `swatch.rs` 2, `text_field.rs` 1, `toggle.rs` 1.

## Floating components (Task 12)

What floats over the window or parts it, as at ef0dcce (line numbers of that commit). "Moved" rows are built by the component named.

What all of them share:

- **Layers.** Menus, submenus, popups and drop-downs are egui popups on `Order::Foreground`. `overlay()` puts the dimmed window and its dialog on `Foreground` too, the dialog a sublayer above the dimming, so a menu opened from a dialog is drawn over it. Tooltips are on `Tooltip`. The dividers are part of the panel they sit in.
- **A menu** is egui's: `window_fill` (`bg_term`), egui's popup frame, corners and margins of the app's style, entries 13 pt, hover and pressed fills of the theme's widgets, the pointing hand (`interact_cursor`). Any click inside closes it (egui 0.32+); Escape and a click outside close it. It takes no keyboard focus of its own: what had it keeps it, unless the click moved it.
- **Escape** goes to an open popup first: `overlay()` asks `Popup::is_any_open`, so a menu in a dialog closes before the dialog does.

### Context menus

| Site | Opened by | Entries | Closes, besides the above | Component |
|---|---|---|---|---|
| `split_divider.rs:144` a split's divider | right click | one, with hover text | picking it (`ui.close`) | entry moved; the divider lights while it is open and shows no hover text of its own |
| `info_bar.rs:369` unsplit ⊡ | right click | Unsplit, Unsplit All | a pick | entries moved |
| `info_bar.rs:392` close ✖ | right click | Close All Tabs in This Split | a pick | entry moved |
| `file_browser.rs:180, 265, 327` folders, files, found files | right click | Copy path, Show in Finder | a pick | entries moved |
| `closed_sessions_picker.rs:270` a closed session | right click, over the picker's overlay | Restore, Delete from history | a pick | entries moved |
| `git_panel.rs:385` a changed file | right click | up to seven, separators, one red (Delete or Revert) | a click inside | entries moved |
| `workspace_section.rs:425` a workspace card's name | right click | Focus window and Open here (a workspace another window shows), else Open workspace and Open in new window; then Edit workspace…, and Close all sessions (red) while it has one | a pick | "Close all sessions" moved; the rest Task 24 |
| `workspace_section.rs:547` "Other", while it has sessions | right click | Close all sessions | a pick | moved |
| `session_list.rs:1084` a split's header | right click | the new-tab entries, Unsplit, Unsplit All | a pick | Task 24: `MenuItem` |
| `session_list.rs:1501`, `tab_bar.rs:322` a tab (`pane_menu`) | right click | Rename (a terminal), Duplicate, Copy path and Show in Finder (a tab with a folder), Labels ▸, Close (red) | a pick; the Labels submenu stays open on a tick | Task 24: `MenuItem`, plus a label's colour |

egui's `Response::context_menu` is already one call and nothing is added to it, so there is no `context_menu()` of ours.

### Button menus and popups

| Site | Look | Opened and closed by | Focus, keys | Component |
|---|---|---|---|---|
| `session_list.rs:375` "+ New", `:424` "more" | `menu_button`, 13 pt, hover text | a click on the button toggles; a pick, a click outside, Escape close | egui's | Task 24: entries `MenuItem` |
| `sort_menu.rs:23` ⇅ (both lists) | `menu_button`, radio entries | as above | egui's | entries stay `ui_kit::radio` |
| `session_list.rs:1725` Labels ▸ | `SubMenuButton`, at least 160 wide | hover or click opens beside; stays open on a tick (`CloseOnClickOutside`); "+ New label…" closes all | egui's | Task 24 |
| `notes_header.rs:265` notes file ⚙ | `Popup::menu` under the button: radios, items with hover text | click toggles; a pick, outside, Escape close | egui's | entries moved: `MenuItem`; the two choices stay `radio` |
| `session_list.rs:594, 676` filter drop-downs | `popup_below` under a painted 22-high box, `selectable_label`s | a click on the box toggles; any click inside or outside closes | egui's | `popup_below` moved to `popup.rs`; entries Task 24 |
| `app.rs:1537` Markdown files | `popup_below` under the tab, 200 wide at least, scrolls past half the window (120 at least) | a click on the tab toggles; `CloseOnClickOutside`, so it stays open on a pick and on a × | egui's | `popup_below`, entries `MenuItem` (`features/right_panel/markdown_tab.rs`) |
| `term_context_menu.rs:84` terminal menu | `popup_below` under a 160 × 1 line at the pointer, so at least 160 wide (the menu's own floor is 140), entries 22 high | right click on a terminal opens (`Popup::open_id`); a pick, outside, Escape close | the terminal's key loop stands down while any popup is open | entries moved |
| `settings_overlay.rs:461, 498` | `ComboBox` (`drop_down()`), inside the Settings dialog | a click toggles; a pick or outside closes | egui's | entries moved: `MenuItem::checked` |

### Dialogs

Every one drew: `overlay()` centred, a click outside and Escape close it; frame `bg_term`, `R_LG` (8), 1 px `surface2`, shadow (0, 2) blur 12 spread 4 `shadow_md`, margin 16; no wider or higher than the window leaves; the title 14 pt strong `text` with 8 under it; the footer 8 under the body, buttons in a row. Settings and the shortcut sheet have instead a title row with a × (24 square, `R_MD`, 14 pt, `fg_muted`, hand) and a 1 px `border_subtle` line. All are built by `Dialog` now; the buttons are Task 10's. What had the keyboard gives it up when one opens (`overlay()`), and a text box gets it back once all are closed (`keyboard_return`).

| Site | Width × max height | Keyboard on opening | Enter | Buttons | Component |
|---|---|---|---|---|---|
| `dialogs.rs:839` close all | at least 340 × 120 | none | confirms | Close All (red), Cancel | moved: `ConfirmDialog`, `Loses` |
| `dialogs.rs:978` quit | at least 380 × 200 | none | confirms | Quit (red), Cancel | moved: `ConfirmDialog`, `Loses` |
| `dialogs.rs:1218` revert | at least 380 × 140 | none | nothing | Yes (red), No; "This cannot be undone." 11 pt `error` | moved: `ConfirmDialog`, `ForGood` |
| `dialogs.rs:1270` delete file | at least 380 × 140 | none | nothing | Delete (red), Cancel; the same line | moved: `ConfirmDialog`, `ForGood` |
| `dialogs.rs:904` unsaved tab | at least 380 × 160 | none | saves a file, nothing for an untitled one | Save, Don't Save, Cancel | moved: `Dialog` (three answers) |
| `dialogs.rs:1085` commit | 40 %, 340–480 × 200 | the message box | a new line in the box; ⌘Enter commits | Commit, Cancel | moved: `Dialog` |
| `dialogs.rs:1161` push | at least 340 × 180 | none | pushes | Push or Force Push, Cancel | moved: `Dialog` (a checkbox) |
| `replace_file_dialog.rs:84` | exactly 420 × 200 | none | nothing | Replace File, Use File's Version, Cancel | moved: `Dialog`, `Exactly` |
| `new_label_dialog.rs:67` | exactly 340 × 240 | the name | creates, if named | Create, Cancel | moved: `Dialog`, `Exactly` |
| `workspace_dialogs.rs:165, 217` | 40 %, 300–480 × 280 | the name | saves, if it can; nothing while Delete is being asked about | Save, Cancel; Workspace Settings also Delete, which asks in place ("Are you sure? This cannot be undone.", Delete Workspace, Cancel) | moved: `Dialog` |
| `open_folders_dialog.rs:252` | 45 %, 360–560 × 560 | the first name | opens, if it can | Open, Cancel | moved: `Dialog` |
| `settings_overlay.rs:48` | 38 %, 320–520 × 85 % of the window (300–520) | none | nothing | × | moved: `Dialog::closable` |
| `settings_overlay.rs:643` shortcuts | 55 %, 400–680 × 72 % (300–560) | none | nothing | × | moved: `Dialog::closable` |
| `dialogs.rs:112` switcher, `command_palette.rs:44`, `closed_sessions_picker.rs:51` | their own frames on `overlay()`, centred or from the top | the palette and the closed sessions their search box, kept while on top; the switcher none until `/` | picks the row (the switcher also by number and letter) | | stay on `overlay()`: Task 25 |

### Search boxes

| Site | Look | Keys | Component |
|---|---|---|---|
| `workspace_section.rs:94`, `session_list.rs:268` (filters) | the painted 22-high box of the table above; magnifier 11 pt `fg_muted` | Escape empties it and gives the keyboard up; typing filters at once | moved: `SearchField` |
| `session_list.rs:286` search in all sessions | the same | Escape ends the search; Enter opens the picked result | moved: `SearchField` |
| `app.rs:1658` search files | the same | Escape empties it and cancels the search | moved: `SearchField` |
| `command_palette.rs:76`, `closed_sessions_picker.rs:71`, `dialogs.rs:246` | egui's framed box; 13 pt monospace, 13 pt `text`, body | keeps the keyboard while its overlay is on top | closed sessions moved: `FramedSearch`. The others, with their own fonts: Task 25 |
| `find_bar.rs:116` | egui's frame, 13 pt monospace, a fixed rectangle | its own | Task 25 |

None is ever disabled; all show the text cursor.

### Dividers

| Site | Look | Input | Component |
|---|---|---|---|
| `split_divider.rs:61` between two splits | a line the whole way, 1 px `border_subtle`, fading to `border_focus` while hovered, dragged or its menu open; 1.5 px while dragged; three dots 4.5 apart, radius 1.5, `overlay0` to `fg_secondary` | click and drag; resize cursor; right-click menu; hover text at the pointer | moved: `Divider`, which says where the line is to go |
| `left_panel/mod.rs:183` sessions / workspaces | 8 high, a level line over 60 % of the width, the same colours | drag; `ResizeVertical` | moved: `PanelDivider` |
| `app.rs:1775` right panel / notes | the same | drag, past the bottom collapses the notes | moved: `PanelDivider` |
| `side_panel.rs:26` the side panels' edges | egui's panel resize | drag | stays egui's |
| `titlebar.rs:519`, `terminal_pass.rs:532` | not dividers: the title bar's drag area and the scrollbar | | |
