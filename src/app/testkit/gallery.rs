//! The component gallery (`ui_kit/gallery`) with the app's fonts and style:
//! the window of `cargo run --example gallery`, and its recordings. No app is
//! started for those: each specimen is drawn alone, brought to its state by a
//! test pointer, and written down as the scenarios write what is drawn.

use super::colours;
#[cfg(test)]
use super::colours::Shown;
use super::drawing::Picture;
use super::terminal_drawing::Characters;
use super::{Area, Play, Scenario};
use crate::app::{fonts, state};
use crate::theme::{self, ThemeId};
use crate::ui_kit::gallery::{stage, Gallery, Page, PAGES};

const TITLE: &str = "Terminal Studio components";
const WINDOW: [f32; 2] = [800.0, 640.0];

/// The recording of every component's colours in every theme.
const COLOURS: &str = "colours";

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
        if self.0.show(ui) {
            state::apply_theme_visuals(ui.ctx());
        }
    }
}

// ── Recordings ───────────────────────────────────────────────────────────────

/// A recording per page, and one of the colours of all of them.
pub(super) fn scenarios() -> Vec<Scenario> {
    let scenario = |name, run| Scenario {
        name,
        area: Area::Components,
        run: Play::Alone(run),
    };
    let pages = PAGES.iter().map(|page| scenario(page.name, record));
    pages.chain([scenario(COLOURS, record_colours)]).collect()
}

/// Each specimen of the page `name`, as it is drawn in the default theme.
fn record(name: &'static str) -> String {
    let page = PAGES.iter().find(|page| page.name == name);
    let page = page.expect("a scenario is named after its page");
    let mut recording = String::new();
    for (index, specimen) in page.specimens.iter().enumerate() {
        recording += &format!("== {}. {}\n", index + 1, specimen.state);
        for line in drawn(page, index) {
            recording += &line;
            recording.push('\n');
        }
    }
    recording
}

/// What differs, in colour, from the default theme in each other one.
fn record_colours(_: &'static str) -> String {
    let first = ThemeId::ALL[0];
    let in_theme = |id: ThemeId| {
        theme::set_theme(id);
        let all = PAGES
            .iter()
            .flat_map(|page| (0..page.specimens.len()).flat_map(|index| drawn(page, index)));
        all.collect::<Vec<_>>()
    };
    let default = in_theme(first);
    let mut recording = String::new();
    for (number, &id) in ThemeId::ALL.iter().skip(1).enumerate() {
        recording += &format!("== {}. {}\n", number + 1, id.name());
        for line in colours::differences(&default, &in_theme(id)) {
            recording += &line;
            recording.push('\n');
        }
    }
    theme::set_theme(first);
    recording
}

/// The lines of the specimen `index` of `page`, once its pose has come to
/// rest.
fn drawn(page: &Page, index: usize) -> Vec<String> {
    let output = stage::posed(page, index, style);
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

    /// The one-sign marks, which are icons: 3:1 is what they are held to.
    const MARKS: [&str; 2] = ["\u{2039}", "\u{203a}"];
    const CONTRAST_ICON: f32 = 3.0;

    #[test]
    fn every_text_of_a_specimen_reads_in_every_theme() {
        let mut faint = Vec::new();
        for &id in ThemeId::ALL {
            for page in PAGES {
                for (index, specimen) in page.specimens.iter().enumerate() {
                    let what = (page.name, specimen.state);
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
                                "{id:?} {what:?} {:?} {:.2}",
                                read.text, read.contrast
                            ));
                        }
                    }
                }
            }
        }
        assert!(faint.is_empty(), "{}:\n{}", faint.len(), faint.join("\n"));
    }
}
