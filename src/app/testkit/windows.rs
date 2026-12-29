//! The windows of a scenario, without a window system: eframe's and
//! egui-winit's part, as far as the app can tell. Each window has a size and
//! place on one made-up screen, gets its input, and keeps what was last
//! drawn into it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use egui::{
    pos2, vec2, CursorIcon, Event, FullOutput, OutputCommand, Pos2, RawInput, Rect, Stroke, Vec2,
    ViewportBuilder, ViewportCommand, ViewportEvent, ViewportId, ViewportInfo,
};
use parking_lot::Mutex;

use super::fake_desktop::FakeDesktop;
use super::input_method::InputMethod;
use super::{carets, new_window};
use crate::os_cursor::ScreenUnit;

/// The made-up screen, larger than the main window.
const SCREEN: Vec2 = vec2(1920.0, 1080.0);
/// The main window's place and size on it (`run()` asks for the same size).
const MAIN_AT: Pos2 = pos2(100.0, 60.0);
const MAIN_SIZE: Vec2 = vec2(1280.0, 800.0);
/// How far each further window is placed from the one before.
const NEXT_WINDOW: Vec2 = vec2(40.0, 40.0);
/// A common graphics card's limit, and a common screen's frame time.
const MAX_TEXTURE_SIDE: usize = 8192;
const FRAME_TIME: f32 = 1.0 / 60.0;

/// What a window shows.
#[derive(Default)]
pub(super) struct Drawn {
    pub(super) shapes: Vec<egui::epaint::ClippedShape>,
    /// The font texture's size the shapes were made for.
    pub(super) atlas: [usize; 2],
    pub(super) cursor: CursorIcon,
    /// The cursor of the text box with the keyboard: where it is, or `None`
    /// inside while it is blinked off.
    pub(super) text_box_cursor: Option<Option<Rect>>,
}

pub(super) struct Window {
    pub(super) id: ViewportId,
    builder: ViewportBuilder,
    /// Place and size on the screen, in the screen's own points.
    pub(super) rect: Rect,
    /// `rect` to go back to from full screen or maximized.
    restored: Rect,
    pub(super) info: ViewportInfo,
    pub(super) events: Vec<Event>,
    pub(super) hovered_files: Vec<egui::HoveredFile>,
    pub(super) dropped_files: Vec<std::sync::Arc<dyn egui::DroppedFile + Send + Sync>>,
    pub(super) drawn: Drawn,
    pub(super) input_method: InputMethod,
    /// How the text box with the keyboard draws its cursor, in this frame.
    text_box_cursor: Option<Stroke>,
    /// How long after the last frame the app wants the next one.
    pub(super) next_frame: Duration,
    /// What the app asked of the window since the last recorded step.
    pub(super) commands: Vec<String>,
    /// The window manager decides its size, as a tiling one does: what the
    /// app asks for is not done.
    pub(super) tiled: bool,
}

impl Window {
    fn new(
        id: ViewportId,
        parent: Option<ViewportId>,
        builder: ViewportBuilder,
        at: Pos2,
        scale: f32,
    ) -> Self {
        let size = builder.inner_size.unwrap_or(MAIN_SIZE);
        let rect = Rect::from_min_size(builder.position.unwrap_or(at), size);
        let info = ViewportInfo {
            parent,
            title: Some(builder.title.clone().unwrap_or_default()),
            native_pixels_per_point: Some(scale),
            minimized: Some(false),
            maximized: Some(false),
            fullscreen: Some(false),
            focused: Some(false),
            occluded: Some(false),
            ..Default::default()
        };
        Window {
            id,
            builder,
            rect,
            restored: rect,
            info,
            events: Vec::new(),
            hovered_files: Vec::new(),
            dropped_files: Vec::new(),
            drawn: Drawn::default(),
            input_method: InputMethod::default(),
            text_box_cursor: None,
            next_frame: Duration::MAX,
            commands: Vec::new(),
            tiled: false,
        }
    }

    pub(super) fn title(&self) -> &str {
        self.info.title.as_deref().unwrap_or_default()
    }

    pub(super) fn resize(&mut self, size: Vec2) {
        self.rect = Rect::from_min_size(self.rect.min, size);
        self.restored = self.rect;
    }

