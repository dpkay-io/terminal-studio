//! What the app asks of the desktop around it: the clipboard, opening links
//! and folders, showing a file in the file manager, and the system's file
//! pickers. Everything goes through [`desktop`], so tests can put a stand-in
//! there. Calls run on the caller's thread, and the pickers block until they
//! are closed. (egui's own copying, `Context::copy_text`, is not part of it.)

use std::any::Any;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The files a picker offers.
pub struct FileFilter {
    pub name: &'static str,
    pub extensions: Vec<&'static str>,
}

/// What a picker for one existing file shows.
pub struct PickRequest {
    pub title: &'static str,
    pub filter: FileFilter,
    /// The folder it starts in; `None` leaves that to the system.
    pub start_in: Option<PathBuf>,
}

/// What a picker for a file to write shows.
pub struct SaveRequest {
    /// `None`: the system's own title.
    pub title: Option<&'static str>,
    pub filter: Option<FileFilter>,
    /// The folder it starts in; `None` leaves that to the system.
    pub start_in: Option<PathBuf>,
    /// The name suggested.
    pub file_name: String,
}

/// The desktop's side of the app. A picker returns `None` when closed
/// without a choice.
pub trait Desktop: Any + Send + Sync {
    fn set_clipboard(&self, text: String) -> anyhow::Result<()>;
    /// Copies each of `texts` in order, all through one opened clipboard. A
    /// text that can't be copied is skipped.
    fn set_clipboard_in_turn(&self, texts: Vec<String>);
    fn clipboard(&self) -> anyhow::Result<String>;
    /// Opens a link, file or folder in its default app.
    fn open(&self, target: &OsStr) -> std::io::Result<()>;
    /// Shows `path` in the system's file manager. Never blocks.
    fn reveal(&self, path: &Path);
    fn pick_folders(&self) -> Option<Vec<PathBuf>>;
    fn pick_files(&self, start_in: Option<PathBuf>) -> Option<Vec<PathBuf>>;
    fn pick_file(&self, request: PickRequest) -> Option<PathBuf>;
    fn save_file(&self, request: SaveRequest) -> Option<PathBuf>;
}

type Slot = OnceLock<Box<dyn Desktop>>;

static DESKTOP: Slot = Slot::new();

/// The desktop the app runs on: the real one, unless a test installed its
/// own first.
pub fn desktop() -> &'static dyn Desktop {
    current(&DESKTOP)
}

/// Uses `desktop` in place of the real one, for the whole process. Panics
/// when one is already in use, which would have reached the real desktop.
#[cfg(any(test, feature = "testkit"))]
pub fn install(desktop: Box<dyn Desktop>) {
    install_in(&DESKTOP, desktop);
}

fn current(slot: &Slot) -> &dyn Desktop {
    slot.get_or_init(|| Box::new(SystemDesktop)).as_ref()
}

#[cfg(any(test, feature = "testkit"))]
fn install_in(slot: &Slot, desktop: Box<dyn Desktop>) {
    assert!(slot.set(desktop).is_ok(), "a desktop is already in use");
}

/// The real desktop.
struct SystemDesktop;

impl Desktop for SystemDesktop {
    fn set_clipboard(&self, text: String) -> anyhow::Result<()> {
        arboard::Clipboard::new()?.set_text(text)?;
        Ok(())
    }

    fn set_clipboard_in_turn(&self, texts: Vec<String>) {
        if let Ok(mut clip) = arboard::Clipboard::new() {
            for text in texts {
                let _ = clip.set_text(text);
            }
        }
    }

    fn clipboard(&self) -> anyhow::Result<String> {
        Ok(arboard::Clipboard::new()?.get_text()?)
    }

    fn open(&self, target: &OsStr) -> std::io::Result<()> {
        open::that(target)
    }

    fn reveal(&self, path: &Path) {
        crate::util::reveal_in_file_manager(path);
    }

    fn pick_folders(&self) -> Option<Vec<PathBuf>> {
        rfd::FileDialog::new().pick_folders()
    }

    fn pick_files(&self, start_in: Option<PathBuf>) -> Option<Vec<PathBuf>> {
        files_dialog(start_in).pick_files()
    }

    fn pick_file(&self, request: PickRequest) -> Option<PathBuf> {
        file_dialog(request).pick_file()
    }

    fn save_file(&self, request: SaveRequest) -> Option<PathBuf> {
        save_dialog(request).save_file()
    }
}

/// A dialog starting in `start_in`, or where the system chooses.
fn files_dialog(start_in: Option<PathBuf>) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    match start_in {
        Some(dir) => dialog.set_directory(dir),
        None => dialog,
    }
}

fn file_dialog(request: PickRequest) -> rfd::FileDialog {
    let FileFilter { name, extensions } = request.filter;
    files_dialog(request.start_in)
        .add_filter(name, &extensions)
        .set_title(request.title)
}

