use std::ops::Range;
use std::sync::Arc;

use alacritty_terminal::grid::Dimensions;
use parking_lot::RwLock;

use crate::terminal::cell_text::marks;
use crate::terminal::written_lines::{visit_line, CellRun, TextCells};
use crate::terminal::Session;

/// Where `query` stands in `text`, in bytes; matches may overlap. The next one
/// is looked for a character further on, which may be several bytes.
fn occurrences<'a>(text: &'a str, query: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    let step = query.chars().next().map_or(1, char::len_utf8);
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = from + text.get(from..)?.find(query)?;
        from = start + step;
        Some(start..start + query.len())
    })
}

/// `text` in the form a search that ignores case compares: letter by letter,
/// so a line and a query fold the same way wherever a letter stands.
fn folded(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// A line folded for searching, which remembers the column (or terminal cell)
/// each character came from: folding can make one character several (`İ`).
#[derive(Default)]
struct FoldedLine(TextCells);

impl FoldedLine {
    fn push(&mut self, c: char, column: usize) {
        for folded in c.to_lowercase() {
            self.0.push(folded, column);
        }
    }

    fn of(line: &str) -> Self {
        let mut folded_line = Self::default();
        for (column, c) in line.chars().enumerate() {
            folded_line.push(c, column);
        }
        folded_line
    }

    /// The columns each match of `query` (folded) covers, the last one
    /// excluded.
    fn matches<'a>(&'a self, query: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        occurrences(self.0.text(), query).filter_map(|found| self.0.cells_of(found))
    }
}

pub struct SearchState {
    pub query: String,
    pub matches: Vec<CellRun>,
    pub current_index: Option<usize>,
    pub active: bool,
    /// The terminal `matches` were found in (`keep_up_with`).
    searched: Option<u32>,
}

/// The match gone to among `count` found anew: the place `index` had, kept
/// inside them.
fn place_again(index: Option<usize>, count: usize) -> Option<usize> {
    count
        .checked_sub(1)
        .map(|last| index.unwrap_or(0).min(last))
}

impl SearchState {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            matches: Vec::new(),
            current_index: None,
            active: false,
            searched: None,
        }
    }

    /// Searches again when the terminal in front is another one than last
    /// time: the same place in the matches. The view is the caller's to move,
    /// so it stays where it is.
    pub fn keep_up_with(&mut self, terminal: u32, session: &Arc<RwLock<Session>>) {
        if self.searched.replace(terminal) == Some(terminal) {
            return;
        }
        let index = self.current_index;
        self.search(session);
        self.current_index = place_again(index, self.matches.len());
    }

    pub fn search(&mut self, session: &Arc<RwLock<Session>>) {
        self.matches.clear();
        self.current_index = None;
        if self.query.is_empty() {
            return;
        }

        let session = session.read();
        let term = &session.term;
        let grid = term.grid();
        let cols = term.columns();
        let end = term.screen_lines() as i32;
        let query = folded(&self.query);

        let mut next = -(grid.history_size() as i32);
        while next < end {
            let first = next;
            let mut line = FoldedLine::default();
            next = visit_line(term, first, |number, cell| {
                line.push(cell.c, number);
                for mark in marks(cell) {
                    line.push(*mark, number);
                }
            });
            line.0.end_after((next - first) as usize, cols);
            self.matches
                .extend(line.matches(&query).map(|m| CellRun::new(first, m, cols)));
        }

        if !self.matches.is_empty() {
            self.current_index = Some(0);
        }
    }

    pub fn next_match(&mut self) {
        if let Some(idx) = self.current_index {
            if !self.matches.is_empty() {
                self.current_index = Some((idx + 1) % self.matches.len());
            }
        }
    }

    pub fn prev_match(&mut self) {
        if let Some(idx) = self.current_index {
            if !self.matches.is_empty() {
                self.current_index = Some(if idx == 0 {
                    self.matches.len() - 1
                } else {
                    idx - 1
                });
            }
        }
    }

    pub fn current_match(&self) -> Option<&CellRun> {
        self.current_index.and_then(|i| self.matches.get(i))
    }
}

