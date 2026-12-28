//! Find in a file, a note and a diff: the match gone to is on screen, about
//! in the middle. Real frames of the panes, read back from what they paint.

use std::path::PathBuf;

use super::*;
use crate::app::diff_parser::{new_file_hunks, DiffViewMode};
use crate::app::feedback::FlashManager;
use crate::app::git_file_diff::FileDiff;
use crate::app::pane::{FileDiffState, FileEditorState, NoteEditorState, PaneContent, PaneEntry};
use crate::app::ui::notes_header::NotesHeaderInfo;
use crate::egui_test_frames::run_ui;
use crate::notes::NoteStatus;
use crate::search::TextSearchState;

const PANE: u32 = 1;
const SCREEN: egui::Vec2 = egui::vec2(600.0, 400.0);
/// What is searched for; the find box shows it, the text has more after it.
const QUERY: &str = "needle";
const NEAR: &str = "needle near";
const FAR: &str = "needle far";
/// Lines before the first match, between the two and after the second.
const GAP: usize = 80;
/// Frames enough for egui's scroll animation to arrive.
const SETTLE_FRAMES: usize = 30;
const FRAME_SECS: f64 = 0.05;
/// How far from the middle of the screen still counts as about there.
const ABOUT_THE_MIDDLE: f32 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    File,
    Note,
    Inline,
    SideBySide,
}

const ALL: [Kind; 4] = [Kind::File, Kind::Note, Kind::Inline, Kind::SideBySide];

fn text(filler: &str) -> String {
    let gap = format!("{filler}\n").repeat(GAP);
    format!("{gap}{NEAR}\n{gap}{FAR}\n{gap}")
}

struct Pane {
    ctx: egui::Context,
    kind: Kind,
    text: String,
    search: TextSearchState,
    zoom: PaneZoom,
    time: f64,
    /// A file's name, and whether its Markdown preview is asked for.
    file_name: &'static str,
    show_preview: bool,
    /// The tab shown, and how often its text has changed.
    id: u32,
    revision: u64,
    screen: egui::Vec2,
    /// Whether the keyboard is in another split.
    in_other_split: bool,
}

impl Pane {
    fn new(kind: Kind, text: String) -> Self {
        let mut search = TextSearchState::new();
        search.active = true;
        let mut pane = Self {
            ctx: egui::Context::default(),
            kind,
            text,
            search,
            zoom: PaneZoom::default(),
            time: 0.0,
            file_name: "notes.txt",
            show_preview: false,
            id: PANE,
            revision: 0,
            screen: SCREEN,
            in_other_split: false,
        };
        pane.settle();
        pane
    }

    fn find(&mut self) {
        self.search.query = QUERY.to_owned();
        self.search.search(&self.text);
        self.settle();
    }

    fn change_text(&mut self, text: String) {
        self.text = text;
        self.revision += 1;
    }

    fn settle(&mut self) -> egui::FullOutput {
        for _ in 1..SETTLE_FRAMES {
            self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.time += FRAME_SECS;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.screen)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = self.ctx.clone();
        run_ui(&ctx, input, |ui| self.draw(ui))
    }