fn save_dialog(request: SaveRequest) -> rfd::FileDialog {
    let mut dialog = files_dialog(request.start_in).set_file_name(request.file_name);
    if let Some(FileFilter { name, extensions }) = request.filter {
        dialog = dialog.add_filter(name, &extensions);
    }
    if let Some(title) = request.title {
        dialog = dialog.set_title(title);
    }
    dialog
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Remembers what it was asked; nothing reaches the real desktop.
    #[derive(Default)]
    struct FakeDesktop {
        clipboard: parking_lot::Mutex<Vec<String>>,
    }

    impl Desktop for FakeDesktop {
        fn set_clipboard(&self, text: String) -> anyhow::Result<()> {
            self.clipboard.lock().push(text);
            Ok(())
        }
        fn set_clipboard_in_turn(&self, texts: Vec<String>) {
            self.clipboard.lock().extend(texts);
        }
        fn clipboard(&self) -> anyhow::Result<String> {
            let last = self.clipboard.lock().last().cloned();
            last.ok_or_else(|| anyhow::anyhow!("empty"))
        }
        fn open(&self, _target: &OsStr) -> std::io::Result<()> {
            Ok(())
        }
        fn reveal(&self, _path: &Path) {}
        fn pick_folders(&self) -> Option<Vec<PathBuf>> {
            None
        }
        fn pick_files(&self, _start_in: Option<PathBuf>) -> Option<Vec<PathBuf>> {
            None
        }
        fn pick_file(&self, _request: PickRequest) -> Option<PathBuf> {
            None
        }
        fn save_file(&self, _request: SaveRequest) -> Option<PathBuf> {
            None
        }
    }

    /// `rfd` keeps a dialog's options private, but prints them all.
    fn options(dialog: rfd::FileDialog) -> String {
        format!("{dialog:?}")
    }

    fn notes_filter() -> FileFilter {
        FileFilter {
            name: "Markdown or Text",
            extensions: vec!["md", "txt"],
        }
    }

    #[test]
    fn system_desktop_is_the_default() {
        let used: &dyn Any = desktop();
        assert!(used.is::<SystemDesktop>());
    }

    #[test]
    fn an_installed_desktop_is_the_one_used() {
        // A slot of its own: installing in the app's would put the stand-in
        // in every other test's way.
        let slot = Slot::new();
        install_in(&slot, Box::new(FakeDesktop::default()));
        let used = current(&slot);
        assert!((used as &dyn Any).is::<FakeDesktop>());
        used.set_clipboard("one".into()).unwrap();
        used.set_clipboard_in_turn(vec!["two".into(), "three".into()]);
        assert_eq!(used.clipboard().unwrap(), "three");
    }

    #[test]
    #[should_panic(expected = "already in use")]
    fn installing_after_the_first_use_is_refused() {
        let slot = Slot::new();
        current(&slot);
        install_in(&slot, Box::new(FakeDesktop::default()));
    }

    // The dialogs below are built, never shown.

    #[test]
    fn picking_files_starts_in_the_folder_given() {
        assert_eq!(
            options(files_dialog(Some("/work".into()))),
            options(rfd::FileDialog::new().set_directory("/work"))
        );
        assert_eq!(options(files_dialog(None)), options(rfd::FileDialog::new()));
    }

    #[test]
    fn picking_one_file_carries_title_filter_and_folder() {
        let request = |start_in: Option<PathBuf>| PickRequest {
            title: "Link Notes to a File",
            filter: notes_filter(),
            start_in,
        };
        let expected = rfd::FileDialog::new()
            .add_filter("Markdown or Text", &["md", "txt"])
            .set_title("Link Notes to a File");
        assert_eq!(
            options(file_dialog(request(None))),
            options(expected.clone())
        );
        assert_eq!(
            options(file_dialog(request(Some("/work".into())))),
            options(expected.set_directory("/work"))
        );
    }

    #[test]
    fn saving_carries_only_the_options_asked_for() {
        assert_eq!(
            options(save_dialog(SaveRequest {
                title: None,
                filter: None,
                start_in: None,
                file_name: "untitled.txt".into(),
            })),
            options(rfd::FileDialog::new().set_file_name("untitled.txt"))
        );
        assert_eq!(
            options(save_dialog(SaveRequest {
                title: Some("Create a File for These Notes"),
                filter: Some(notes_filter()),
                start_in: Some("/work".into()),
                file_name: "App notes.md".into(),
            })),
            options(
                rfd::FileDialog::new()
                    .add_filter("Markdown or Text", &["md", "txt"])
                    .set_directory("/work")
                    .set_title("Create a File for These Notes")
                    .set_file_name("App notes.md")
            )
        );
    }
}
