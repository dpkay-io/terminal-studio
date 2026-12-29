//! The component gallery: every component of `ui_kit` in each of its states,
//! each under its name and the call that makes it, so that a contributor sees
//! what there is before building it again. A page per component file is in
//! `pages/`.
//!
//! It is a view like any other: what opens the window, sets up fonts and
//! style, and records it is the testkit's (`app/testkit/gallery.rs`).

mod pages;
mod shown;
pub(crate) mod stage;

pub(crate) use pages::PAGES;

use crate::theme::{self, ThemeId};

const NAMES_W: f32 = 150.0;
/// The room each specimen has: what fills its place fills this.
const STAGE: egui::Vec2 = egui::vec2(420.0, 160.0);

/// The files of `ui_kit/` that are no component, and why.
#[cfg(test)]
const NOT_COMPONENTS: [(&str, &str); 10] = [
    ("animation", "the fades that components use"),
    ("dialog_enter", "Enter as a dialog's answer"),
    ("input_age", "when a frame's input came"),
    ("just_shown", "whether something has just opened"),
    (
        "keyboard_return",
        "the keyboard given back after an overlay",
    ),
    ("lists", "which row of a list is selected"),
    ("mod", "the module"),
    ("overlay_keys", "which overlay Escape closes"),
    ("pointer", "the pointing hand that components show"),
    ("testing", "what the component tests share"),
];

/// What is done to a specimen to bring it to its state. The window's user
/// does it by hand; the recordings with a test pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pose {
    Rest,
    Hover,
    Press,
    /// Held down and moved.
    Drag,
    Click,
    RightClick,
    /// Given the keyboard.
    Focus,
    /// Scrolled sideways with the wheel.
    Wheel,
}

/// One component in one state.
pub(crate) struct Specimen {
    pub state: &'static str,
    pub pose: Pose,
    /// The code that draws it.
    pub call: &'static str,
    /// Draws it; what is pointed at or given the keyboard.
    pub draw: fn(&mut egui::Ui) -> egui::Response,
}

/// What the app draws a component on, which its colours are picked for.
#[derive(Clone, Copy)]
pub(crate) enum Surface {
    Dialog,
    Panel,
}

impl Surface {
    fn fill(self, t: &theme::Theme) -> egui::Color32 {
        match self {
            Surface::Dialog => t.bg_term,
            Surface::Panel => t.bg_panel_fill,
        }
    }
}

/// The specimens of one component's file.
pub(crate) struct Page {
    pub name: &'static str,
    pub on: Surface,
    pub specimens: &'static [Specimen],
}

/// Draws the specimen `index` of `page` on its surface, with ids of its own.
pub(crate) fn specimen_ui(ui: &mut egui::Ui, page: &Page, index: usize) -> egui::Response {
    let surface = egui::Frame::NONE
        .fill(page.on.fill(theme::active()))
        .inner_margin(theme::margin_same(theme::SP_4));
    ui.push_id((page.name, index), |ui| {
        let shown = surface.show(ui, |ui| {
            ui.allocate_ui(STAGE, |ui| {
                ui.set_max_size(STAGE);
                (page.specimens[index].draw)(ui)
            })
            .inner
        });
        shown.inner
    })
    .inner
}

/// The gallery's window: the components' names beside the page of one.
#[derive(Default)]
pub(crate) struct Gallery {
    page: usize,
}

impl Gallery {
    /// One that shows the page `index` of [`PAGES`].
    #[cfg(test)]
    pub(crate) fn at(page: usize) -> Self {
        Self { page }
    }

    /// Draws the window. Whether another theme was picked, which the caller
    /// styles egui after.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let mut picked = false;
        egui::Panel::left("gallery_names")
            .exact_size(NAMES_W)
            .show(ui, |ui| {
                picked = theme_picker(ui);
                ui.separator();
                super::scroll_area(ui, "names", super::ScrollKind::Page).show(ui, |ui| {
                    for (index, page) in PAGES.iter().enumerate() {
                        let entry = super::MenuItem::new(page.name).checked(index == self.page);
                        if entry.clicked(ui) {
                            self.page = index;
                        }
                    }
                });
            });
        egui::CentralPanel::default().show(ui, |ui| {
            let page = PAGES[self.page];
            super::scroll_area(ui, page.name, super::ScrollKind::Page).show(ui, |ui| {
                for (index, specimen) in page.specimens.iter().enumerate() {
                    ui.label(super::heading(specimen.state));
                    ui.add(egui::Label::new(super::code(specimen.call)).wrap());
                    specimen_ui(ui, page, index);
                    ui.separator();
                }
            });
        });
        picked
    }
}