    #[expect(
        clippy::too_many_lines,
        reason = "a test tells one story from start to end"
    )]
    fn draw(&mut self, ui: &mut egui::Ui) {
        let mut editor_texts = EditorTexts::default();
        if self.kind == Kind::Note {
            editor_texts.get_or_load(self.id, || Some(self.text.as_str()));
        }
        let mut notes = NoteStore::empty();
        // A note pane that previews has the tab its preview reads from, and
        // the header its toggle is in.
        let (mut panes, mut note_header) = (vec![], None);
        if self.kind == Kind::Note && self.show_preview {
            notes.set(None, self.text.clone());
            panes.push(PaneEntry {
                id: self.id,
                content: PaneContent::NoteEditor(NoteEditorState {
                    workspace_id: None,
                    show_preview: true,
                }),
                manual_width: None,
                last_size: (80, 24),
                labels: vec![],
                last_active_at: 0,
                workspace_id: None,
            });
            note_header = Some(NotesHeaderInfo {
                key: None,
                title: "Notes".to_owned(),
                link: None,
                file: None,
                status: NoteStatus::Synced,
            });
        }
        let flash = FlashManager::new();
        let not_started = NotStartedTabs::default();
        let preview_tips = super::super::preview_header::PreviewTips::new(str::to_owned);
        let (mut geo, mut drawn, mut term_id, mut clicked) = (None, vec![], None, None);
        let (mut saves, mut toggles, mut rects, mut splits) = (vec![], vec![], vec![], vec![]);
        let (mut actions, mut modes, mut hunks, mut firsts) = (vec![], vec![], vec![], vec![]);
        let (mut restores, mut dragging, mut conflicts) = (vec![], false, vec![]);
        let (mut links, mut zooms) = (vec![], vec![]);
        let mut rctx = RenderCtx {
            sessions: &[],
            panes: &panes,
            editor_texts: &mut editor_texts,
            notes: &notes,
            cursor_alpha: 1.0,
            focused_pane_id: Some(if self.in_other_split {
                self.id + 1
            } else {
                self.id
            }),
            active_term_geo: &mut geo,
            drawn_terminals: &mut drawn,
            active_term_ui_id: &mut term_id,
            clicked_pane_id: &mut clicked,
            editor_saves: &mut saves,
            editor_preview_toggles: &mut toggles,
            pane_rects_snap: &mut rects,
            split_edits: &mut splits,
            pane_context_actions: &mut actions,
            term_selection: &None,
            term_selection_sid: None,
            modal_open: false,
            font_size: 14.0,
            cursor_style: CursorStyle::Block,
            has_splits: false,
            flash: &flash,
            text_search: &mut self.search,
            diff_mode_changes: &mut modes,
            diff_hunk_navigations: &mut hunks,
            diff_clear_scroll_to_first: &mut firsts,
            scrollbar_clear_restore: &mut restores,
            scrollbar_dragging: &mut dragging,
            conflict_view_toggles: &mut conflicts,
            note_header,
            note_link_actions: &mut links,
            preview_tips,
            pane_zoom: &self.zoom,
            zoom_requests: &mut zooms,
            not_started: &not_started,
        };
        match self.kind {
            Kind::File => {
                let mut file = FileEditorState::untitled(PathBuf::from(self.file_name), None);
                file.content = self.text.clone();
                file.show_preview = self.show_preview;
                file.revision = self.revision;
                render_file_editor_leaf(ui, &file, self.id, &mut rctx);
            }
            Kind::Note => render_note_editor_leaf(ui, self.id, None, self.show_preview, &mut rctx),
            Kind::Inline | Kind::SideBySide => {
                let mode = match self.kind {
                    Kind::Inline => DiffViewMode::Inline,
                    _ => DiffViewMode::SideBySide,
                };
                let mut diff = FileDiffState::loading(PathBuf::from("notes.txt"), mode, None);
                // Lines gone from the file push the new ones down.
                let removed = "gone\n".repeat(GAP / 2);
                diff.diff = Some(FileDiff {
                    old_content: removed,
                    new_content: self.text.clone(),
                    hunks: new_file_hunks(&self.text),
                    old_highlights: None,
                    new_highlights: None,
                    highlight_theme: theme::active().id,
                    notice: None,
                    fingerprint: self.revision,
                });
                render_file_diff_leaf(ui, &diff, self.id, &mut rctx);
            }
        }
    }

    /// Where `marker` is painted, if it can be seen there.
    fn seen(&mut self, marker: &str) -> Option<egui::Pos2> {
        let output = self.frame(Vec::new());
        output.shapes.iter().find_map(|clipped| {
            let egui::Shape::Text(shape) = &clipped.shape else {
                return None;
            };
            shape.galley.rows.iter().find_map(|row| {
                let text = row.text();
                let column = text[..text.find(marker)?].chars().count();
                let x = shape.pos.x + row.pos.x + row.glyphs[column].pos.x;
                let at = egui::pos2(x, shape.pos.y + row.pos.y + row.size.y / 2.0);
                clipped.clip_rect.contains(at).then_some(at)
            })
        })
    }

    fn seen_at(&mut self, marker: &str) -> Option<f32> {
        self.seen(marker).map(|at| at.y)
    }

    fn assert_in_the_middle(&mut self, marker: &str) {
        let kind = self.kind;
        let y = self
            .seen_at(marker)
            .unwrap_or_else(|| panic!("{kind:?}: {marker:?} is not on screen"));
        let off = (y - SCREEN.y / 2.0).abs();
        assert!(off < ABOUT_THE_MIDDLE, "{kind:?}: {marker:?} at {y}");
    }

    fn wheel(&mut self, down: f32) {
        self.frame(vec![
            egui::Event::PointerMoved((SCREEN / 2.0).to_pos2()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -down),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        self.settle();
    }

    fn next(&mut self) {
        self.search.next_match();
        self.settle();
    }

    fn previous(&mut self) {
        self.search.prev_match();
        self.settle();
    }
}

#[test]
fn the_first_the_next_and_the_previous_match_are_shown() {
    for kind in ALL {
        let mut pane = Pane::new(kind, text("hay"));
        pane.find();
        pane.assert_in_the_middle(NEAR);
        pane.next();
        pane.assert_in_the_middle(FAR);
        pane.previous();
        pane.assert_in_the_middle(NEAR);
    }
}

#[test]
fn a_zoomed_pane_shows_the_match() {
    for kind in ALL {
        let mut pane = Pane::new(kind, text("hay"));
        pane.zoom.apply(PANE, ZoomRequest::By(2.0));
        pane.find();
        pane.assert_in_the_middle(NEAR);
        pane.next();
        pane.assert_in_the_middle(FAR);
    }
}

/// Text boxes wrap long lines; a diff's lines don't.
#[test]
fn wrapped_lines_before_the_match_are_counted() {
    for kind in [Kind::File, Kind::Note] {
        let mut pane = Pane::new(kind, text(&"hay ".repeat(60)));
        pane.find();
        pane.assert_in_the_middle(NEAR);
        pane.next();
        pane.assert_in_the_middle(FAR);
    }
}

#[test]
fn the_view_can_be_scrolled_while_find_is_open_and_next_comes_back() {
    for kind in ALL {
        let mut pane = Pane::new(kind, text("hay"));
        pane.find();
        pane.wheel(600.0);
        assert_eq!(pane.seen_at(NEAR), None, "{kind:?}: scrolled away");
        pane.next();
        pane.assert_in_the_middle(FAR);
    }
}

/// A diff's lines scroll sideways; the current file side of two doesn't.
#[test]
fn a_match_far_along_a_line_is_scrolled_to_sideways() {
    let gap = "hay\n".repeat(GAP);
    let long = format!("{}{NEAR}", "x".repeat(300));
    for kind in [Kind::File, Kind::Note, Kind::Inline] {
        let mut pane = Pane::new(kind, format!("{gap}{long}\n{gap}"));
        pane.find();
        assert!(pane.seen(NEAR).is_some(), "{kind:?}");
    }
}

/// As a terminal's find: a match already on screen is left where it is.
#[test]
fn a_match_on_screen_does_not_move_the_view() {
    for kind in ALL {
        let mut pane = Pane::new(
            kind,
            format!(
                "{}{NEAR}\n{FAR}\n{}",
                "hay\n".repeat(GAP),
                "hay\n".repeat(GAP)
            ),
        );
        pane.find();
        let near = pane.seen_at(NEAR).expect("shown");
        pane.wheel(40.0);
        let scrolled = pane.seen_at(NEAR).expect("still shown");
        assert!(scrolled < near, "{kind:?}: scrolled");
        pane.next();
        assert_eq!(pane.seen_at(NEAR), Some(scrolled), "{kind:?}");
    }
}

/// The bug: the preview never took the reveal, and the find bar asked for
/// another frame for as long as one was waiting.
#[test]
fn finding_in_a_file_in_preview_comes_to_rest() {
    let mut pane = Pane::new(Kind::File, text("hay"));
    pane.file_name = "notes.md";
    pane.show_preview = true;
    pane.find();
    let output = pane.settle();
    let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(!delay.is_zero(), "asks for a frame at once");
    pane.assert_in_the_middle(NEAR);
}

/// The bug: egui's scroll animation was still running when Previous looked,
/// saw the match on screen and left it to be scrolled away.
#[test]
fn previous_right_after_next_shows_the_match() {
    for kind in ALL {
        let mut pane = Pane::new(kind, text("hay"));
        pane.find();
        pane.search.next_match();
        pane.frame(Vec::new());
        pane.search.prev_match();
        pane.settle();
        pane.assert_in_the_middle(NEAR);
    }
}

/// The bug: the matches were those of the text searched, whatever it had
/// become since.
#[test]
fn a_changed_text_is_searched_again_without_moving_the_view() {
    // A note's revision is the note store's, tested there.
    for kind in [Kind::File, Kind::Inline, Kind::SideBySide] {
        let mut pane = Pane::new(kind, text("hay"));
        pane.find();
        pane.search.next_match();
        pane.settle();
        let before = pane.seen_at(FAR);
        pane.change_text(format!("{}{QUERY}\n", text("hay")));
        pane.settle();
        assert_eq!(pane.search.matches.len(), 3, "{kind:?}");
        assert_eq!(pane.search.current_index, Some(1), "{kind:?}");
        assert_eq!(pane.seen_at(FAR), before, "{kind:?}");

        pane.change_text(format!("{QUERY}\n"));
        pane.settle();
        assert_eq!(pane.search.current_index, Some(0), "{kind:?}: kept inside");
    }
}

#[test]
fn another_tab_is_searched_without_moving_its_view() {
    for kind in ALL {
        let mut pane = Pane::new(kind, text("hay"));
        pane.find();
        pane.id += 1;
        pane.text = format!("{}{QUERY} end\n", "hay\n".repeat(GAP));
        pane.settle();
        assert_eq!(pane.search.matches.len(), 1, "{kind:?}");
        assert_eq!(pane.search.current_index, Some(0), "{kind:?}");
        assert_eq!(pane.seen_at("needle end"), None, "{kind:?}");
    }
}

/// Longer than the pane is wide, so it wraps.
fn long_line() -> String {
    "word ".repeat(60)
}

/// The bug: the gutter counted a wrapped line as one row, so the numbers
/// below it drifted up.
#[test]
fn a_line_number_is_beside_its_line_below_a_wrapped_one() {
    let mut pane = Pane::new(Kind::File, format!("{}\nsecond", long_line()));
    let line = pane.seen_at("second").expect("the second line");
    let number = pane.seen_at("2").expect("its number");
    assert!(
        (number - line).abs() < 1.0,
        "number at {number}, line at {line}"
    );
}

/// The bug: highlighted text kept the wrapping it had before the pane was
/// resized.
#[test]
fn highlighted_text_wraps_anew_when_the_pane_is_resized() {
    let mut pane = Pane::new(Kind::File, String::new());
    pane.file_name = "notes.rs";
    pane.text = format!("// {}", long_line());
    let rows = |pane: &mut Pane| {
        let output = pane.settle();
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.text() == pane.text => {
                    Some(shape.galley.rows.len())
                }
                _ => None,
            })
            .expect("the text")
    };
    let wide = rows(&mut pane);
    assert!(wide > 1, "wraps");
    pane.screen.x /= 2.0;
    assert!(rows(&mut pane) > wide);
}

