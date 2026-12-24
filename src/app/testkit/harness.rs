//! Runs the app the way eframe does, one frame at a time, and knows when it
//! has come to rest.
//!
//! The clock stands still while anything is under way: frames are drawn
//! until nothing is pending and two in a row show the same. Only then does
//! time go on, always by the same steps. So what is recorded depends on what
//! happened, never on how fast this machine was.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::App as _;
use egui::{Modifiers, Pos2, ViewportId};

use super::drawing::{DrawnText, Picture};
use super::fake_desktop::FakeDesktop;
use super::file_reports::FileReports;
use super::files::FileWatch;
use super::probe::{self, Probe};
use super::recorder::{Recorder, Step};
use super::scratch::Places;
use super::set_up::SetUp;
use super::shell_link::{ShellLink, Wake};
use super::terminal_drawing::Characters;
use super::windows::{SharedWindows, Windows};
use crate::app::App;
use crate::clock;

/// How long anything may take, in real time, before the scenario fails.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often to look again for what wakes nobody when it is done.
pub(super) const POLL: Duration = Duration::from_millis(1);

/// Between two frames, at 60 a second.
const FRAME: Duration = Duration::from_millis(16);
/// Once at rest, this much time goes by for what the app does after a while:
/// first animations, tooltips, a terminal following its pane's size, the
/// wait before a search; then the wait before git is asked again (1 s).
const REST_STEPS: [(usize, Duration); 2] = [
    (8, Duration::from_millis(50)),
    (3, Duration::from_millis(250)),
];

/// Where eframe keeps egui's memory from one run to the next.
const EGUI_MEMORY: &str = "egui";

/// The app, running, and everything around it.
pub struct Harness {
    ctx: egui::Context,
    frame: eframe::Frame,
    app: Option<App>,
    pub(super) set_up: SetUp,
    pub(super) places: Places,
    storage: MemoryStorage,
    windows: Option<SharedWindows>,
    file_reports: FileReports,
    pub(super) desktop: FakeDesktop,
    shells: ShellLink,
    wake: Arc<Wake>,
    recorder: Option<Recorder>,
    /// Every shell seen: process id and name, in the order of their sessions.
    known_shells: Vec<(u32, String)>,
    /// How often the app was started.
    starts: u32,
    /// What is held down, and where the pointer is in the focused window.
    pub(super) modifiers: Modifiers,
    pub(super) pointer: Option<Pos2>,
    /// What there is to see, while nothing has happened since it was looked.
    at_rest: Option<Seen>,
}

/// One look at the app.
pub(super) struct Seen {
    pub(super) probe: Probe,
    /// By window: its lines for the recording, and the texts in it.
    drawn: Vec<Vec<String>>,
    pub(super) texts: Vec<Vec<DrawnText>>,
    /// What no recording shows but leads to more work.
    hidden: String,
}

impl Seen {
    fn same(&self, other: &Seen) -> bool {
        self.drawn == other.drawn
            && self.hidden == other.hidden
            && self.probe.describe() == other.probe.describe()
    }
}

impl Harness {
    pub(super) fn new(places: Places, desktop: FakeDesktop) -> std::io::Result<Harness> {
        let wake = Arc::new(Wake::default());
        Ok(Harness {
            ctx: egui::Context::default(),
            frame: eframe::Frame::_new_kittest(),
            app: None,
            set_up: SetUp::default(),
            places,
            storage: MemoryStorage::default(),
            windows: None,
            file_reports: FileReports::default(),
            desktop,
            shells: ShellLink::listen(Arc::clone(&wake))?,
            wake,
            recorder: None,
            known_shells: Vec::new(),
            starts: 0,
            modifiers: Modifiers::NONE,
            pointer: None,
            at_rest: None,
        })
    }

    /// Starts the app on what was set up. Files changed by it are recorded
    /// from here on.
    pub fn start(&mut self) {
        assert!(self.recorder.is_none(), "already started: use `restart`");
        self.write_set_up().expect("the set-up can't be written");
        let files = FileWatch::start(self.places.data(), self.places.work());
        self.recorder = Some(Recorder::new(files));
        self.open_app();
    }

