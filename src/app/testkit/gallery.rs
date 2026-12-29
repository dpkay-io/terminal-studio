//! The component gallery (`ui_kit/gallery`) with the app's fonts and style:
//! the window of `cargo run --example gallery`, and its recordings. No app is
//! started for those: each specimen is drawn alone, brought to its state by a
//! test pointer, and written down as the scenarios write what is drawn. Each
//! component has a recording of its own, so a new one changes no other.

use super::carets;
use super::colours;
#[cfg(test)]
use super::colours::Shown;
use super::drawing::Picture;
use super::terminal_drawing::Characters;
use super::{Area, Play, Scenario};
use crate::app::ui::focus_ring::show_focus_ring;
use crate::app::{fonts, state};
use crate::theme::{self, ThemeId};
use crate::ui_kit::gallery::{stage, Gallery, Page, Pose, PAGES};

const TITLE: &str = "Terminal Studio components";
const WINDOW: [f32; 2] = [800.0, 640.0];

/// Opens the gallery's window, until it is closed.
pub fn gallery() -> Result<(), String> {
    fonts::prefetch();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(WINDOW),
        renderer: crate::renderer_choice::renderers_to_try(None)[0],
        wgpu_options: crate::renderer_choice::wgpu_options(),
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts::definitions());
            style(&cc.egui_ctx);
            Ok(Box::new(Window(Gallery::default())))
        }),
    )
    .map_err(|e| e.to_string())
}

/// How the app sets up egui, its fonts aside.
fn style(ctx: &egui::Context) {
    state::limit_ui_passes(ctx);
    state::apply_theme_visuals(ctx);
}

struct Window(Gallery);

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        window_frame(&mut self.0, ui);
    }
}

/// One frame of the window, ringed as the app's windows are around what Tab
/// reaches.
fn window_frame(gallery: &mut Gallery, ui: &mut egui::Ui) {
    if gallery.show(ui) {
        state::apply_theme_visuals(ui.ctx());
    }
    show_focus_ring(ui.ctx(), None);
}

// ── Recordings ───────────────────────────────────────────────────────────────

/// A recording per page.
pub(super) fn scenarios() -> Vec<Scenario> {
    let scenario = |page: &&Page| Scenario {
        name: page.name,
        area: Area::Components,
        run: Play::Alone(record),
    };
    PAGES.iter().map(scenario).collect()
}

/// Each specimen of the page `name` as it is drawn in the default theme,
/// then what differs from that, in colour, in each other theme.
fn record(name: &'static str) -> String {
    let page = PAGES.iter().find(|page| page.name == name);
    let page = page.expect("a scenario is named after its page");
    let mut drawn = in_each_theme(theme::set_theme, || {
        let all = 0..page.specimens.len();
        all.map(|index| drawn(page, index)).collect::<Vec<_>>()
    })
    .into_iter();
    let (_, default) = drawn.next().expect("the first theme");
    let mut recording = String::new();
    for (index, specimen) in page.specimens.iter().enumerate() {
        add(&mut recording, index, specimen.state, &default[index]);
    }
    let default = default.concat();
    for (id, lines) in drawn {
        let differs = colours::differences(&default, &lines.concat());
        recording += &format!("== colours in {}\n", id.name());
        for line in differs {
            recording += &line;
            recording.push('\n');
        }
    }
    recording
}

fn add(recording: &mut String, index: usize, state: &str, lines: &[String]) {
    *recording += &format!("== {}. {state}\n", index + 1);
    for line in lines {
        *recording += line;
        recording.push('\n');
    }
}

/// What `draw` gives in each theme, the default one first. `set` picks a
/// theme; the default is picked again however this ends.
fn in_each_theme<T>(set: fn(ThemeId), mut draw: impl FnMut() -> T) -> Vec<(ThemeId, T)> {
    struct Back(fn(ThemeId));
    impl Drop for Back {
        fn drop(&mut self) {
            (self.0)(ThemeId::ALL[0]);
        }
    }
    let _back = Back(set);
    let each = |&id: &ThemeId| {
        set(id);
        (id, draw())
    };
    ThemeId::ALL.iter().map(each).collect()
}