// ── Plain-text search (for file editors, notes, diffs) ─────────────────

#[derive(Clone, Copy)]
pub struct TextSearchMatch {
    pub line: usize,
    pub col_start: usize,
    pub col_end: usize,
}

pub struct TextSearchState {
    pub query: String,
    pub matches: Vec<TextSearchMatch>,
    pub current_index: Option<usize>,
    pub active: bool,
    /// The current match was just gone to and is still to be brought into
    /// view; once it has been, the view is the user's to scroll.
    to_reveal: bool,
    /// What `matches` were found in (`keep_up_with`).
    searched: Option<SearchedText>,
}

/// The text find's matches were found in: a tab's, as it then was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchedText {
    pub pane: u32,
    /// Goes up whenever that tab's text changes.
    pub revision: u64,
}

impl TextSearchState {
    pub fn new() -> Self {
        Self {
            query: String::new(),
            matches: Vec::new(),
            current_index: None,
            active: false,
            to_reveal: false,
            searched: None,
        }
    }

    /// Searches again when the text shown is another one than last time: the
    /// same place in the matches, and the view stays where it is.
    pub fn keep_up_with(&mut self, shown: SearchedText, content: &str) {
        if self.searched.replace(shown) == Some(shown) {
            return;
        }
        let (index, to_reveal) = (self.current_index, self.to_reveal);
        self.search(content);
        self.current_index = place_again(index, self.matches.len());
        self.to_reveal = to_reveal && !self.matches.is_empty();
    }

    pub fn search(&mut self, content: &str) {
        self.matches.clear();
        self.current_index = None;
        if self.query.is_empty() {
            return;
        }

        let query = folded(&self.query);

        for (line_idx, line) in content.lines().enumerate() {
            self.matches
                .extend(
                    FoldedLine::of(line)
                        .matches(&query)
                        .map(|found| TextSearchMatch {
                            line: line_idx,
                            col_start: found.start,
                            col_end: found.end,
                        }),
                );
        }

        if !self.matches.is_empty() {
            self.current_index = Some(0);
        }
        self.to_reveal = !self.matches.is_empty();
    }

    pub fn next_match(&mut self) {
        if let Some(idx) = self.current_index {
            if !self.matches.is_empty() {
                self.current_index = Some((idx + 1) % self.matches.len());
                self.to_reveal = true;
            }
        }
    }

    pub fn prev_match(&mut self) {
        if let Some(idx) = self.current_index {
            if !self.matches.is_empty() {
                self.current_index = Some(if idx == 0 {
                    self.matches.len() - 1
                } else {
                    idx - 1
                });
                self.to_reveal = true;
            }
        }
    }

    pub fn current_match(&self) -> Option<&TextSearchMatch> {
        self.current_index.and_then(|i| self.matches.get(i))
    }

    pub fn is_waiting_to_reveal(&self) -> bool {
        self.to_reveal
    }

    /// The match to bring into view, once.
    pub fn take_reveal(&mut self) -> Option<TextSearchMatch> {
        let waiting = std::mem::take(&mut self.to_reveal);
        self.current_match().filter(|_| waiting).copied()
    }

    pub fn clear(&mut self) {
        self.to_reveal = false;
        self.query.clear();
        self.matches.clear();
        self.current_index = None;
        self.active = false;
    }
}

#[cfg(test)]
mod text_search_tests {
    use super::*;

    #[test]
    fn empty_query_no_matches() {
        let mut s = TextSearchState::new();
        s.search("hello world");
        assert!(s.matches.is_empty());
        assert_eq!(s.current_index, None);
    }