    /// Quits the app as closing its window does, once at rest, and starts it
    /// again on what it saved.
    pub fn restart(&mut self) {
        self.rest();
        self.close_app();
        self.open_app();
    }

    fn open_app(&mut self) {
        self.starts += 1;
        let ctx = egui::Context::default();
        // As eframe sets a context up.
        ctx.options_mut(|o| o.max_passes = 2.try_into().expect("not zero"));
        if let Some(memory) = eframe::get_value(&self.storage, EGUI_MEMORY) {
            ctx.memory_mut(|m| *m = memory);
        }
        let wake = Arc::clone(&self.wake);
        ctx.set_request_repaint_callback(move |_| wake.wake());
        self.windows = Some(Windows::open_main(&ctx, self.desktop.clone()));
        let mut start = eframe::CreationContext::_new_kittest(ctx.clone());
        start.storage = Some(&self.storage);
        self.app = Some(App::new(&start));
        self.ctx = ctx;
        self.pointer = None;
        self.at_rest = None;
    }

    /// What eframe does once the main window is closed.
    fn close_app(&mut self) {
        let mut app = self.app.take().expect("the app has quit");
        self.ctx
            .memory(|memory| eframe::set_value(&mut self.storage, EGUI_MEMORY, memory));
        app.save(&mut self.storage);
        app.on_exit(None);
        drop(app);
        self.windows = None;
        self.at_rest = None;
    }

    // ── Frames and time ──────────────────────────────────────────────────

    /// Draws one frame, a sixtieth of a second after the last.
    pub fn frame(&mut self) {
        self.advance(FRAME);
    }

    /// Lets `by` go by, on the app's clock and egui's, and draws a frame.
    pub fn advance(&mut self, by: Duration) {
        clock::advance(by);
        self.at_rest = None;
        self.draw();
    }

    fn draw(&mut self) {
        let (Some(app), Some(windows)) = (&mut self.app, &self.windows) else {
            return;
        };
        let (ctx, frame) = (&self.ctx, &mut self.frame);
        let mut input = windows
            .borrow_mut()
            .take_input(ViewportId::ROOT, ctx.zoom_factor());
        app.raw_input_hook(ctx, &mut input);
        let close_asked = input.viewport().close_requested();
        let output = ctx.run_ui(input, |ui| {
            app.logic(ui.ctx(), frame);
            app.ui(ui, frame);
        });
        let shown: Vec<ViewportId> = output.viewport_output.keys().copied().collect();
        let cancelled = {
            let mut windows = windows.borrow_mut();
            windows.after_frame(ctx, ViewportId::ROOT, output);
            windows.keep_only(&shown);
            windows.take_close_cancelled()
        };
        if close_asked && !cancelled {
            self.close_app();
        }
    }

    // ── Coming to rest ───────────────────────────────────────────────────

    /// Waits until the app is at rest and `done` holds; fails, saying what
    /// it still waits for, after 20 seconds. `what` names it in the message.
    pub fn settle(&mut self, what: &str, done: impl Fn(&Probe) -> bool) {
        self.come_to_rest(what);
        let deadline = Instant::now() + PATIENCE;
        let seen = self.until_still(what, deadline, &done);
        self.at_rest = Some(seen);
    }

    /// Waits for `done` while the clock stands still. Only for what the app
    /// finds out for itself now and then, such as a note's file changed by
    /// another program (it looks once a second): call it right after the
    /// change, so that it always arrives at the same moment.
    pub fn wait_for(&mut self, what: &str, done: impl Fn(&Probe) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        self.at_rest = None;
        self.until_still(what, deadline, &done);
    }

    /// Comes to rest, unless nothing has happened since it last did.
    pub(super) fn rest(&mut self) -> &Seen {
        // Also what a scenario does to files on its own, without a word here.
        if self.at_rest.is_none() || self.file_reports.is_due(&self.watched_folders()) {
            self.come_to_rest("the app to come to rest");
        }
        self.note_shells();
        self.at_rest.as_ref().expect("just looked")
    }

