//! The desktop scenarios run on: a clipboard of its own, and file pickers
//! that answer what the scenario prepared. Nothing reaches the real one.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

use crate::desktop::{Desktop, FileFilter, PickRequest, SaveRequest};

#[derive(Default)]
struct State {
    clipboard: String,
    /// What the app asked for since the last recorded step, in order.
    asked: Vec<String>,
    /// What the next pickers answer; without one they are cancelled.
    answers: VecDeque<Vec<PathBuf>>,
}

/// Every clone is the same desktop.
#[derive(Clone, Default)]
pub(super) struct FakeDesktop(Arc<Mutex<State>>);

impl FakeDesktop {
    /// Makes this the desktop the app uses, and proves that it is.
    pub(super) fn install() -> FakeDesktop {
        let desktop = FakeDesktop::default();
        crate::desktop::install(Box::new(desktop.clone()));
        let used: &dyn std::any::Any = crate::desktop::desktop();
        let ours = used
            .downcast_ref::<FakeDesktop>()
            .is_some_and(|used| Arc::ptr_eq(&used.0, &desktop.0));
        assert!(ours, "the app would use the real desktop");
        desktop
    }

    pub(super) fn text(&self) -> String {
        self.0.lock().clipboard.clone()
    }

    pub(super) fn copy(&self, text: String) {
        self.0.lock().clipboard = text;
    }

    pub(super) fn answer_picker(&self, paths: Vec<PathBuf>) {
        self.0.lock().answers.push_back(paths);
    }

    pub(super) fn note(&self, asked: String) {
        self.0.lock().asked.push(asked);
    }

    pub(super) fn asked(&self) -> Vec<String> {
        self.0.lock().asked.clone()
    }

    pub(super) fn take_asked(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().asked)
    }

    fn pick(&self, asked: String) -> Option<Vec<PathBuf>> {
        let mut state = self.0.lock();
        state.asked.push(asked);
        state.answers.pop_front()
    }

    fn pick_one(&self, asked: String) -> Option<PathBuf> {
        self.pick(asked)?.into_iter().next()
    }
}

impl Desktop for FakeDesktop {
    fn set_clipboard(&self, text: String) -> anyhow::Result<()> {
        self.copy(text);
        Ok(())
    }

    fn set_clipboard_in_turn(&self, texts: Vec<String>) {
        for text in texts {
            self.copy(text);
        }
    }

    fn clipboard(&self) -> anyhow::Result<String> {
        Ok(self.text())
    }

    fn open(&self, target: &OsStr) -> std::io::Result<()> {
        self.note(format!("open {}", target.to_string_lossy()));
        Ok(())
    }

    fn reveal(&self, path: &Path) {
        self.note(format!("show in the file manager {}", path.display()));
    }

    fn pick_folders(&self) -> Option<Vec<PathBuf>> {
        self.pick("pick folders".into())
    }

    fn pick_files(&self, start_in: Option<PathBuf>) -> Option<Vec<PathBuf>> {
        self.pick(format!("pick files{}", place(&start_in)))
    }

    fn pick_file(&self, request: PickRequest) -> Option<PathBuf> {
        self.pick_one(format!(
            "pick a file {:?}{}{}",
            request.title,
            kinds(Some(&request.filter)),
            place(&request.start_in)
        ))
    }

    fn save_file(&self, request: SaveRequest) -> Option<PathBuf> {
        self.pick_one(format!(
            "save a file {:?} named {:?}{}{}",
            request.title.unwrap_or_default(),
            request.file_name,
            kinds(request.filter.as_ref()),
            place(&request.start_in)
        ))
    }
}

fn place(start_in: &Option<PathBuf>) -> String {
    match start_in {
        Some(dir) => format!(" in {}", dir.display()),
        None => String::new(),
    }
}

fn kinds(filter: Option<&FileFilter>) -> String {
    match filter {
        Some(f) => format!(" of {} ({})", f.name, f.extensions.join(", ")),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickers_answer_what_was_prepared_and_are_written_down() {
        let desktop = FakeDesktop::default();
        desktop.answer_picker(vec!["/work/a".into(), "/work/b".into()]);
        let picked = desktop.pick_folders();
        assert_eq!(picked, Some(vec!["/work/a".into(), "/work/b".into()]));
        assert_eq!(desktop.pick_files(Some("/work".into())), None);
        assert_eq!(desktop.asked().len(), 2, "looking takes nothing away");
        assert_eq!(
            desktop.take_asked(),
            ["pick folders", "pick files in /work"]
        );
        assert!(desktop.take_asked().is_empty());
    }

    #[test]
    fn the_clipboard_keeps_the_last_text() {
        let desktop = FakeDesktop::default();
        desktop.set_clipboard_in_turn(vec!["one".into(), "two".into()]);
        assert_eq!(desktop.clipboard().unwrap(), "two");
    }
}