    fn fill_screen(&mut self, fill: bool) {
        if fill {
            self.rect = Rect::from_min_size(Pos2::ZERO, SCREEN);
        } else {
            self.rect = self.restored;
        }
    }
}

/// Every open window, the main one first, then in the order they opened.
pub(super) struct Windows {
    pub(super) open: Vec<Window>,
    focused: ViewportId,
    desktop: FakeDesktop,
    /// Pixels to a point.
    scale: f32,
    /// egui's own: the app asks for sizes in points of it.
    zoom: f32,
    started: Instant,
    /// The main window's last frame asked to cancel a close.
    close_cancelled: bool,
}

pub(super) type SharedWindows = Rc<RefCell<Windows>>;

impl Windows {
    /// The main window, open and focused, on `ctx`. Windows the app opens
    /// from then on are drawn here too.
    pub(super) fn open_main(
        ctx: &egui::Context,
        desktop: FakeDesktop,
        scale: f32,
        size: Option<Vec2>,
    ) -> SharedWindows {
        let builder = ViewportBuilder::default()
            .with_title(crate::APP_NAME)
            .with_inner_size(size.unwrap_or(MAIN_SIZE));
        let main = Window::new(ViewportId::ROOT, None, builder, MAIN_AT, scale);
        let windows = Rc::new(RefCell::new(Windows {
            open: vec![main],
            focused: ViewportId::ROOT,
            desktop,
            scale,
            started: crate::clock::now(),
            zoom: 1.0,
            close_cancelled: false,
        }));
        windows.borrow_mut().open[0].info.focused = Some(true);
        *SCREEN_SCALE.lock() = scale;

        ctx.set_embed_viewports(false);
        let shared = Rc::downgrade(&windows);
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            if let Some(windows) = shared.upgrade() {
                draw_immediately(&windows, ctx, viewport);
            }
        });
        windows
    }

    fn find(&mut self, id: ViewportId) -> Option<&mut Window> {
        self.open.iter_mut().find(|w| w.id == id)
    }

    pub(super) fn focused_index(&self) -> usize {
        let id = self.focused;
        self.open.iter().position(|w| w.id == id).unwrap_or(0)
    }

    pub(super) fn focused(&mut self) -> &mut Window {
        let at = self.focused_index();
        &mut self.open[at]
    }

    /// Gives the keyboard and pointer to the window `id`, as a click on it
    /// or the system does.
    pub(super) fn focus(&mut self, id: ViewportId) {
        if self.focused == id {
            return;
        }
        let before = self.focused();
        before.info.focused = Some(false);
        before
            .events
            .extend([Event::PointerGone, Event::WindowFocused(false)]);
        self.focused = id;
        let after = self.focused();
        after.info.focused = Some(true);
        after.events.push(Event::WindowFocused(true));
        put_pointer_on_screen(None);
    }

    /// The next frame's input for the window `id`.
    pub(super) fn take_input(&mut self, id: ViewportId, zoom: f32) -> RawInput {
        for window in &mut self.open {
            let shown = Rect::from_min_max(
                (window.rect.min.to_vec2() / zoom).to_pos2(),
                (window.rect.max.to_vec2() / zoom).to_pos2(),
            );
            // A minimized window has no place of its own, as on macOS.
            let there = window.info.minimized != Some(true);
            window.info.inner_rect = there.then_some(shown);
            window.info.outer_rect = there.then_some(shown);
            window.info.monitor_size = Some(SCREEN / zoom);
        }
        let viewports = self.open.iter().map(|w| (w.id, w.info.clone())).collect();
        let time = crate::clock::elapsed(self.started).as_secs_f64();
        let focused = self.focused == id;
        let window = self.find(id).expect("the window is open");
        RawInput {
            viewport_id: id,
            viewports,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, window.rect.size() / zoom)),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(time),
            predicted_dt: FRAME_TIME,
            events: std::mem::take(&mut window.events),
            hovered_files: window.hovered_files.clone(),
            dropped_files: std::mem::take(&mut window.dropped_files),
            focused,
            system_theme: Some(egui::Theme::Dark),
            ..Default::default()
        }
    }

    /// Puts the input of a frame that was not drawn back, ahead of what comes.
    pub(super) fn bring_back(&mut self, input: RawInput) {
        let window = self.find(input.viewport_id).expect("the window is open");
        window.events.splice(0..0, input.events);
        window.dropped_files.splice(0..0, input.dropped_files);
    }

    /// At the end of a window's frame, while it is still being drawn.
    pub(super) fn note_text_box_cursor(&mut self, ctx: &egui::Context) {
        let id = ctx.viewport_id();
        if let Some(window) = self.find(id) {
            window.text_box_cursor = carets::text_box_cursor(ctx);
        }
    }

    /// Takes in what a frame of the window `id` gave.
    pub(super) fn after_frame(&mut self, ctx: &egui::Context, id: ViewportId, output: FullOutput) {
        self.zoom = ctx.zoom_factor();
        let FullOutput {
            platform_output,
            mut textures_delta,
            shapes,
            viewport_output,
            ..
        } = output;
        // No graphics card to send them to; egui insists they are taken.
        textures_delta.clear();
        for command in platform_output.commands {
            match command {
                OutputCommand::CopyText(text) => self.desktop.copy(text),
                OutputCommand::OpenUrl(url) => self.desktop.note(format!("open {}", url.url)),
                OutputCommand::CopyImage(image) => {
                    let [w, h] = image.size;
                    self.desktop.note(format!("copy an image of {w} × {h}"));
                }
                OutputCommand::TextSelectionSettled(_) => {}
            }
        }
        if let Some(window) = self.find(id) {
            window.info.events.clear();
            window
                .input_method
                .after_frame(platform_output.ime.as_ref());
            let cursor = window.text_box_cursor.take();
            window.drawn = Drawn {
                text_box_cursor: cursor.map(|cursor| carets::find(&shapes, cursor)),
                shapes,
                atlas: ctx.fonts(|fonts| fonts.font_image_size()),
                cursor: platform_output.cursor_icon,
            };
        }
        for (id, output) in viewport_output {
            let changes = self.open_or_update(id, output.parent, output.builder);
            for command in changes.into_iter().chain(output.commands) {
                self.run_command(id, command);
            }
            if let Some(window) = self.find(id) {
                window.next_frame = output.repaint_delay;
            }
        }
    }

    /// Closes the windows the main window's frame no longer showed.
    pub(super) fn keep_only(&mut self, shown: &[ViewportId]) {
        self.open.retain(|w| shown.contains(&w.id));
        if !shown.contains(&self.focused) {
            self.focused = ViewportId::ROOT;
            let main = self.focused();
            main.info.focused = Some(true);
            main.events.push(Event::WindowFocused(true));
        }
    }

    /// Whether the last frame asked to keep the main window open.
    pub(super) fn take_close_cancelled(&mut self) -> bool {
        std::mem::take(&mut self.close_cancelled)
    }

    /// A window seen for the first time opens and takes the focus.
    fn open_or_update(
        &mut self,
        id: ViewportId,
        parent: ViewportId,
        builder: ViewportBuilder,
    ) -> Vec<ViewportCommand> {
        if let Some(window) = self.find(id) {
            return window.builder.patch(builder).0;
        }
        let at = self.open.last().map_or(MAIN_AT, |w| w.rect.min) + NEXT_WINDOW;
        let opened = new_window::describe(&builder);
        let mut window = Window::new(id, Some(parent), builder, at, self.scale);
        window.resize(window.rect.size() * self.zoom);
        window.commands.push(opened);
        self.open.push(window);
        self.focus(id);
        Vec::new()
    }

    fn run_command(&mut self, id: ViewportId, command: ViewportCommand) {
        if command == ViewportCommand::Focus {
            self.focus(id);
        }
        // eframe asks only the main window's frame whether to stay open.
        if id == ViewportId::ROOT && command == ViewportCommand::CancelClose {
            self.close_cancelled = true;
        }
        let (clipboard, zoom) = (self.desktop.text(), self.zoom);
        let Some(window) = self.find(id) else {
            return;
        };
        window.commands.push(format!("{command:?}"));
        match command {
            ViewportCommand::Close => window.info.events.push(ViewportEvent::Close),
            ViewportCommand::Title(title) => window.info.title = Some(title),
            ViewportCommand::InnerSize(size) => {
                if !window.tiled {
                    window.resize(size * zoom);
                }
            }
            ViewportCommand::OuterPosition(at) => {
                window.rect = Rect::from_min_size(at * zoom, window.rect.size());
                window.restored = window.rect;
            }
            ViewportCommand::Maximized(on) => {
                window.info.maximized = Some(on);
                window.fill_screen(on);
            }
            ViewportCommand::Fullscreen(on) => {
                window.info.fullscreen = Some(on);
                window.fill_screen(on || window.info.maximized == Some(true));
            }
            ViewportCommand::RequestCut => window.events.push(Event::Cut),
            ViewportCommand::RequestCopy => window.events.push(Event::Copy),
            ViewportCommand::RequestPaste => window.events.push(Event::Paste(clipboard)),
            // Written down only: a minimized window would not be drawn.
            _ => {}
        }
    }
}

