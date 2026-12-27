//! The text of the right panel's Markdown tabs: read on a thread when a tab
//! is first drawn, and again when its file changes.

use crate::util::StartThread;
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

/// A file's text, or why it can't be shown.
pub(super) type MarkdownText = Result<Arc<String>, String>;

/// More than these, and the texts drawn longest ago are read again when their
/// tabs are next drawn.
const MAX_KEPT: usize = 64;

#[derive(Default)]
struct Tab {
    /// None until it was read.
    text: Option<MarkdownText>,
    reading: bool,
    /// The file changed since the reading began.
    changed: bool,
    /// Larger for the one used later (`MarkdownTexts::uses`).
    last_use: u64,
}

pub(super) struct MarkdownTexts {
    tabs: HashMap<PathBuf, Tab>,
    uses: u64,
    done: mpsc::Receiver<(PathBuf, io::Result<String>)>,
    send_done: mpsc::Sender<(PathBuf, io::Result<String>)>,
}

impl Default for MarkdownTexts {
    fn default() -> Self {
        let (send_done, done) = mpsc::channel();
        Self {
            tabs: HashMap::new(),
            uses: 0,
            done,
            send_done,
        }
    }
}

impl MarkdownTexts {
    #[cfg(feature = "testkit")]
    pub(super) fn is_reading(&self) -> bool {
        self.tabs.values().any(|tab| tab.reading)
    }

    /// The files whose text is kept.
    #[cfg(feature = "testkit")]
    pub(super) fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.tabs.keys()
    }

    /// The text of the tab of `path`; None while it is read for the first
    /// time.
    pub(super) fn get(&mut self, path: &Path, ctx: &egui::Context) -> Option<MarkdownText> {
        if !self.tabs.contains_key(path) {
            self.read(path, ctx);
        }
        let tab = self.tabs.get_mut(path)?;
        self.uses += 1;
        tab.last_use = self.uses;
        tab.text.clone()
    }

    /// The text of a file just read for its tab.
    pub(super) fn set(&mut self, path: PathBuf, text: String) {
        let tab = self.tabs.entry(path).or_default();
        tab.text = Some(Ok(Arc::new(text)));
        self.uses += 1;
        tab.last_use = self.uses;
    }

    /// The file at `path` changed on disk.
    pub(super) fn changed(&mut self, path: &Path, ctx: &egui::Context) {
        match self.tabs.get_mut(path) {
            Some(tab) if tab.reading => tab.changed = true,
            Some(_) => self.read(path, ctx),
            // Read when its tab is drawn.
            None => {}
        }
    }

    fn read(&mut self, path: &Path, ctx: &egui::Context) {
        let (send_done, ctx) = (self.send_done.clone(), ctx.clone());
        let asked = path.to_path_buf();
        let reading = std::thread::Builder::new()
            .name("markdown-text".into())
            .spawn_tracked(move || {
                let text = super::file_text::read_text(&asked);
                if send_done.send((asked, text)).is_ok() {
                    ctx.request_repaint();
                }
            });
        let tab = self.tabs.entry(path.to_path_buf()).or_default();
        match reading {
            Ok(_) => (tab.reading, tab.changed) = (true, false),
            Err(e) => tab.text = Some(Err(cannot_be_read(&e))),
        }
    }

    /// Each frame: takes in what was read. The files that turned out not to
    /// exist, whose tabs are to go.
    pub(super) fn take_read(&mut self, ctx: &egui::Context) -> Vec<PathBuf> {
        let mut missing = Vec::new();
        while let Ok((path, text)) = self.done.try_recv() {
            // Its tab was closed meanwhile.
            let Some(tab) = self.tabs.get_mut(&path) else {
                continue;
            };
            tab.reading = false;
            match text {
                Ok(text) => tab.text = Some(Ok(Arc::new(text))),
                // Replaced by a program that removes it first: the text stays
                // until the new file is there.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    if tab.text.is_none() && !tab.changed {
                        missing.push(path.clone());
                    }
                }
                Err(e) => tab.text = Some(Err(cannot_be_read(&e))),
            }
            if tab.changed {
                self.read(&path, ctx);
            }
        }
        missing
    }

    /// Forgets the texts of closed tabs, and those over [`MAX_KEPT`].
    pub(super) fn keep_only(&mut self, has_tab: impl Fn(&Path) -> bool) {
        self.tabs.retain(|path, _| has_tab(path));
        while self.tabs.len() > MAX_KEPT {
            let read = self.tabs.iter().filter(|(_, tab)| !tab.reading);
            let Some((oldest, _)) = read.min_by_key(|(_, tab)| tab.last_use) else {
                return;
            };
            let oldest = oldest.clone();
            self.tabs.remove(&oldest);
        }
    }
}