/// The lines of the specimen `index` of `page`, once its pose has come to
/// rest.
fn drawn(page: &Page, index: usize) -> Vec<String> {
    lines(&posed(page, index, page.specimens[index].pose))
}

/// The specimen brought to the pose `how`, with the app's ring around what has
/// the keyboard, and its text cursor shown where a text box has it: as the
/// scenarios, which wait for a blink's other half (`carets.rs`).
fn posed(page: &Page, index: usize, how: Pose) -> egui::FullOutput {
    let finish = |ctx: &egui::Context| {
        show_focus_ring(ctx, None);
        carets::text_box_cursor(ctx)
    };
    let shown = |cursor: &Option<egui::Stroke>, output: &egui::FullOutput| {
        cursor.is_none_or(|cursor| carets::find(&output.shapes, cursor).is_some())
    };
    stage::posed(page, index, how, style, finish, shown)
}

fn lines(output: &egui::FullOutput) -> Vec<String> {
    let mut lines = Vec::new();
    let cursor = output.platform_output.cursor_icon;
    if cursor != egui::CursorIcon::Default {
        lines.push(format!("pointer {cursor:?}"));
    }
    let picture = Picture::of(&output.shapes, &Characters::default());
    lines.extend(picture.lines);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::in_theme;
    use std::cell::Cell;

    /// The one-sign marks, which are icons: 3:1 is what they are held to.
    const MARKS: [&str; 4] = ["\u{2039}", "\u{203a}", "\u{2699}", "\u{1f441}"];
    const CONTRAST_ICON: f32 = 3.0;

    /// The width of the ring of `focus_ring.rs`.
    const RING_W: f32 = 1.5;

    /// Faint today (bugs.md): a colour picked for the plain button's fill at
    /// rest, on the fill it has while hovered or focused. By page, the state
    /// its specimens' names start with and the word; then each theme's ratio.
    type Faint = (
        &'static str,
        &'static str,
        &'static str,
        &'static [(&'static str, f32)],
    );
    const KNOWN: [Faint; 2] = [
        (
            "accent_button",
            "small",
            "+",
            &[
                ("SolarizedDark", 3.90),
                ("OneDark", 4.44),
                ("SolarizedLight", 4.10),
            ],
        ),
        (
            "plain_buttons",
            "danger outline",
            "Delete",
            &[
                ("CatppuccinMocha", 4.48),
                ("Dracula", 4.15),
                ("SolarizedDark", 3.79),
                ("GruvboxDark", 4.24),
                ("TokyoNight", 4.08),
                ("OneDark", 4.16),
                ("Monokai", 4.30),
                ("GitHubDark", 3.82),
            ],
        ),
    ];

    /// `KNOWN` as the lines the test writes, in the order it meets them.
    fn known() -> Vec<String> {
        let mut lines = Vec::new();
        for &id in ThemeId::ALL {
            let name = format!("{id:?}");
            for (page, start, word, themes) in KNOWN {
                for (_, ratio) in themes.iter().filter(|(theme, _)| *theme == name) {
                    lines.extend(
                        ["hovered", "focused"].map(|state| {
                            format!("{name} {page}, {start} {state}: {word} {ratio:.2}")
                        }),
                    );
                }
            }
        }
        lines
    }

    #[test]
    fn every_text_of_a_specimen_reads_in_every_theme() {
        let mut faint = Vec::new();
        for &id in ThemeId::ALL {
            for page in PAGES {
                for (index, specimen) in page.specimens.iter().enumerate() {
                    if specimen.state.contains("disabled") {
                        continue;
                    }
                    let shown = in_theme(id, || Shown::of(drawn(page, index)));
                    for read in shown.readability() {
                        let needed = if MARKS.contains(&read.text.as_str()) {
                            CONTRAST_ICON
                        } else {
                            theme::CONTRAST_AA
                        };
                        if read.contrast < needed {
                            faint.push(format!(
                                "{id:?} {}, {}: {} {:.2}",
                                page.name, specimen.state, read.text, read.contrast
                            ));
                        }
                    }
                }
            }
        }
        assert_eq!(faint, known());
    }

    /// A state called pressed has to look pressed: one drawn as hovered is
    /// left out.
    #[test]
    fn a_pressed_specimen_is_not_drawn_as_a_hovered_one() {
        for page in PAGES {
            for (index, specimen) in page.specimens.iter().enumerate() {
                if specimen.pose != Pose::Press {
                    continue;
                }
                let hovered = lines(&posed(page, index, Pose::Hover));
                assert_ne!(
                    drawn(page, index),
                    hovered,
                    "{} {}",
                    page.name,
                    specimen.state
                );
            }
        }
    }

    #[test]
    fn a_focused_specimen_shows_where_the_keyboard_is() {
        for page in PAGES {
            for (index, specimen) in page.specimens.iter().enumerate() {
                if specimen.pose != Pose::Focus {
                    continue;
                }
                let output = posed(page, index, Pose::Focus);
                let ring = ringed(&output);
                let cursor = carets::find(&output.shapes, cursor_stroke()).is_some();
                assert!(ring || cursor, "{} {}", page.name, specimen.state);
            }
        }
    }

    fn cursor_stroke() -> egui::Stroke {
        let ctx = egui::Context::default();
        style(&ctx);
        ctx.global_style().visuals.text_cursor.stroke
    }

    /// The pages whose specimens are pointed at a button of the gallery's own,
    /// which opens what the page shows.
    const SCENES: [&str; 4] = ["confirm_dialog", "dialog", "overlay", "popup"];

    #[test]
    fn every_component_that_takes_the_keyboard_is_shown_with_it() {
        let without: Vec<&str> = PAGES
            .iter()
            .filter(|page| !SCENES.contains(&page.name))
            .filter(|page| {
                let takes = (0..page.specimens.len()).any(|index| takes_keyboard(page, index));
                let shown = page.specimens.iter().any(|s| s.pose == Pose::Focus);
                takes && !shown
            })
            .map(|page| page.name)
            .collect();
        assert_eq!(without, Vec::<&str>::new());
    }

    /// Whether Tab reaches the specimen `index` of `page`.
    fn takes_keyboard(page: &Page, index: usize) -> bool {
        let mut focusable = false;
        let mut stage = stage::Stage::new(1.0, style);
        for _ in 0..2 {
            stage.frame(Vec::new(), |ui| {
                let widget = crate::ui_kit::gallery::specimen_ui(ui, page, index);
                focusable = widget.sense.is_focusable() && widget.enabled();
            });
        }
        focusable
    }

    /// Whether the app's ring is drawn.
    fn ringed(output: &egui::FullOutput) -> bool {
        let accent = theme::active().accent;
        output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(rect)
                if rect.stroke.color == accent && rect.stroke.width == RING_W)
        })
    }

    /// The window rings what Tab reaches.
    #[test]
    fn tab_in_the_window_shows_a_ring() {
        let mut gallery = Gallery::default();
        let mut stage = stage::Stage::new(1.0, style);
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut draw = |ui: &mut egui::Ui| window_frame(&mut gallery, ui);
        stage.frame(Vec::new(), &mut draw);
        stage.frame(vec![tab], &mut draw);
        let output = stage.frame(Vec::new(), &mut draw);
        assert!(ringed(&output));
    }

    /// A recording that fails leaves no theme behind for the next one.
    #[test]
    fn the_default_theme_is_back_after_a_drawing_that_panics() {
        thread_local!(static PICKED: Cell<Option<ThemeId>> = const { Cell::new(None) });
        let ended = std::panic::catch_unwind(|| {
            in_each_theme(
                |id| PICKED.set(Some(id)),
                || assert_eq!(PICKED.get(), Some(ThemeId::ALL[0]), "the second theme"),
            )
        });
        assert!(ended.is_err());
        assert_eq!(PICKED.get(), Some(ThemeId::ALL[0]));
    }
}
