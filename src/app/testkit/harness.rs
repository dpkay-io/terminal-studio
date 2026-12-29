//! Runs the app the way eframe does, one frame at a time. [`super::rest`]
//! knows when it has come to rest, [`super::input`] is the person using it.

use std::collections::HashMap;
use std::time::Duration;

use eframe::App as _;
use egui::{Modifiers, Pos2, Vec2, ViewportId};

use super::carets;
use super::drawing::{DrawnText, Picture};
use super::fake_desktop::FakeDesktop;
use super::features;
use super::file_reports::FileReports;
use super::files::FileWatch;
use super::meter::{self, Cost};
use super::probe::{self, Probe};
use super::recorder::{Recorder, Step};
use super::repaints::{self, LastFrame};
use super::scratch::Places;
use super::set_up::SetUp;
use super::shell_link::ShellLink;
use super::terminal_drawing::Characters;
use super::turns;
use super::windows::{SharedWindows, Windows};
use crate::app::App;

/// Between two frames, at 60 a second.
pub(super) const FRAME: Duration = Duration::from_millis(16);
/// Where eframe keeps egui's memory from one run to the next.
const EGUI_MEMORY: &str = "egui";

/// The app, running, and everything around it.
pub struct Harness {
    ctx: egui::Context,
    frame: eframe::Frame,
    pub(super) app: Option<App>,
    pub(super) set_up: SetUp,
    /// Pixels to a point, on the one screen there is.
    pub(super) screen_scale: f32,
    /// The main window's size when it opens, if not its usual one.
    pub(super) opening_size: Option<Vec2>,
    /// `PATH` as it was before the shells were broken.
    pub(super) path_with_shells: Option<std::ffi::OsString>,
    pub(super) places: Places,
    storage: MemoryStorage,
    windows: Option<SharedWindows>,
    pub(super) file_reports: FileReports,
    pub(super) desktop: FakeDesktop,
    pub(super) shells: ShellLink,
    pub(super) last_frame: LastFrame,
    recorder: Option<Recorder>,
    /// Every shell seen: process id and name, in the order of their sessions.
    pub(super) known_shells: Vec<(u32, String)>,
    /// How often the app was started.
    pub(super) starts: u32,
    /// What is held down, and where the pointer is in the focused window.
    pub(super) modifiers: Modifiers,
    pub(super) pointer: Option<Pos2>,
    /// What there is to see, while nothing has happened since it was looked.
    pub(super) at_rest: Option<Seen>,
    /// What every frame's main window must show ([`Harness::watch_frames`]),
    /// and how many frames have been asked about it.
    pub(super) watch: Option<FrameCheck>,
    pub(super) watched: u32,
}

/// Whether the texts of one frame of the main window are as they should be.
pub(super) type FrameCheck = fn(&[DrawnText]) -> bool;

/// One look at the app.
pub(super) struct Seen {
    pub(super) probe: Probe,
    /// By window: its lines for the recording, and the texts in it.
    pub(super) drawn: Vec<Vec<String>>,
    pub(super) texts: Vec<Vec<DrawnText>>,
    /// How long after its last frame each window wants the next one.
    pub(super) next_frames: Vec<Duration>,
    /// A blinking cursor is just not shown.
    pub(super) cursor_is_hidden: bool,
    /// What no recording shows but leads to more work.
    hidden: String,
}

impl Seen {
    pub(super) fn same(&self, other: &Seen) -> bool {
        self.drawn == other.drawn
            && self.next_frames == other.next_frames
            && self.hidden == other.hidden
            && self.probe.describe() == other.probe.describe()
    }
}

/// Also when the scenario fails: the app still waits for its threads then.
impl Drop for Harness {
    fn drop(&mut self) {
        turns::end();
    }
}

impl Harness {
    pub(super) fn new(places: Places, desktop: FakeDesktop) -> std::io::Result<Harness> {
        Ok(Harness {
            ctx: egui::Context::default(),
            frame: eframe::Frame::_new_kittest(),
            app: None,
            set_up: SetUp::default(),
            screen_scale: 1.0,
            opening_size: None,
            path_with_shells: None,
            places,
            storage: MemoryStorage::default(),
            windows: None,
            file_reports: FileReports::default(),
            desktop,
            shells: ShellLink::listen()?,
            last_frame: LastFrame::default(),
            recorder: None,
            known_shells: Vec::new(),
            starts: 0,
            modifiers: Modifiers::NONE,
            pointer: None,
            at_rest: None,
            watch: None,
            watched: 0,
        })
    }