fn cannot_be_read(e: &io::Error) -> String {
    format!("This file can't be read: {e}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Waits for what is being read; the files found missing.
    fn finish(texts: &mut MarkdownTexts) -> Vec<PathBuf> {
        let until = Instant::now() + Duration::from_secs(10);
        let mut missing = Vec::new();
        while texts.tabs.values().any(|tab| tab.reading) {
            assert!(Instant::now() < until, "never read");
            std::thread::sleep(Duration::from_millis(1));
            missing.extend(texts.take_read(&egui::Context::default()));
        }
        missing
    }

    fn text_of(texts: &mut MarkdownTexts, path: &Path) -> Option<String> {
        let text = texts.get(path, &egui::Context::default())?;
        Some(text.expect("it can be read").to_string())
    }

    /// The bug: a tab of a file that was there before its folder was watched
    /// kept its first text, and after a restart it had none.
    #[test]
    fn a_tab_follows_its_file() {
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        std::fs::write(&path, "one").unwrap();
        let mut texts = MarkdownTexts::default();
        assert_eq!(text_of(&mut texts, &path), None, "being read");
        assert!(finish(&mut texts).is_empty());
        assert_eq!(text_of(&mut texts, &path).as_deref(), Some("one"));

        std::fs::write(&path, "two").unwrap();
        texts.changed(&path, &ctx);
        assert_eq!(text_of(&mut texts, &path).as_deref(), Some("one"));
        // Again, while it is read.
        std::fs::write(&path, "three").unwrap();
        texts.changed(&path, &ctx);
        finish(&mut texts);
        assert_eq!(text_of(&mut texts, &path).as_deref(), Some("three"));

        std::fs::remove_file(&path).unwrap();
        texts.changed(&path, &ctx);
        assert!(finish(&mut texts).is_empty());
        assert_eq!(text_of(&mut texts, &path).as_deref(), Some("three"));
    }

    #[test]
    fn a_file_that_is_not_there_is_reported_once() {
        let path = PathBuf::from("/no/such/file.md");
        let mut texts = MarkdownTexts::default();
        assert_eq!(text_of(&mut texts, &path), None);
        assert_eq!(finish(&mut texts), [path]);
        assert!(texts.take_read(&egui::Context::default()).is_empty());
    }

    #[test]
    fn a_folder_in_the_files_place_says_why_there_is_no_text() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut texts = MarkdownTexts::default();
        texts.get(dir.path(), &ctx);
        finish(&mut texts);
        let text = texts.get(dir.path(), &ctx).expect("an answer");
        assert!(text.unwrap_err().starts_with("This file can't be read"));
    }

    #[test]
    fn a_closed_tabs_text_is_forgotten() {
        let mut texts = MarkdownTexts::default();
        for name in ["a.md", "b.md"] {
            texts.set(name.into(), name.into());
        }
        texts.keep_only(|path| path == Path::new("b.md"));
        assert_eq!(texts.tabs.keys().collect::<Vec<_>>(), ["b.md"]);
    }

    #[test]
    fn only_so_many_texts_are_kept_those_drawn_last() {
        let ctx = egui::Context::default();
        let mut texts = MarkdownTexts::default();
        let path = |i: usize| PathBuf::from(format!("{i}.md"));
        for i in 0..=MAX_KEPT {
            texts.set(path(i), i.to_string());
        }
        // The first is drawn again, so the second is the one to go.
        assert!(texts.get(&path(0), &ctx).is_some());
        texts.keep_only(|_| true);
        assert_eq!(texts.tabs.len(), MAX_KEPT);
        assert!(!texts.tabs.contains_key(&path(1)));
        assert!(texts.tabs.contains_key(&path(0)));
    }
}
