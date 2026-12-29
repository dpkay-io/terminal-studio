//! The links in the terminals: web addresses and Markdown files, read again
//! only when a terminal shows something else.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use alacritty_terminal::grid::Dimensions;

use crate::terminal::written_lines::{first_row, CellRun, TextCells};
use crate::terminal::Session;

pub(super) const UNDERLINE_WIDTH: f32 = 1.5;
/// A Markdown file named in new output is shown in the side panel when it was
/// written this recently.
const JUST_WRITTEN_SECS: u64 = 10;
/// The most files remembered as shown by themselves already.
pub(super) const MAX_REMEMBERED_FILES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    Url(String),
    Markdown(PathBuf),
}

pub(super) struct Link {
    pub(super) run: CellRun,
    pub(super) target: Target,
}

/// What a terminal's links were read from.
#[derive(PartialEq)]
pub(super) struct View {
    generation: u64,
    scrolled_by: usize,
    rows: usize,
    pub(super) cols: usize,
    cwd: PathBuf,
}

impl View {
    /// The first row shown, and the one after the last.
    pub(super) fn lines(&self) -> std::ops::Range<i32> {
        let first = -(self.scrolled_by as i32);
        first..first + self.rows as i32
    }
}

struct Seen {
    view: View,
    text_hash: u64,
    links: Vec<Link>,
}

/// The links of each terminal, as it was last seen.
#[derive(Default)]
pub(in crate::app) struct TerminalLinks {
    by_terminal: HashMap<u32, Seen>,
    /// The Markdown files already shown by themselves.
    auto_opened: HashSet<PathBuf>,
}

impl TerminalLinks {
    /// Forgets which files were shown by themselves: one named again is shown
    /// again.
    pub(in crate::app) fn forget_opened(&mut self) {
        self.auto_opened.clear();
    }

    /// Whether `path` was shown by itself already.
    pub(super) fn was_opened(&self, path: &PathBuf) -> bool {
        self.auto_opened.contains(path)
    }

    /// Notes that `path` was shown by itself. Past `MAX_REMEMBERED_FILES`
    /// the earlier ones are forgotten.
    pub(super) fn remember_opened(&mut self, path: PathBuf) {
        if self.auto_opened.len() > MAX_REMEMBERED_FILES {
            self.auto_opened.clear();
        }
        self.auto_opened.insert(path);
    }

    /// Reads the links again if the terminal shows something else than
    /// before. Whether it does; not for one seen for the first time.
    pub(super) fn read(&mut self, sid: u32, session: &Session, rows: usize) -> bool {
        let term = &session.term;
        let view = View {
            generation: session.content_generation().load(Ordering::Acquire),
            scrolled_by: term.grid().display_offset(),
            rows: rows.min(term.screen_lines()),
            cols: term.columns(),
            cwd: session.cwd.clone(),
        };
        let seen = self.by_terminal.get_mut(&sid);
        if seen.as_ref().is_some_and(|seen| seen.view == view) {
            return false;
        }

        let shown = view.lines();
        let mut lines = Vec::with_capacity(view.rows);
        let mut next = first_row(term, shown.start);
        while next < shown.end {
            let (line, after) = TextCells::of_line(term, next);
            lines.push((next, line));
            next = after;
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (first, line) in &lines {
            (first, line.text()).hash(&mut hasher);
        }
        (view.cols, &view.cwd).hash(&mut hasher);
        let text_hash = hasher.finish();
        if let Some(seen) = seen {
            if seen.text_hash == text_hash {
                seen.view = view;
                return false;
            }
        }

        let links = lines
            .iter()
            .flat_map(|(first, line)| links_in(*first, line, &view))
            .collect();
        let seen = Seen {
            view,
            text_hash,
            links,
        };
        self.by_terminal.insert(sid, seen).is_some()
    }

    /// The lines terminal `sid` was scrolled by when its links were read.
    pub(super) fn scrolled_by(&self, sid: u32) -> Option<usize> {
        Some(self.by_terminal.get(&sid)?.view.scrolled_by)
    }

    /// Forgets the links of terminals `open` says are gone.
    pub(super) fn retain(&mut self, open: impl Fn(u32) -> bool) {
        self.by_terminal.retain(|sid, _| open(*sid));
    }

    pub(super) fn at(&self, sid: u32, line: i32, col: usize) -> Option<(&Link, &View)> {
        let seen = self.by_terminal.get(&sid)?;
        let link = seen
            .links
            .iter()
            .find(|link| link.run.contains(line, col, seen.view.cols))?;
        Some((link, &seen.view))
    }

    pub(super) fn markdown_files(&self, sid: u32) -> impl Iterator<Item = &PathBuf> {
        let links = self.by_terminal.get(&sid).map(|seen| seen.links.iter());
        links
            .into_iter()
            .flatten()
            .filter_map(|link| match &link.target {
                Target::Markdown(path) => Some(path),
                Target::Url(_) => None,
            })
    }
}

fn links_in(first: i32, line: &TextCells, view: &View) -> Vec<Link> {
    let urls = crate::url_detector::detect_urls(line.text())
        .into_iter()
        .map(|(bytes, url)| (bytes, Target::Url(url)));
    let files = crate::md_detector::detect_md_paths(line.text(), &view.cwd)
        .into_iter()
        .map(|(bytes, path)| (bytes, Target::Markdown(path)));
    urls.chain(files)
        .filter_map(|(bytes, target)| {
            let cells = line.cells_of(bytes)?;
            Some(Link {
                run: CellRun::new(first, cells, view.cols),
                target,
            })
        })
        .collect()
}

pub(super) fn was_just_written(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|written| written.elapsed().ok())
        .is_some_and(|age| age.as_secs() < JUST_WRITTEN_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::grid::Scroll;
    use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};