    /// Starts the app on what was set up. Files changed by it are recorded
    /// from here on.
    pub fn start(&mut self) {
        assert!(self.recorder.is_none(), "already started: use `restart`");
        self.write_set_up().expect("the set-up can't be written");
        let files = FileWatch::start(&self.places);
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

    /// Starts the app again after it has quit.
    pub fn open_again(&mut self) {
        assert!(self.app.is_none(), "the app is running: use `restart`");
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
        repaints::listen(&ctx);
        turns::begin();
        crate::app_files::forget_all();
        self.last_frame = LastFrame::default();
        let windows = Windows::open_main(
            &ctx,
            self.desktop.clone(),
            self.screen_scale,
            self.opening_size,
        );
        self.windows = Some(windows);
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
        turns::end(); // it waits for its threads
        if app.persist_egui_memory() {
            self.ctx
                .memory(|memory| eframe::set_value(&mut self.storage, EGUI_MEMORY, memory));
        }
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
        self.let_pass(by);
        self.at_rest = None;
        self.draw();
    }

    /// What eframe does for one frame: the app's part, and what that
    /// cost. `None` when there is no app, or this frame closed it.
    pub(super) fn app_frame(&mut self) -> Option<Cost> {
        let (Some(app), Some(windows)) = (&mut self.app, &self.windows) else {
            return None;
        };
        let (ctx, frame) = (&self.ctx, &mut self.frame);
        let mut input = windows
            .borrow_mut()
            .take_input(ViewportId::ROOT, ctx.zoom_factor());
        let ((close_asked, output), cost) = meter::measure(|| {
            app.raw_input_hook(ctx, &mut input);
            let close_asked = input.viewport().close_requested();
            let output = ctx.run_ui(input, |ui| {
                app.logic(ui.ctx(), frame);
                app.ui(ui, frame);
                windows.borrow_mut().note_text_box_cursor(ui.ctx());
            });
            (close_asked, output)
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
            return None;
        }
        if let Some(app) = &self.app {
            features::on_screen(app);
            probe::follow_sizes(app);
        }
        Some(cost)
    }

    /// What eframe does in a frame's place while the main window is hidden:
    /// the app's work goes on, its input is kept for when it is drawn.
    pub fn hidden_frame(&mut self) {
        self.let_pass(FRAME);
        self.at_rest = None;
        let (Some(app), Some(windows)) = (&mut self.app, &self.windows) else {
            return;
        };
        let (ctx, frame) = (&self.ctx, &mut self.frame);
        let mut windows = windows.borrow_mut();
        let mut input = windows.take_input(ViewportId::ROOT, ctx.zoom_factor());
        app.raw_input_hook(ctx, &mut input);
        let output = ctx.run_logic(&input, |ctx| app.logic(ctx, frame));
        assert!(output.viewport_commands.is_empty(), "not carried out here");
        windows.bring_back(input);
    }

    /// Draws one frame, at this moment, and looks at what it shows.
    pub(super) fn draw(&mut self) {
        if self.app_frame().is_none() {
            return;
        }
        let pictures = self.pictures();
        if let (Some(check), Some(main)) = (self.watch, pictures.first()) {
            self.watched += 1;
            assert!(
                check(&main.texts),
                "frame {} is not as every frame should be:\n{:#?}",
                self.watched,
                main.lines
            );
        }
        let pictures = pictures.into_iter().map(|p| p.lines).collect();
        let next = self.next_frames().into_iter().min().unwrap_or_default();
        self.last_frame.follow(&pictures, next);
    }

    // ── Looking and recording ────────────────────────────────────────────

    /// What each window shows now, without drawing.
    fn pictures(&self) -> Vec<Picture> {
        let mut characters = self.app.as_ref().map_or_else(Characters::default, |app| {
            let (characters, font_size) = probe::terminal_characters(app);
            Characters::find(&self.ctx, &characters, font_size)
        });
        let mut pictures = Vec::new();
        if let Some(windows) = &self.windows {
            for window in &windows.borrow().open {
                characters.set_atlas(window.drawn.atlas);
                pictures.push(Picture::of(&window.drawn.shapes, &characters));
            }
        }
        pictures
    }

    /// How long after its last frame each window wants the next one.
    fn next_frames(&self) -> Vec<Duration> {
        self.windows.as_ref().map_or_else(Vec::new, |windows| {
            let open = &windows.borrow().open;
            open.iter().map(|w| w.next_frame).collect()
        })
    }

    /// Everything there is to see now, without drawing.
    pub(super) fn look(&mut self) -> Seen {
        let pictures = self.pictures().into_iter();
        let (drawn, texts): (Vec<_>, Vec<_>) = pictures.map(|p| (p.lines, p.texts)).unzip();
        let app = self.app.as_ref();
        let mut probe = Probe::default();
        let mut cursor_is_hidden = false;
        if let Some(windows) = &self.windows {
            let windows = windows.borrow();
            probe = Probe::of(app, &windows);
            let drawn = &windows.open[windows.focused_index()].drawn;
            probe.cursor = drawn.text_box_cursor.flatten().or_else(|| {
                let color = probe::terminal_cursor_color();
                carets::find_box(&drawn.shapes, color)
            });
            cursor_is_hidden = drawn.text_box_cursor == Some(None)
                || app.is_some_and(probe::terminal_cursor_is_hidden);
        }
        probe.texts = texts.iter().flatten().map(|t| t.text.clone()).collect();
        Seen {
            probe,
            drawn,
            texts,
            next_frames: self.next_frames(),
            cursor_is_hidden,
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
        self.write_down(step, &seen);
        self.at_rest = Some(seen);
    }

    /// Writes down what the very next frame draws, a sixtieth of a second
    /// after the last one, without waiting for anything: for what shows only
    /// until the app has come to rest. Only what is drawn: everything else
    /// is still under way, and comes with the next step.
    pub fn record_frame(&mut self, step: &str) {
        self.frame();
        let drawn = self.pictures().into_iter().map(|p| p.lines).collect();
        let windows = self.windows.as_ref().map(|w| w.borrow());
        let windows = windows.as_ref().map_or(&[][..], |w| w.open.as_slice());
        self.recorder
            .as_mut()
            .expect("the app was never started")
            .add_frame(step, drawn, windows);
    }

    /// Writes down two steps around the moment `wait` is over, counted from
    /// the last frame: everything done by then a millisecond before it, and
    /// what has happened once it is over. Nothing else goes by.
    pub fn record_around(&mut self, step: &str, wait: Duration) {
        const JUST_BEFORE: Duration = Duration::from_millis(1);
        self.settle_now(step);
        let before = wait.checked_sub(JUST_BEFORE).expect("a longer wait");
        for (by, when) in [(before, "just before"), (JUST_BEFORE, "just after")] {
            self.let_pass(by);
            let seen = self.settle_now(step);
            let ms = wait.as_millis();
            self.note_shells();
            self.write_down(&format!("{step}: {when} {ms} ms"), &seen);
        }
        self.at_rest = None;
    }

    /// A step that is `lines` under the heading `section`, once at rest.
    pub(super) fn record_lines(&mut self, step: &str, section: &str, lines: Vec<String>) {
        self.rest();
        let drawn = self.at_rest.as_ref().expect("just looked").drawn.clone();
        self.recorder
            .as_mut()
            .expect("the app was never started")
            .add_lines(step, section, lines, drawn);
    }

    fn write_down(&mut self, step: &str, seen: &Seen) {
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

    pub(super) fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    pub(super) fn zoom(&self) -> f32 {
        self.ctx.zoom_factor()
    }

    /// Something was done to the app that draws its next frame.
    pub(super) fn touch(&mut self) {
        self.look_again();
        self.last_frame.excuse();
    }

    /// Something was done around the app, which has to notice by itself.
    pub(super) fn look_again(&mut self) {
        self.at_rest = None;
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