/// Draws a window inside the frame of another, as eframe does. Nothing is
/// borrowed while the app draws: it may open another window in turn.
fn draw_immediately(
    windows: &SharedWindows,
    ctx: &egui::Context,
    viewport: egui::ImmediateViewport<'_>,
) {
    let egui::ImmediateViewport {
        ids,
        builder,
        mut viewport_ui_cb,
    } = viewport;
    let input = {
        let mut windows = windows.borrow_mut();
        for change in windows.open_or_update(ids.this, ids.parent, builder) {
            windows.run_command(ids.this, change);
        }
        windows.take_input(ids.this, ctx.zoom_factor())
    };
    let output = ctx.run_ui(input, |ui| {
        viewport_ui_cb(ui);
        windows.borrow_mut().note_text_box_cursor(ui.ctx());
    });
    windows.borrow_mut().after_frame(ctx, ids.this, output);
}

// ── The pointer as the system reports it ─────────────────────────────────────

static POINTER: Mutex<Option<Pos2>> = Mutex::new(None);
static SCREEN_SCALE: Mutex<f32> = Mutex::new(1.0);

pub(super) fn put_pointer_on_screen(at: Option<Pos2>) {
    *POINTER.lock() = at;
}

/// As each system gives it: macOS in points, the others in pixels.
pub(super) fn pointer_on_screen() -> Option<(f64, f64, ScreenUnit)> {
    let (unit, scale) = if cfg!(target_os = "macos") {
        (ScreenUnit::Points, 1.0)
    } else {
        (ScreenUnit::Pixels, *SCREEN_SCALE.lock())
    };
    let at = (*POINTER.lock())? * scale;
    Some((at.x.into(), at.y.into(), unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_main_window_can_refuse_to_close() {
        let ctx = egui::Context::default();
        let windows = Windows::open_main(&ctx, FakeDesktop::default(), 1.0, None);
        let mut windows = windows.borrow_mut();
        let further = ViewportId::from_hash_of("further");
        windows.open_or_update(further, ViewportId::ROOT, ViewportBuilder::default());

        windows.run_command(further, ViewportCommand::CancelClose);
        assert!(!windows.take_close_cancelled());
        windows.run_command(ViewportId::ROOT, ViewportCommand::CancelClose);
        assert!(windows.take_close_cancelled());
        assert!(!windows.take_close_cancelled(), "once");
    }

    #[test]
    fn a_window_opens_with_what_the_app_set() {
        let ctx = egui::Context::default();
        let windows = Windows::open_main(&ctx, FakeDesktop::default(), 2.0, None);
        let mut windows = windows.borrow_mut();
        let further = ViewportId::from_hash_of("further");
        let builder = ViewportBuilder::default().with_resizable(false);
        windows.open_or_update(further, ViewportId::ROOT, builder.clone());
        // Only when it opens, not with every frame.
        windows.open_or_update(further, ViewportId::ROOT, builder);
        let window = windows.find(further).unwrap();
        assert_eq!(window.commands, ["opened with resizable false"]);
        assert_eq!(window.info.native_pixels_per_point, Some(2.0));
    }
}
