//! The line under the title bar that says when the app's own files could not
//! be read or can't be saved (`app_files`), so that nobody finds out at the
//! next start.

use egui::{Align, Button, Frame, Label, Layout, RichText};

use crate::app::App;
use crate::app_files::{self, DroppedOutput, Lost, Problems, Unsaved};
use crate::theme::{self, TextTiers};
use crate::util;

const DISMISS_ICON: &str = "\u{2715}";
const DISMISS_TIP: &str = "Dismiss";

/// What the notice says, made again only when the problems change.
#[derive(Default)]
pub(in crate::app) struct AppFilesNotice {
    /// Of the problems below.
    revision: u64,
    lines: Vec<String>,
}

impl AppFilesNotice {
    fn update(&mut self) {
        let revision = app_files::revision();
        if self.revision != revision {
            self.revision = revision;
            self.lines = lines(&app_files::problems());
        }
    }

    /// Hides it until something else goes wrong, or one is put right.
    fn dismiss(&mut self) {
        if let Some(revision) = app_files::forget_lost(self.revision) {
            self.revision = revision;
            self.lines.clear();
        }
    }
}

fn lines(problems: &Problems) -> Vec<String> {
    let Problems {
        lost,
        unsaved,
        dropped_output,
    } = problems;
    let output = dropped_output.as_ref().map(could_not_store);
    [cannot_save(unsaved), output, could_not_read(lost)]
        .into_iter()
        .flatten()
        .collect()
}

fn could_not_store(dropped: &DroppedOutput) -> String {
    let DroppedOutput { why, kept_in } = dropped;
    let kept = kept_in
        .as_ref()
        .map(|folder| format!(" Output saved earlier is kept in {folder}."))
        .unwrap_or_default();
    format!("Could not keep the output of a terminal you closed: {why}.{kept}")
}

fn cannot_save(unsaved: &[Unsaved]) -> Option<String> {
    let first = unsaved.first()?;
    let what = in_words(unsaved.iter().map(|u| u.what.as_str()));
    Some(format!(
        "Can't save your {what}: {}. What changes now is lost when the app closes.",
        first.why
    ))
}

fn could_not_read(lost: &[Lost]) -> Option<String> {
    if lost.is_empty() {
        return None;
    }
    let what = in_words(lost.iter().map(|l| l.what.as_str()));
    let kept: Vec<&str> = lost.iter().filter_map(|l| l.kept_as.as_deref()).collect();
    let kept = match kept.len() {
        0 => String::new(),
        1 => format!(" The old file is kept as {}.", kept[0]),
        _ => format!(" The old files are kept as {}.", in_words(kept)),
    };
    Some(format!(
        "Could not read your {what}, so the app goes on without.{kept}"
    ))
}

/// `a`, `a and b`, `a, b and c`.
fn in_words<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((only, _)) => (*only).to_owned(),
        None => String::new(),
    }
}

/// What was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    ShowFolder,
    Dismiss,
}

#[expect(clippy::disallowed_methods, reason = "restructure: Task 14")]
fn draw(ui: &mut egui::Ui, id: egui::Id, lines: &[String]) -> Option<Answer> {
    let t = theme::active();
    let bg = theme::tinted(
        [t.warning.r(), t.warning.g(), t.warning.b()],
        theme::BLEND_SUBTLE,
    );
    let text = TextTiers::on(bg, t.text).primary;
    let margin = theme::margin_xy(theme::SP_5, theme::SP_2);
    let frame = Frame::NONE.fill(theme::from_rgb(bg)).inner_margin(margin);
    let mut answer = None;
    egui::Panel::top(id)
        .resizable(false)
        .frame(frame)
        .show(ui, |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = |label| Button::new(RichText::new(label).color(text)).frame(false);
                let dismiss = ui.add(button(DISMISS_ICON)).on_hover_text(DISMISS_TIP);
                let folder = ui.add(button(util::REVEAL_IN_FILE_MANAGER_LABEL));
                for (response, clicked) in
                    [(dismiss, Answer::Dismiss), (folder, Answer::ShowFolder)]
                {
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        answer = Some(clicked);
                    }
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    for line in lines {
                        let line = RichText::new(format!("\u{26a0} {line}")).color(text);
                        ui.add(Label::new(line).wrap());
                    }
                });
            });
        });
    answer
}

