//! The title over a part of a panel or a dialog, with what can be done to
//! that part.

use super::HeaderButton;
use super::{elided, full_hover_text};
use crate::theme;

const COLLAPSED_GLYPH: &str = "\u{25b6}";
const OPEN_GLYPH: &str = "\u{25bc}";

enum Look {
    Caption,
    List {
        colour: Option<egui::Color32>,
        count: usize,
    },
    Panel {
        collapse: Option<(bool, String)>,
    },
}

pub struct SectionHeader {
    title: String,
    look: Look,
}

pub struct SectionHeaderResponse {
    #[cfg(any(test, feature = "testkit"))]
    pub(super) title: egui::Response,
    /// The collapse arrow of a panel that has one.
    pub collapse: Option<egui::Response>,
}

impl SectionHeaderResponse {
    /// Whether the collapse arrow was clicked.
    pub fn toggled(&self) -> bool {
        self.collapse.as_ref().is_some_and(egui::Response::clicked)
    }
}

impl SectionHeader {
    /// A dialog's small quiet title, over its settings.
    pub fn caption(title: impl Into<String>) -> Self {
        Self::with(title, Look::Caption)
    }

    /// The title of a list inside a panel, its actions at the right edge.
    /// They are known by the title and stay its own as lists above come and
    /// go: no two lists of a panel can have the same one.
    pub fn new(title: impl Into<String>) -> Self {
        let look = Look::List {
            colour: None,
            count: 0,
        };
        Self::with(title, look)
    }

    /// The header row of one of a side panel's parts.
    pub fn panel(title: impl Into<String>) -> Self {
        Self::with(title, Look::Panel { collapse: None })
    }

    fn with(title: impl Into<String>, look: Look) -> Self {
        Self {
            title: title.into(),
            look,
        }
    }

    /// What a list's title stands for, such as a kind of change. Only a list
    /// takes a colour.
    pub fn colour(mut self, of: egui::Color32) -> Self {
        if let Look::List { colour, .. } = &mut self.look {
            *colour = Some(of);
        }
        self
    }

    /// How much is in a list, told after its title unless it is nothing.
    /// Only a list takes a count.
    pub fn count(mut self, entries: usize) -> Self {
        if let Look::List { count, .. } = &mut self.look {
            *count = entries;
        }
        self
    }

    /// Gives a panel a collapse arrow, with its hover text. Only a panel
    /// takes one.
    pub fn collapsed(mut self, collapsed: bool, tip: String) -> Self {
        if let Look::Panel { collapse } = &mut self.look {
            *collapse = Some((collapsed, tip));
        }
        self
    }

    /// `actions` are laid out from the right edge, after a panel's arrow. A
    /// title wider than what they leave ends in …, with the whole of it on
    /// hover. A caption has no actions: they are not drawn.
    pub fn show(
        self,
        ui: &mut egui::Ui,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> SectionHeaderResponse {
        match self.look {
            Look::Caption => caption(ui, self.title),
            Look::List { colour, count } => list(ui, self.title, count, colour, actions),
            Look::Panel { collapse } => panel(ui, self.title, collapse, actions),
        }
    }
}

fn caption(ui: &mut egui::Ui, title: String) -> SectionHeaderResponse {
    let title = egui::RichText::new(title)
        .size(theme::FONT_UI_SM)
        .color(theme::active().fg_secondary)
        .strong();
    let _title = ui.label(title);
    ui.add_space(theme::SP_2);
    SectionHeaderResponse {
        #[cfg(any(test, feature = "testkit"))]
        title: _title,
        collapse: None,
    }
}

/// The title of a list or a panel, then its actions from the right edge.
fn title_and_actions<R>(
    ui: &mut egui::Ui,
    title: String,
    colour: Option<egui::Color32>,
    actions: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, R) {
    // The actions are drawn after the title: the width they took last frame.
    let cache = ui.next_auto_id().with("section_header_actions");
    let taken: f32 = ui.data(|data| data.get_temp(cache)).unwrap_or(0.0);
    let fit = Fit::of(ui, &title, colour);
    let shown = if fit.width > fit.room - taken {
        let cut = elided(ui, &title, fit.font, fit.ink, fit.room - taken);
        let cut = egui::Label::new(cut).show_tooltip_when_elided(false);
        full_hover_text(ui.add(cut), &title)
    } else {
        let mut text = egui::RichText::new(title).strong().size(theme::FONT_UI_MD);
        if let Some(colour) = colour {
            text = text.color(colour);
        }
        ui.label(text)
    };
    let (done, now) = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let done = actions(ui);
            (done, ui.min_rect().width())
        })
        .inner;
    if now != taken {
        ui.data_mut(|data| data.insert_temp(cache, now));
        if fit.width > fit.room - now {
            ui.ctx().request_repaint();
        }
    }
    (shown, done)
}

