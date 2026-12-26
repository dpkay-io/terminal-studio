//! Writes down a scenario step by step, in sections: what is `drawn`, what
//! the shells received (`shell`), the `files` that changed, the `window`s,
//! what the app asked of the `desktop`, the `clipboard`, and the app's own
//! `state`. A section with nothing to say is left out.

use std::fmt::Write as _;

use super::files::{visible, FileWatch};
use super::probe::Probe;
use super::repaints::next_frame;
use super::windows::Window;

/// One step, ready to be written down.
pub(super) struct Step<'a> {
    pub(super) name: &'a str,
    pub(super) probe: &'a Probe,
    /// Each window's lines, in the order of `windows`.
    pub(super) drawn: Vec<Vec<String>>,
    pub(super) windows: &'a mut [Window],
    /// Each shell's name, and what was typed into it since the last step.
    pub(super) typed: Vec<(String, Vec<u8>)>,
    pub(super) asked: Vec<String>,
    pub(super) clipboard: String,
}

pub(super) struct Recorder {
    text: String,
    steps: usize,
    files: FileWatch,
    clipboard: String,
    /// What each window showed in the step before.
    drawn: Vec<Vec<String>>,
}

impl Recorder {
    pub(super) fn new(files: FileWatch) -> Recorder {
        Recorder {
            text: String::new(),
            steps: 0,
            files,
            clipboard: String::new(),
            drawn: Vec::new(),
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// One frame on its way: what it draws, and nothing else.
    pub(super) fn add_frame(&mut self, name: &str, drawn: Vec<Vec<String>>, windows: &[Window]) {
        self.start_step(&format!("{name} (one frame)"));
        self.section("drawn", self.drawn_lines(&drawn, windows));
        self.drawn = drawn;
    }

    /// A step with one section of its own. What is drawn counts as written:
    /// the next step says only what differs from it.
    pub(super) fn add_lines(
        &mut self,
        name: &str,
        section: &str,
        lines: Vec<String>,
        drawn: Vec<Vec<String>>,
    ) {
        self.start_step(name);
        self.section(section, lines);
        self.drawn = drawn;
    }

    fn start_step(&mut self, name: &str) {
        self.steps += 1;
        if self.steps > 1 {
            self.text.push('\n');
        }
        writeln!(self.text, "== {}. {name}", self.steps).ok();
    }

    pub(super) fn add(&mut self, step: Step<'_>) {
        self.start_step(step.name);
        self.section("drawn", self.drawn_lines(&step.drawn, step.windows));
        let typed = step.typed.iter().filter(|(_, bytes)| !bytes.is_empty());
        self.section(
            "shell",
            typed
                .map(|(shell, bytes)| format!("{shell} received {}", received(bytes)))
                .collect(),
        );
        let files = self.files.changes();
        self.section("files", files);
        let windows = step.windows.iter_mut();
        self.section("window", windows.flat_map(window_lines).collect());
        self.section("desktop", step.asked);
        if step.clipboard != self.clipboard {
            self.clipboard = step.clipboard;
            self.section("clipboard", vec![visible(&self.clipboard)]);
        }
        self.section("state", step.probe.describe());
        self.drawn = step.drawn;
    }

    fn drawn_lines(&self, drawn: &[Vec<String>], windows: &[Window]) -> Vec<String> {
        let mut lines = Vec::new();
        for (at, drawn) in drawn.iter().enumerate() {
            let title = windows[at].title();
            lines.push(format!("window {} {title:?}", at + 1));
            if self.drawn.get(at) == Some(drawn) {
                lines.push("  as in the last step".into());
            } else {
                lines.extend(drawn.iter().map(|line| format!("  {line}")));
            }
        }
        lines
    }

    fn section(&mut self, name: &str, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        writeln!(self.text, "-- {name}").ok();
        for line in lines {
            writeln!(self.text, "{line}").ok();
        }
    }
}

fn window_lines(window: &mut Window) -> Vec<String> {
    let size = window.rect.size();
    let at = window.rect.min;
    let mut state = String::new();
    for (name, on) in [
        ("focused", window.info.focused),
        ("maximized", window.info.maximized),
        ("full screen", window.info.fullscreen),
    ] {
        if on == Some(true) {
            write!(state, ", {name}").ok();
        }
    }
    if let Some(scale) = window.info.native_pixels_per_point.filter(|s| *s != 1.0) {
        write!(state, ", {scale} pixels to a point").ok();
    }
    let mut lines = vec![format!(
        "{:?} {}×{} at {},{}{state}, pointer {:?}, {}",
        window.title(),
        size.x,
        size.y,
        at.x,
        at.y,
        window.drawn.cursor,
        next_frame(window.next_frame)
    )];
    let commands = once_in_a_row(std::mem::take(&mut window.commands));
    lines.extend(commands.into_iter().map(|command| format!("  {command}")));
    lines
}

/// How many frames it took to get here differs from run to run, so a command
/// given every frame counts once.
fn once_in_a_row(mut commands: Vec<String>) -> Vec<String> {
    commands.dedup();
    commands
}

/// What a shell received, as a quoted string; bytes that are no text by
/// their numbers.
fn received(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => format!("\"{}\"", visible(text)),
        Err(_) => format!("b\"{}\"", bytes.escape_ascii()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testkit::scratch::Places;

    fn recorder(dir: &std::path::Path) -> Recorder {
        let scratch = dir.to_path_buf();
        Recorder::new(FileWatch::start(&Places { scratch }))
    }

    fn step<'a>(name: &'a str, probe: &'a Probe, typed: &[u8]) -> Step<'a> {
        Step {
            name,
            probe,
            drawn: Vec::new(),
            windows: &mut [],
            typed: vec![("session 1 zsh".into(), typed.to_vec())],
            asked: Vec::new(),
            clipboard: "copied".into(),
        }
    }

    #[test]
    fn a_step_says_only_what_there_is_to_say() {
        let temp = tempfile::tempdir().unwrap();
        let mut recorder = recorder(temp.path());
        let probe = Probe::default();
        recorder.add(step("typed", &probe, b"ls\r"));
        recorder.add(step("waited", &probe, b""));
        assert_eq!(
            recorder.text(),
            "== 1. typed\n\
             -- shell\n\
             session 1 zsh received \"ls\\r\"\n\
             -- clipboard\n\
             copied\n\
             -- state\n\
             the app has quit\n\
             \n\
             == 2. waited\n\
             -- state\n\
             the app has quit\n"
        );
    }

    #[test]
    fn only_the_same_command_again_is_left_out() {
        let commands = ["Title(a)", "Title(a)", "Close", "Title(a)", "Title(b)"];
        let written = once_in_a_row(commands.map(String::from).to_vec());
        assert_eq!(written, ["Title(a)", "Close", "Title(a)", "Title(b)"]);
    }

    #[test]
    fn every_received_byte_can_be_told_apart() {
        assert_eq!(received(b"\x1b[A\x03\\"), r#""\e[A\u{3}\\""#);
        assert_eq!(received("é漢".as_bytes()), "\"é漢\"");
        assert_eq!(received(b"\xff"), r#"b"\xff""#);
    }
}