    #[test]
    fn simple_match() {
        let mut s = TextSearchState::new();
        s.query = "hello".to_string();
        s.search("hello world");
        assert_eq!(s.matches.len(), 1);
        assert_eq!(s.matches[0].line, 0);
        assert_eq!(s.matches[0].col_start, 0);
        assert_eq!(s.matches[0].col_end, 5);
        assert_eq!(s.current_index, Some(0));
    }

    #[test]
    fn case_insensitive() {
        let mut s = TextSearchState::new();
        s.query = "HELLO".to_string();
        s.search("Hello World\nhello again");
        assert_eq!(s.matches.len(), 2);
        assert_eq!(s.matches[0].line, 0);
        assert_eq!(s.matches[1].line, 1);
    }

    #[test]
    fn multiple_matches_per_line() {
        let mut s = TextSearchState::new();
        s.query = "ab".to_string();
        s.search("ab cd ab ef ab");
        assert_eq!(s.matches.len(), 3);
        assert_eq!(s.matches[0].col_start, 0);
        assert_eq!(s.matches[1].col_start, 6);
        assert_eq!(s.matches[2].col_start, 12);
    }

    #[test]
    fn multi_line_content() {
        let mut s = TextSearchState::new();
        s.query = "fn".to_string();
        s.search("fn main() {\n    fn helper() {\n    }\n}");
        assert_eq!(s.matches.len(), 2);
        assert_eq!(s.matches[0].line, 0);
        assert_eq!(s.matches[1].line, 1);
    }

    #[test]
    fn no_match_returns_empty() {
        let mut s = TextSearchState::new();
        s.query = "xyz".to_string();
        s.search("hello world");
        assert!(s.matches.is_empty());
        assert_eq!(s.current_index, None);
    }

    #[test]
    fn next_wraps_around() {
        let mut s = TextSearchState::new();
        s.query = "a".to_string();
        s.search("a b a");
        assert_eq!(s.current_index, Some(0));
        s.next_match();
        assert_eq!(s.current_index, Some(1));
        s.next_match();
        assert_eq!(s.current_index, Some(0));
    }

    #[test]
    fn prev_wraps_around() {
        let mut s = TextSearchState::new();
        s.query = "a".to_string();
        s.search("a b a");
        assert_eq!(s.current_index, Some(0));
        s.prev_match();
        assert_eq!(s.current_index, Some(1));
        s.prev_match();
        assert_eq!(s.current_index, Some(0));
    }

    #[test]
    fn clear_resets_all() {
        let mut s = TextSearchState::new();
        s.query = "test".to_string();
        s.active = true;
        s.search("test data");
        assert!(!s.matches.is_empty());
        s.clear();
        assert!(s.query.is_empty());
        assert!(s.matches.is_empty());
        assert_eq!(s.current_index, None);
        assert!(!s.active);
    }

    #[test]
    fn current_match_returns_correct() {
        let mut s = TextSearchState::new();
        s.query = "x".to_string();
        s.search("x y\nz x");
        assert_eq!(s.current_match().unwrap().line, 0);
        s.next_match();
        assert_eq!(s.current_match().unwrap().line, 1);
    }

    #[test]
    fn empty_content() {
        let mut s = TextSearchState::new();
        s.query = "test".to_string();
        s.search("");
        assert!(s.matches.is_empty());
    }

    const WIDE: &str = "\u{65e5}\u{672c} \u{e9}t\u{e9} \u{65e5}\u{672c}";

    #[test]
    fn a_match_that_begins_with_a_character_of_several_bytes() {
        let mut s = TextSearchState::new();
        for (query, starts) in [
            ("\u{65e5}", vec![0, 7]),
            ("\u{672c}", vec![1, 8]),
            ("\u{c9}", vec![3, 5]),
        ] {
            s.query = query.to_string();
            s.search(WIDE);
            let found: Vec<usize> = s.matches.iter().map(|m| m.col_start).collect();
            assert_eq!(found, starts, "{query}");
        }
    }