/// A title's width in one line, the room in the row, and what it is laid out
/// with.
struct Fit {
    width: f32,
    room: f32,
    font: egui::FontId,
    ink: egui::Color32,
}

impl Fit {
    fn of(ui: &egui::Ui, title: &str, colour: Option<egui::Color32>) -> Fit {
        let ink = colour.unwrap_or_else(|| ui.visuals().strong_text_color());
        // The font the title is laid out in: the body's, at the title's size.
        let mut font = egui::TextStyle::Body.resolve(ui.style());
        font.size = theme::FONT_UI_MD;
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(title.to_owned(), font.clone(), ink));
        Fit {
            width: galley.size().x,
            room: ui.available_width() - ui.spacing().item_spacing.x,
            font,
            ink,
        }
    }
}

fn list(
    ui: &mut egui::Ui,
    name: String,
    count: usize,
    colour: Option<egui::Color32>,
    actions: impl FnOnce(&mut egui::Ui),
) -> SectionHeaderResponse {
    let id = ("list_title", name.clone());
    let title = match count {
        0 => name,
        count => format!("{name} ({count})"),
    };
    let row = |ui: &mut egui::Ui| {
        let (title, ()) = title_and_actions(ui, title, colour, |ui| {
            ui.add_space(theme::SP_4);
            actions(ui);
        });
        title
    };
    let _row = super::known_row(ui, id, |ui| ui.horizontal(row));
    ui.add_space(theme::SP_2);
    SectionHeaderResponse {
        #[cfg(any(test, feature = "testkit"))]
        title: _row.inner,
        collapse: None,
    }
}

fn panel(
    ui: &mut egui::Ui,
    title: String,
    collapse: Option<(bool, String)>,
    actions: impl FnOnce(&mut egui::Ui),
) -> SectionHeaderResponse {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), theme::HEADER_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (_title, collapse) = title_and_actions(ui, title, None, |ui| {
                let arrow = collapse.map(|(collapsed, tip)| collapse_arrow(ui, collapsed, tip));
                actions(ui);
                arrow
            });
            SectionHeaderResponse {
                #[cfg(any(test, feature = "testkit"))]
                title: _title,
                collapse,
            }
        },
    )
    .inner
}

/// The ▶ / ▼ that opens and shuts a part of a panel.
pub fn collapse_arrow(ui: &mut egui::Ui, collapsed: bool, tip: String) -> egui::Response {
    let arrow = if collapsed {
        COLLAPSED_GLYPH
    } else {
        OPEN_GLYPH
    };
    HeaderButton::new(arrow).show(ui).on_hover_text(tip)
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build what they draw with egui directly"
)]
mod tests {
    use super::*;
    use crate::egui_test_frames::{click_at, run_ui};
    use crate::ui_kit::testing::{app_context, assert_draws_like, pressed};

    const TITLE: &str = "Workspaces (3)";
    const TIP: &str = "\u{2318}[ / \u{2318}] to switch";
    const ACTION: &str = "Push";

    fn action(ui: &mut egui::Ui) -> egui::Response {
        ui.button(ACTION)
    }

    /// The title, or the button among the actions.
    fn component(ui: &mut egui::Ui, header: SectionHeader, want_action: bool) -> egui::Response {
        let mut button = None;
        let shown = header.show(ui, |ui| button = Some(action(ui)));
        match button {
            Some(button) if want_action => button,
            _ => shown.title,
        }
    }

    /// As in the settings.
    fn caption_by_hand(ui: &mut egui::Ui) -> egui::Response {
        let title = ui.label(
            egui::RichText::new(TITLE)
                .size(theme::FONT_UI_SM)
                .color(theme::active().fg_secondary)
                .strong(),
        );
        ui.add_space(theme::SP_2);
        title
    }