/// The bug: a match in the first lines stayed under the find bar, which no
/// scrolling could move it out from.
#[test]
fn a_match_on_the_first_line_is_not_under_the_find_bar() {
    for kind in ALL {
        let mut pane = Pane::new(kind, format!("{NEAR}\n{}", text("hay")));
        pane.find();
        let at = pane.seen(NEAR).expect("on screen");
        let pane_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN);
        let covered_to = find_bar::covered_to(pane_rect);
        assert!(at.y > covered_to, "{kind:?}: {} under {covered_to}", at.y);
    }
}

#[test]
fn opening_and_closing_find_leaves_a_scrolled_view_where_it_is() {
    let lines: String = (0..GAP).map(|i| format!("line {i}.\n")).collect();
    for kind in ALL {
        let mut pane = Pane::new(kind, lines.clone());
        pane.search.active = false;
        pane.wheel(400.0);
        let marker = (0..GAP)
            .map(|i| format!("line {i}."))
            .find(|m| pane.seen_at(m).is_some_and(|y| y > SCREEN.y / 2.0))
            .expect("a line in view");
        let before = pane.seen_at(&marker);
        pane.search.active = true;
        pane.settle();
        assert_eq!(pane.seen_at(&marker), before, "{kind:?}: opened");
        pane.search.active = false;
        pane.settle();
        assert_eq!(pane.seen_at(&marker), before, "{kind:?}: closed");
    }
}