impl App {
    /// Drawn only while there is something to say.
    pub(in crate::app) fn render_app_files_notice(&mut self, ui: &mut egui::Ui) {
        self.app_files_notice.update();
        if self.app_files_notice.lines.is_empty() {
            return;
        }
        let id = self.vp_id("app_files_notice");
        match draw(ui, id, &self.app_files_notice.lines) {
            Some(Answer::ShowFolder) => {
                if let Some(folder) = util::data_dir() {
                    util::reveal_in_file_manager(&folder);
                }
            }
            Some(Answer::Dismiss) => self.app_files_notice.dismiss(),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lost(what: &str, kept_as: Option<&str>) -> Lost {
        Lost {
            what: what.to_owned(),
            kept_as: kept_as.map(str::to_owned),
        }
    }

    fn unsaved(what: &str) -> Unsaved {
        Unsaved {
            what: what.to_owned(),
            why: "permission denied".to_owned(),
        }
    }

    #[test]
    fn says_what_is_not_saved_and_why() {
        assert!(lines(&Problems::default()).is_empty());
        let unsaved = vec![unsaved("settings"), unsaved("open tabs")];
        let problems = Problems {
            unsaved,
            ..Default::default()
        };
        assert_eq!(
            lines(&problems),
            [
                "Can't save your settings and open tabs: permission denied. \
              What changes now is lost when the app closes."
            ]
        );
    }

    #[test]
    fn says_that_a_closed_terminals_output_is_gone() {
        let problems = |kept_in: Option<&str>| Problems {
            dropped_output: Some(DroppedOutput {
                why: "no storage space".to_owned(),
                kept_in: kept_in.map(str::to_owned),
            }),
            ..Default::default()
        };
        assert_eq!(
            lines(&problems(None)),
            ["Could not keep the output of a terminal you closed: no storage space."]
        );
        assert_eq!(
            lines(&problems(Some("output.bak"))),
            [
                "Could not keep the output of a terminal you closed: no storage space. \
              Output saved earlier is kept in output.bak."
            ]
        );
    }

    #[test]
    fn says_what_was_lost_and_where_it_is_kept() {
        let said = |lost: Vec<Lost>| could_not_read(&lost).unwrap();
        assert_eq!(
            said(vec![lost("settings", Some("settings.json.bak"))]),
            "Could not read your settings, so the app goes on without. \
             The old file is kept as settings.json.bak."
        );
        assert_eq!(
            said(vec![
                lost("settings", Some("a.bak")),
                lost("labels", Some("b.bak")),
                lost("shortcuts", None),
            ]),
            "Could not read your settings, labels and shortcuts, so the app goes on without. \
             The old files are kept as a.bak and b.bak."
        );
        assert!(said(vec![lost("labels", None)]).ends_with("goes on without."));
    }

    #[test]
    fn its_text_wraps_beside_the_buttons_and_they_answer() {
        let text = vec!["a long line of words ".repeat(20)];
        let ctx = egui::Context::default();
        let width = 500.0;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 400.0));
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut answer = None;
            let mut rest = screen;
            crate::egui_test_frames::run_ui(&ctx, input, |ui| {
                answer = draw(ui, egui::Id::unique("notice"), &text);
                rest = ui.available_rect_before_wrap();
            });
            (answer, rest)
        };
        frame(vec![]);
        let (_, rest) = frame(vec![]);
        let height = rest.min.y;
        assert!(height > 40.0 && height < 200.0, "several lines: {height}");
        let at = egui::pos2(width - 16.0, height * 0.5);
        frame(vec![egui::Event::PointerMoved(at)]);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![press(true)]);
        assert_eq!(frame(vec![press(false)]).0, Some(Answer::Dismiss));
    }
}