    /// The git panel's `section_header`.
    fn list_by_hand(
        ui: &mut egui::Ui,
        colour: Option<egui::Color32>,
        want_action: bool,
    ) -> egui::Response {
        let (mut label, mut button) = (None, None);
        let row = |ui: &mut egui::Ui| {
            let mut title = egui::RichText::new(TITLE).strong().size(theme::FONT_UI_MD);
            if let Some(colour) = colour {
                title = title.color(colour);
            }
            label = Some(ui.label(title));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(theme::SP_4);
                button = Some(action(ui));
            });
        };
        crate::ui_kit::known_row(ui, ("list_title", TITLE), |ui| ui.horizontal(row));
        ui.add_space(theme::SP_2);
        if want_action { button } else { label }.expect("drawn")
    }

    /// The workspaces' header: the title, the arrow, then the sort button.
    fn panel_by_hand(ui: &mut egui::Ui, collapsed: bool, widget: usize) -> egui::Response {
        let mut widgets = Vec::new();
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::HEADER_H),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                widgets.push(ui.label(egui::RichText::new(TITLE).strong().size(theme::FONT_UI_MD)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let arrow = if collapsed { "\u{25b6}" } else { "\u{25bc}" };
                    let resp = ui.add(
                        egui::Button::new(egui::RichText::new(arrow).size(theme::FONT_UI_MD))
                            .min_size(egui::vec2(theme::HEADER_H, theme::HEADER_H))
                            .frame(false),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    widgets.push(resp.on_hover_text(TIP.to_string()));
                    widgets.push(action(ui));
                });
            },
        );
        widgets.swap_remove(widget)
    }

    #[test]
    fn a_caption_draws_as_the_settings_titles_did() {
        assert_draws_like(
            |ui| component(ui, SectionHeader::caption(TITLE), false),
            caption_by_hand,
        );
    }

    /// The bug: Unstage All, pressed as the list went, became Stage All.
    #[test]
    fn a_lists_actions_are_its_own_whatever_is_above_and_in_it() {
        let ctx = app_context();
        let action_of = |above: &[&str], count: usize| {
            let mut id = None;
            run_ui(&ctx, egui::RawInput::default(), |ui| {
                for title in above {
                    component(ui, SectionHeader::new(*title), true);
                }
                let header = SectionHeader::new("Changes").count(count);
                id = Some(component(ui, header, true).id);
            });
            id.expect("drawn")
        };
        let alone = action_of(&[], 2);
        assert_eq!(action_of(&["Committed", "Staged"], 2), alone);
        assert_eq!(action_of(&[], 3), alone, "one more is in it");
    }

    #[test]
    fn a_list_title_draws_as_the_git_panels_did() {
        for colour in [None, Some(theme::active().warning)] {
            for want_action in [false, true] {
                assert_draws_like(
                    |ui| {
                        let header = SectionHeader::new(TITLE);
                        let header = match colour {
                            Some(colour) => header.colour(colour),
                            None => header,
                        };
                        component(ui, header, want_action)
                    },
                    |ui| list_by_hand(ui, colour, want_action),
                );
            }
        }
    }

    #[test]
    fn a_panel_header_draws_as_the_workspaces_did() {
        for collapsed in [false, true] {
            for widget in 0..3 {
                assert_draws_like(
                    |ui| {
                        let mut button = None;
                        let shown = SectionHeader::panel(TITLE)
                            .collapsed(collapsed, TIP.into())
                            .show(ui, |ui| button = Some(action(ui)));
                        [Some(shown.title), shown.collapse, button]
                            .into_iter()
                            .nth(widget)
                            .flatten()
                            .expect("drawn")
                    },
                    |ui| panel_by_hand(ui, collapsed, widget),
                );
            }
        }
    }

    /// Where the next widget goes.
    fn after(draw: impl FnOnce(&mut egui::Ui)) -> egui::Rect {
        let mut at = None;
        let mut draw = Some(draw);
        run_ui(&app_context(), egui::RawInput::default(), |ui| {
            if let Some(draw) = draw.take() {
                draw(ui);
                at = Some(ui.cursor());
            }
        });
        at.expect("a frame was drawn")
    }

    #[test]
    fn a_caption_and_a_list_title_leave_the_space_they_did() {
        assert_eq!(
            after(|ui| {
                SectionHeader::caption(TITLE).show(ui, |_| {});
            }),
            after(|ui| {
                caption_by_hand(ui);
            }),
        );
        assert_eq!(
            after(|ui| {
                SectionHeader::new(TITLE).show(ui, |ui| {
                    action(ui);
                });
            }),
            after(|ui| {
                list_by_hand(ui, None, false);
            }),
        );
    }

    #[test]
    fn a_click_on_the_arrow_toggles_unless_disabled() {
        let draw = |ui: &mut egui::Ui| {
            SectionHeader::panel(TITLE)
                .collapsed(false, TIP.into())
                .show(ui, |_| {})
        };
        let arrow = |ui: &mut egui::Ui| draw(ui).collapse.expect("an arrow");
        assert_eq!(pressed(true, arrow), (true, egui::CursorIcon::PointingHand));
        assert_eq!(pressed(false, arrow), (false, egui::CursorIcon::Default));
        let ctx = egui::Context::default();
        let (mut at, mut toggled) = (egui::Pos2::ZERO, false);
        run_ui(&ctx, egui::RawInput::default(), |ui| {
            at = arrow(ui).rect.center();
        });
        run_ui(&ctx, click_at(at), |ui| toggled |= draw(ui).toggled());
        assert!(toggled);
    }

    #[test]
    fn a_header_without_an_arrow_never_toggles() {
        run_ui(&egui::Context::default(), egui::RawInput::default(), |ui| {
            let shown = SectionHeader::panel(TITLE).show(ui, |_| {});
            assert!(shown.collapse.is_none() && !shown.toggled());
        });
    }

    #[test]
    fn a_title_wider_than_its_room_is_cut_before_the_actions() {
        const NARROW: f32 = 140.0;
        const LONG: &str = "Changes not yet staged for this commit";
        for header in [SectionHeader::new, SectionHeader::panel] {
            let ctx = app_context();
            let mut ends = (0.0, 0.0);
            let mut hovered = Vec::new();
            for frame in 0..30 {
                let input = egui::RawInput {
                    events: match frame {
                        0..=1 => vec![egui::Event::PointerMoved(egui::pos2(30.0, 12.0))],
                        _ => Vec::new(),
                    },
                    time: Some(f64::from(frame) * 0.1),
                    ..Default::default()
                };
                let output = run_ui(&ctx, input, |ui| {
                    ui.set_max_width(NARROW);
                    let mut button = 0.0;
                    let shown = header(LONG).show(ui, |ui| button = action(ui).rect.left());
                    ends = (shown.title.rect.right(), button);
                });
                hovered = format!("{:?}", output.shapes)
                    .match_indices(LONG)
                    .collect::<Vec<_>>()
                    .iter()
                    .map(|m| m.0)
                    .collect();
            }
            assert!(
                ends.0 <= ends.1,
                "title to {} over the button at {}",
                ends.0,
                ends.1
            );
            // The galley cut short keeps the whole text; the tooltip is a second.
            assert!(hovered.len() >= 2, "no hover text with the whole title");
        }
    }

    /// "Committed" is too faint in four themes, as before (bugs.md).
    #[test]
    fn a_title_with_a_colour_of_its_own_reads_in_every_theme() {
        let mut unreadable = Vec::new();
        for t in theme::all_themes() {
            let texts = [
                ("caption", t.fg_secondary, t.bg_term),
                ("conflicts", t.warning, t.surface0),
                ("committed", t.blue, t.surface0),
                ("staged", t.git_added, t.surface0),
            ];
            for (name, colour, fill) in texts {
                let ratio = theme::contrast_between(colour, theme::rgb(fill));
                if ratio < theme::CONTRAST_AA {
                    unreadable.push(format!("{:?} {name} {ratio:.2}:1", t.id));
                }
            }
        }
        let known = [
            "SolarizedDark committed 3.53:1",
            "GruvboxDark committed 4.31:1",
            "SolarizedLight committed 3.00:1",
            "CatppuccinLatte committed 3.18:1",
        ];
        assert_eq!(unreadable, known);
    }
}