    #[test]
    fn matches_may_overlap() {
        let mut s = TextSearchState::new();
        s.query = "\u{65e5}\u{65e5}".to_string();
        s.search("\u{65e5}\u{65e5}\u{65e5}");
        assert_eq!(s.matches.len(), 2);
    }

    /// `İ` folds to two characters, which used to move every match after it.
    #[test]
    fn a_letter_that_folds_to_two_does_not_move_the_matches() {
        let mut s = TextSearchState::new();
        s.query = "foo".to_string();
        s.search("İİ Foo");
        assert_eq!((s.matches[0].col_start, s.matches[0].col_end), (3, 6));
    }

    #[test]
    fn a_letter_folds_the_same_in_the_query_and_the_text() {
        let mut s = TextSearchState::new();
        s.query = "ΟΔΟΣ".to_string();
        s.search("οδοσ ΟΔΟΣ");
        assert_eq!(s.matches.len(), 2);
    }

    #[test]
    fn a_letter_with_an_accent_of_its_own_is_found_and_covered() {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut session = Session::new_for_test(1, 20, 2);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, "cafe\u{301} x".as_bytes());
        let session = Arc::new(RwLock::new(session));
        for (query, covered) in [("e", (3, 4)), ("cafe\u{301}", (0, 4)), ("x", (5, 6))] {
            let mut s = SearchState::new();
            s.query = query.to_string();
            s.search(&session);
            let found = &s.matches[0];
            assert_eq!((found.start_col, found.end_col), covered, "{query}");
        }
    }

    /// The bug: after a tab switch the marks were still where the other
    /// terminal's matches are.
    #[test]
    fn another_terminal_in_front_is_searched_again() {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let terminal = |id: u32, text: &str| {
            let mut session = Session::new_for_test(id, 20, 4);
            let mut parser: Processor<StdSyncHandler> = Processor::new();
            parser.advance(&mut session.term, text.as_bytes());
            Arc::new(RwLock::new(session))
        };
        let (first, second) = (terminal(1, "xx xx xx"), terminal(2, "a xx xx"));
        let third = terminal(3, "nothing");
        let mut search = SearchState::new();
        search.query = "xx".to_string();
        search.keep_up_with(1, &first);
        search.next_match();
        search.next_match();
        search.keep_up_with(1, &first);
        assert_eq!((search.matches.len(), search.current_index), (3, Some(2)));

        search.keep_up_with(2, &second);
        let starts: Vec<usize> = search.matches.iter().map(|m| m.start_col).collect();
        assert_eq!((starts, search.current_index), (vec![2, 5], Some(1)));

        search.keep_up_with(3, &third);
        assert_eq!((search.matches.len(), search.current_index), (0, None));
    }

    /// The bug: a word that the terminal's edge breaks was not found.
    #[test]
    fn a_match_that_wraps_in_a_terminal() {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut session = Session::new_for_test(1, 10, 4);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        parser.advance(&mut session.term, b"one\r\nwith a needle in it");
        let mut s = SearchState::new();
        s.query = "needle".to_string();
        s.search(&Arc::new(RwLock::new(session)));
        let rows: Vec<_> = s.matches.iter().flat_map(|m| m.rows(10)).collect();
        assert_eq!(rows, [(1, 7..10), (2, 0..3)]);
    }

    #[test]
    fn a_wide_match_in_a_terminal() {
        use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
        let mut session = Session::new_for_test(1, 40, 4);
        let mut parser: Processor<StdSyncHandler> = Processor::new();
        parser.advance(&mut session.term, WIDE.as_bytes());
        let mut s = SearchState::new();
        s.query = "\u{65e5}".to_string();
        s.search(&Arc::new(RwLock::new(session)));
        let found: Vec<_> = s.matches.iter().map(|m| (m.start_col, m.end_col)).collect();
        assert_eq!(found, [(0, 2), (9, 11)]);
    }
}