    fn come_to_rest(&mut self, what: &str) {
        let deadline = Instant::now() + PATIENCE;
        self.until_heard_of_files(what, deadline);
        for (times, step) in REST_STEPS {
            for _ in 0..times {
                clock::advance(step);
                self.until_still(what, deadline, &|_| true);
            }
        }
        let seen = self.until_heard_of_files(what, deadline);
        self.at_rest = Some(seen);
    }

    /// Draws frames until nothing is pending and the app knows of every
    /// change to the files it watches.
    fn until_heard_of_files(&mut self, what: &str, deadline: Instant) -> Seen {
        loop {
            let seen = self.until_still(what, deadline, &|_| true);
            let watched = self.watched_folders();
            match self.file_reports.wait(&watched, deadline) {
                Ok(true) => {}
                Ok(false) => return seen,
                Err(why) => self.give_up(what, &why),
            }
        }
    }

    /// Draws frames, all at the same moment, until nothing is pending and
    /// two in a row show the same: whatever was done by the first of them
    /// has been drawn by the second.
    fn until_still(
        &mut self,
        what: &str,
        deadline: Instant,
        done: &dyn Fn(&Probe) -> bool,
    ) -> Seen {
        let mut last: Option<Seen> = None;
        // At rest, and `done` did not hold: what to say when time is up,
        // whatever the last round was doing just then.
        let mut still_not_so = false;
        loop {
            self.draw();
            let pending = self.pending();
            let why = if !pending.is_empty() {
                last = None;
                pending.join("\n")
            } else if let Err(busy) = self.wait_for_workers(deadline) {
                busy
            } else {
                let seen = self.look();
                if last.as_ref().is_some_and(|last| last.same(&seen)) {
                    if done(&seen.probe) {
                        return seen;
                    }
                    still_not_so = true;
                }
                last = Some(seen);
                if !still_not_so && Instant::now() < deadline {
                    continue;
                }
                "what is drawn keeps changing".into()
            };
            if Instant::now() >= deadline {
                if still_not_so {
                    self.give_up(what, "the app is at rest, and it is not so");
                }
                self.give_up(what, &why);
            }
            self.wake.wait_until(deadline.min(Instant::now() + POLL));
        }
    }

    fn watched_folders(&self) -> Vec<PathBuf> {
        let app = self.app.as_ref();
        app.map(probe::watched_folders).unwrap_or_default()
    }

    fn pending(&self) -> Vec<String> {
        let app = self.app.as_ref();
        app.map(|app| probe::pending(app, &self.shells))
            .unwrap_or_default()
    }

    fn wait_for_workers(&self, deadline: Instant) -> Result<(), String> {
        match &self.app {
            Some(app) => probe::wait_for_workers(app, &self.shells, deadline),
            None => Ok(()),
        }
    }

    fn give_up(&mut self, what: &str, why: &str) -> ! {
        let seen = self.look();
        let state = seen.probe.describe().join("\n");
        panic!(
            "waited {} s for {what}:\n{why}\n\nThe app's state:\n{state}\n\nOn screen:\n{:#?}",
            PATIENCE.as_secs(),
            seen.probe.texts
        );
    }

    /// What there is to see now, without drawing.
    fn look(&mut self) -> Seen {
        let app = self.app.as_ref();
        let mut characters = app.map_or_else(Characters::default, |app| {
            let (characters, font_size) = probe::terminal_characters(app);
            Characters::find(&self.ctx, &characters, font_size)
        });
        let mut pictures = Vec::new();
        let mut probe = Probe::default();
        if let Some(windows) = &self.windows {
            let windows = windows.borrow();
            for window in &windows.open {
                characters.set_atlas(window.drawn.atlas);
                pictures.push(Picture::of(&window.drawn.shapes, &characters));
            }
            probe = Probe::of(app, &windows);
        }
        let (drawn, texts): (Vec<_>, Vec<_>) =
            pictures.into_iter().map(|p| (p.lines, p.texts)).unzip();
        probe.texts = texts.iter().flatten().map(|t| t.text.clone()).collect();
        Seen {
            probe,
            drawn,
            texts,
            hidden: app.map(probe::hidden_state).unwrap_or_default(),
        }
    }

    /// The app's state, at rest.
    pub fn probe(&mut self) -> Probe {
        self.rest().probe.clone()
    }