/// The bug: only the split with the keyboard made room for the bar, so a
/// press in another one moved its text between the two presses of a
/// double-click.
#[test]
fn a_press_in_another_split_moves_nothing_while_find_is_open() {
    for kind in ALL {
        let mut pane = Pane::new(kind, format!("{NEAR}\n{}", text("hay")));
        pane.in_other_split = true;
        pane.find();
        let before = pane.seen(NEAR).expect("on screen");
        let button = |pressed| egui::Event::PointerButton {
            pos: before,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        pane.frame(vec![egui::Event::PointerMoved(before), button(true)]);
        pane.in_other_split = false;
        pane.frame(vec![button(false)]);
        pane.settle();
        assert_eq!(pane.seen(NEAR), Some(before), "{kind:?}");
    }
}

/// The bug: finding in one split turned a preview beside it into text.
#[test]
fn a_preview_beside_the_search_stays_a_preview() {
    // Painted as typed only where the text shows.
    const MARKED: &str = "**bold**";
    for (kind, file_name) in [(Kind::File, "notes.md"), (Kind::Note, "notes.txt")] {
        let mut pane = Pane::new(kind, format!("{MARKED} line\n"));
        pane.file_name = file_name;
        pane.show_preview = true;
        pane.in_other_split = true;
        pane.find();
        assert_eq!(pane.seen(MARKED), None, "{kind:?}: text");
        assert!(pane.seen("bold").is_some(), "{kind:?}: no preview");
        pane.in_other_split = false;
        pane.settle();
        assert!(pane.seen(MARKED).is_some(), "{kind:?}: searched, no text");
    }
}