/// The drop-down of the app's themes. Whether another one was picked.
fn theme_picker(ui: &mut egui::Ui) -> bool {
    let now = theme::active().id;
    let mut picked = false;
    super::drop_down(ui, "theme", now.name(), |ui| {
        for &id in ThemeId::ALL {
            let entry = super::MenuItem::new(id.name()).checked(id == now);
            if entry.clicked(ui) && id != now {
                theme::set_theme(id);
                picked = true;
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::stage::{posed, Stage};
    use super::*;
    use crate::egui_test_frames::in_theme;
    use std::collections::BTreeSet;

    /// The names of what is in `ui_kit/`, without the gallery itself.
    fn files() -> BTreeSet<String> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui_kit");
        std::fs::read_dir(folder)
            .expect("the folder of the components")
            .map(|entry| entry.expect("an entry").path())
            .map(|path| path.file_stem().expect("a name").to_string_lossy().into())
            .filter(|name: &String| name != "gallery")
            .collect()
    }

    #[test]
    fn gallery_lists_every_component() {
        let pages: BTreeSet<String> = PAGES.iter().map(|page| page.name.into()).collect();
        let others: BTreeSet<String> = NOT_COMPONENTS.iter().map(|(n, _)| (*n).into()).collect();
        let listed: BTreeSet<String> = pages.union(&others).cloned().collect();
        assert_eq!(pages.len(), PAGES.len(), "a page is listed twice");
        assert_eq!(listed.len(), pages.len() + others.len(), "in both lists");
        assert_eq!(
            listed,
            files(),
            "left: the pages and NOT_COMPONENTS; right: the files of ui_kit/"
        );
    }

    /// egui spaced as the app's; the colours are the theme's.
    fn style(ctx: &egui::Context) {
        ctx.all_styles_mut(theme::apply_widget_metrics);
    }

    #[test]
    fn every_page_draws_in_every_theme_at_1x_and_2x() {
        for &id in ThemeId::ALL {
            for pixels_per_point in [1.0, 2.0] {
                for (index, page) in PAGES.iter().enumerate() {
                    in_theme(id, || {
                        let mut stage = Stage::new(pixels_per_point, style);
                        let mut gallery = Gallery::at(index);
                        let mut draw = |ui: &mut egui::Ui| {
                            gallery.show(ui);
                        };
                        stage.frame(Vec::new(), &mut draw);
                        let output = stage.frame(Vec::new(), &mut draw);
                        let wanted = page.specimens[0].state;
                        assert!(
                            words(&output).any(|word| word == wanted),
                            "{} {id:?} {pixels_per_point}x",
                            page.name
                        );
                    });
                }
            }
        }
    }

    /// The words a frame painted.
    fn words(output: &egui::FullOutput) -> impl Iterator<Item = &str> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
    }

    /// The specimens are posed for real: each pose changes what is drawn.
    #[test]
    fn a_pose_changes_what_is_drawn() {
        let of = |name: &str, state: &str| {
            let page = PAGES.iter().find(|p| p.name == name).expect("a page");
            let index = page.specimens.iter().position(|s| s.state == state);
            let index = index.expect("a state");
            let how = page.specimens[index].pose;
            posed(page, index, how, style, |_| (), |_, _| true).shapes
        };
        for (page, posed, rest) in [
            ("button", "hovered", "primary"),
            ("button", "toolbar pressed", "toolbar hovered"),
            ("button", "focused", "secondary"),
            ("split_divider", "splits dragged", "splits"),
            ("split_divider", "splits, menu open", "splits"),
            ("popup", "open", "shut"),
            (
                "tab_strip",
                "narrow, scrolled, more to the left",
                "narrow, more to the right",
            ),
        ] {
            assert_ne!(of(page, posed), of(page, rest), "{page} {posed}");
        }
    }

    #[test]
    fn every_page_has_specimens_in_states_of_their_own() {
        for page in PAGES {
            let states: BTreeSet<&str> = page.specimens.iter().map(|s| s.state).collect();
            assert!(!page.specimens.is_empty(), "{}", page.name);
            assert_eq!(states.len(), page.specimens.len(), "{}", page.name);
        }
    }
}