    /// Writes down everything there is to see, once at rest, as a step of
    /// the recording.
    pub fn record(&mut self, step: &str) {
        self.rest();
        let seen = self.at_rest.take().expect("just came to rest");
        let shells = &self.shells;
        let typed = self
            .known_shells
            .iter()
            .map(|(pid, name)| (name.clone(), shells.take_received(*pid)))
            .collect();
        let mut windows = self.windows.as_ref().map(|w| w.borrow_mut());
        self.recorder
            .as_mut()
            .expect("the app was never started")
            .add(Step {
                name: step,
                probe: &seen.probe,
                drawn: seen.drawn.clone(),
                windows: windows.as_mut().map_or(&mut [], |w| w.open.as_mut_slice()),
                typed,
                asked: self.desktop.take_asked(),
                clipboard: self.desktop.text(),
            });
        drop(windows);
        self.at_rest = Some(seen);
    }

    /// The recording so far.
    pub(super) fn recording(&self) -> &str {
        self.recorder.as_ref().map_or("", Recorder::text)
    }

    // ── For the input and the shells ─────────────────────────────────────

    pub(super) fn windows(&self) -> std::cell::RefMut<'_, Windows> {
        self.windows
            .as_ref()
            .expect("the app has quit")
            .borrow_mut()
    }

    pub(super) fn zoom(&self) -> f32 {
        self.ctx.zoom_factor()
    }

    /// Something was done: whatever was seen before is out of date.
    pub(super) fn touch(&mut self) {
        self.at_rest = None;
    }

    /// Keeps the names of the shells running now, so that what they
    /// received is still written down once they are closed.
    pub(super) fn note_shells(&mut self) {
        let Some(app) = &self.app else {
            return;
        };
        for (session, pid) in probe::shells(app) {
            if self.known_shells.iter().any(|(known, _)| *known == pid) {
                continue;
            }
            let shell = self.shells.name(pid).unwrap_or_default();
            let mut name = format!("session {session} {shell}");
            if self.starts > 1 {
                // Sessions are numbered from 1 again.
                name += &format!(" of start {}", self.starts);
            }
            self.known_shells.push((pid, name));
        }
    }

    /// Prints `bytes` in the terminal of `session`, as a program would.
    pub fn shell_prints(&mut self, session: u32, bytes: &[u8]) {
        let pid = self.shell_of(session);
        self.shells.print(pid, bytes);
        self.touch();
    }

    /// Ends the shell of `session`, as `exit` does.
    pub fn shell_exits(&mut self, session: u32) {
        let pid = self.shell_of(session);
        self.note_shells();
        self.shells.exit(pid, 0);
        self.touch();
    }

    /// Types `command` into the focused terminal, which is that of
    /// `session`, runs it with Enter, and answers with `output` and a new
    /// prompt. The shell shows the command, as real ones do.
    pub fn run_command(&mut self, session: u32, command: &str, output: &str) {
        self.type_text(command);
        self.key(Modifiers::NONE, egui::Key::Enter);
        self.rest();
        let pid = self.shell_of(session);
        let prompt = self.shells.prompt(pid);
        let mut printed = format!("{command}\r\n{output}").into_bytes();
        printed.extend(prompt);
        self.shell_prints(session, &printed);
    }

    fn shell_of(&mut self, session: u32) -> u32 {
        self.rest_if_starting(session);
        let app = self.app.as_ref().expect("the app has quit");
        let mut shells = probe::shells(app).into_iter();
        let shell = shells.find(|(id, _)| *id == session);
        shell.unwrap_or_else(|| panic!("no session {session}")).1
    }

    /// A shell can only be told to print once it has started.
    fn rest_if_starting(&mut self, session: u32) {
        let app = self.app.as_ref().expect("the app has quit");
        let shell = probe::shells(app)
            .into_iter()
            .find(|(id, _)| *id == session);
        if shell.is_none_or(|(_, pid)| self.shells.name(pid).is_none()) {
            self.rest();
        }
    }
}

/// What eframe keeps for the app between two runs.
#[derive(Default)]
struct MemoryStorage(HashMap<String, String>);

impl eframe::Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}