    const COLS: u16 = 20;
    const ROWS: u16 = 4;

    #[test]
    fn a_file_shown_is_remembered_until_there_are_too_many() {
        let mut links = TerminalLinks::default();
        let file = |n: usize| PathBuf::from(format!("{n}.md"));
        for n in 0..=MAX_REMEMBERED_FILES {
            links.remember_opened(file(n));
        }
        assert!(links.was_opened(&file(0)));
        links.remember_opened(file(MAX_REMEMBERED_FILES + 1));
        assert!(!links.was_opened(&file(0)));
        assert!(links.was_opened(&file(MAX_REMEMBERED_FILES + 1)));
        links.forget_opened();
        assert!(!links.was_opened(&file(MAX_REMEMBERED_FILES + 1)));
    }

    fn write(session: &mut Session, text: &str) {
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        processor.advance(&mut session.term, text.as_bytes());
        session.mark_content_changed();
    }

    fn showing(text: &str) -> Session {
        let mut session = Session::new_for_test(1, COLS, ROWS);
        write(&mut session, text);
        session
    }

    fn url_at(links: &TerminalLinks, sid: u32, line: i32, col: usize) -> Option<&str> {
        links
            .at(sid, line, col)
            .map(|(link, _)| match &link.target {
                Target::Url(url) => url.as_str(),
                Target::Markdown(path) => panic!("{path:?}"),
            })
    }

    /// The bug: only the part in the first row was a link, and opened.
    #[test]
    fn a_link_that_wraps_is_whole_in_every_row() {
        let session = showing("see https://example.com/a/long/path ok");
        let mut links = TerminalLinks::default();
        links.read(1, &session, ROWS.into());
        let whole = Some("https://example.com/a/long/path");
        assert_eq!(url_at(&links, 1, 0, 3), None);
        assert_eq!(url_at(&links, 1, 0, 4), whole);
        assert_eq!(url_at(&links, 1, 1, 0), whole);
        assert_eq!(url_at(&links, 1, 1, 14), whole);
        assert_eq!(url_at(&links, 1, 1, 15), None);
    }

    #[test]
    fn a_link_that_begins_above_the_view_is_whole() {
        let mut session = showing("https://example.com/a/long/path\r\n1\r\n2\r\n3");
        let mut links = TerminalLinks::default();
        links.read(1, &session, ROWS.into());
        let whole = Some("https://example.com/a/long/path");
        assert_eq!(url_at(&links, 1, 0, 2), whole);
        session.term.scroll_display(Scroll::Delta(1));
        assert!(links.read(1, &session, ROWS.into()));
        assert_eq!(url_at(&links, 1, -1, 2), whole);
    }

    /// The bug: each wide character before a link moved it a column left.
    #[test]
    fn wide_characters_before_a_link_take_two_columns() {
        let session = showing("日本 http://a.b/c");
        let mut links = TerminalLinks::default();
        links.read(1, &session, ROWS.into());
        assert_eq!(url_at(&links, 1, 0, 4), None);
        assert_eq!(url_at(&links, 1, 0, 5), Some("http://a.b/c"));
        assert_eq!(url_at(&links, 1, 0, 16), Some("http://a.b/c"));
        assert_eq!(url_at(&links, 1, 0, 17), None);
    }

    /// The bug: back in a terminal that shows the same as before, the links
    /// were those of the one left.
    #[test]
    fn each_terminal_has_its_own_links() {
        let (one, two) = (showing("http://one.a"), showing("http://two.b"));
        let mut links = TerminalLinks::default();
        assert!(!links.read(1, &one, ROWS.into()), "seen for the first time");
        assert!(!links.read(2, &two, ROWS.into()));
        assert!(!links.read(1, &one, ROWS.into()), "nothing new");
        assert_eq!(url_at(&links, 1, 0, 0), Some("http://one.a"));
        assert_eq!(url_at(&links, 2, 0, 0), Some("http://two.b"));
    }

    #[test]
    fn only_other_text_is_new() {
        let mut session = showing("$ ");
        let mut links = TerminalLinks::default();
        links.read(1, &session, ROWS.into());
        write(&mut session, "\x1b[H\x1b[2J$ ");
        assert!(!links.read(1, &session, ROWS.into()), "the same again");
        write(&mut session, "http://a.b");
        assert!(links.read(1, &session, ROWS.into()));
        assert_eq!(url_at(&links, 1, 0, 2), Some("http://a.b"));
    }

    #[test]
    fn a_markdown_file_that_wraps_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a_name_longer_than_a_row.md");
        std::fs::write(&file, "x").unwrap();
        let mut session = showing("a_name_longer_than_a_row.md written");
        session.cwd = dir.path().to_path_buf();
        let mut links = TerminalLinks::default();
        links.read(1, &session, ROWS.into());
        assert_eq!(links.markdown_files(1).collect::<Vec<_>>(), [&file]);
        assert!(was_just_written(&file));
        assert!(!was_just_written(&dir.path().join("none")));
    }
}
