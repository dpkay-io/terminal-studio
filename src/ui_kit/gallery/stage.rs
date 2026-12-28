//! A specimen alone in a window of its own, brought to its state by a test
//! pointer, frame by frame.

use egui::{pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect};

use super::{specimen_ui, Page, Pose};

/// The window each specimen is recorded in.
const SPECIMEN_WINDOW: egui::Vec2 = vec2(480.0, 320.0);
/// The time of each frame, and how many follow a pose: fades are over and a
/// tooltip is up.
const FRAME_S: f32 = 0.15;
const SETTLE_FRAMES: usize = 8;
/// While a button is held: egui takes one held for 0.8 s as no click, and
/// draws it as at rest.
const HELD_FRAMES: usize = 3;
/// How far a dragged specimen is moved.
const DRAGGED: egui::Vec2 = vec2(24.0, 0.0);
/// How far the wheel is turned: past the end of what is shown here.
const WHEELED: egui::Vec2 = vec2(-400.0, 0.0);
/// The most frames waited for what `done` asks: a text cursor blinks once a
/// second.
const MOST_WAITED: u32 = 12;
/// What a frame drew of the specimen `index` of `page` brought to the pose
/// `how`, once it has come to rest. `style` sets up the window's egui, `last`
/// is run at the end of each frame, and frames go on until `done` with what
/// it gave and the frame.
pub(crate) fn posed<T>(
    page: &Page,
    index: usize,
    how: Pose,
    style: fn(&egui::Context),
    mut last: impl FnMut(&egui::Context) -> T,
    done: impl Fn(&T, &egui::FullOutput) -> bool,
) -> egui::FullOutput {
    let mut stage = Stage::new(1.0, style);
    let widget = std::cell::Cell::new(None);
    let ended = std::cell::RefCell::new(None);
    let mut draw = |ui: &mut egui::Ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let response = specimen_ui(ui, page, index);
            widget.set(Some((response.rect, response.id)));
        });
        ended.replace(Some(last(ui.ctx())));
    };
    stage.frame(Vec::new(), &mut draw);
    let (rect, id) = widget.get().expect("a frame drew the specimen");
    pose(&mut stage, how, rect, id, &mut draw);
    let frames = match how {
        Pose::Press | Pose::Drag => HELD_FRAMES,
        _ => SETTLE_FRAMES,
    };
    let mut output = stage.frame(Vec::new(), &mut draw);
    for _ in 0..frames {
        output = stage.frame(Vec::new(), &mut draw);
    }
    for _ in 0..MOST_WAITED {
        if done(ended.borrow().as_ref().expect("a frame ran"), &output) {
            return output;
        }
        output = stage.frame(Vec::new(), &mut draw);
    }
    panic!(
        "{} {index} never came to show what was waited for",
        page.name
    );
}

/// Does to the widget at `rect` what its pose asks.
fn pose(
    stage: &mut Stage,
    pose: Pose,
    rect: Rect,
    id: egui::Id,
    draw: &mut impl FnMut(&mut egui::Ui),
) {
    let at = rect.center();
    let button = |button, pressed, pos: Pos2| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let primary = |pressed| button(PointerButton::Primary, pressed, at);
    let moved = Event::PointerMoved(at);
    let events = match pose {
        Pose::Rest => Vec::new(),
        Pose::Hover => vec![moved],
        Pose::Press => vec![moved, primary(true)],
        Pose::Drag => {
            stage.frame(vec![moved, primary(true)], &mut *draw);
            vec![Event::PointerMoved(at + DRAGGED)]
        }
        Pose::Click => vec![moved, primary(true), primary(false)],
        Pose::RightClick => {
            let secondary = |pressed| button(PointerButton::Secondary, pressed, at);
            vec![moved, secondary(true), secondary(false)]
        }
        Pose::Focus => {
            stage.ctx.memory_mut(|m| m.request_focus(id));
            Vec::new()
        }
        Pose::Wheel => vec![
            moved,
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: WHEELED,
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
            },
        ],
    };
    stage.frame(events, draw);
}

/// A window of its own, whose clock moves a step a frame.
pub(crate) struct Stage {
    ctx: egui::Context,
    pixels_per_point: f32,
    frames: u32,
}

impl Stage {
    pub(crate) fn new(pixels_per_point: f32, style: fn(&egui::Context)) -> Stage {
        let ctx = egui::Context::default();
        style(&ctx);
        Stage {
            ctx,
            pixels_per_point,
            frames: 0,
        }
    }

    pub(crate) fn frame(
        &mut self,
        events: Vec<Event>,
        draw: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        self.frames += 1;
        let mut input = egui::RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), SPECIMEN_WINDOW)),
            time: Some(f64::from(FRAME_S) * f64::from(self.frames)),
            predicted_dt: FRAME_S,
            focused: true,
            ..Default::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(self.pixels_per_point);
        let mut output = self.ctx.run_ui(input, draw);
        // There is no renderer; epaint asserts they are not dropped unapplied.
        output.textures_delta.clear();
        output
    }
}
