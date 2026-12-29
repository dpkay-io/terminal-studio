use std::borrow::Cow;

use crate::app::closed_sessions::{ClosedSessionManifest, ClosedSessionRecord};
use crate::theme;
use crate::ui_kit::{self, MenuItem};

use super::super::App;

/// The longest folder path shown whole, in bytes.
const MAX_CWD_BYTES: usize = 50;
const CUT_MARK: &str = "...";

/// A folder path as its row shows it: the end of a long one.
fn shown_cwd(cwd: &str) -> Cow<'_, str> {
    if cwd.len() <= MAX_CWD_BYTES {
        return cwd.into();
    }
    let from = cwd.len() + CUT_MARK.len() - MAX_CWD_BYTES;
    // The cut may fall inside a character of several bytes: leave that one out.
    let from = cwd.ceil_char_boundary(from);
    format!("{CUT_MARK}{}", &cwd[from..]).into()
}

/// What the picker was asked to do with a record, by its id.
#[derive(Default)]
struct Asked {
    restore: Option<u64>,
    delete: Option<u64>,
}

/// The records that `query` finds, by their place in `records`: in the name,
/// the folder, the workspace or the shell, in any case.
fn matching(records: &[ClosedSessionRecord], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let found = |text: &str| text.to_lowercase().contains(&query);
    let matches = |r: &ClosedSessionRecord| {
        query.is_empty()
            || found(&r.title)
            || found(&r.cwd.to_string_lossy())
            || found(r.workspace_name.as_deref().unwrap_or(""))
            || found(&r.shell)
    };
    (0..records.len())
        .filter(|&i| matches(&records[i]))
        .collect()
}

/// Which of `count` rows is selected after Up and Down.
fn moved_selection(selected: usize, count: usize, up: bool, down: bool) -> usize {
    let Some(last) = count.checked_sub(1) else {
        return 0;
    };
    let selected = if up {
        selected.saturating_sub(1)
    } else {
        selected
    };
    let selected = if down { selected + 1 } else { selected };
    selected.min(last)
}

/// A record's name, when it was closed and from which workspace.
fn title_line(
    ui: &mut egui::Ui,
    record: &ClosedSessionRecord,
    small: impl Fn(String, egui::Color32) -> egui::RichText,
    title_colour: egui::Color32,
) {
    let t = theme::active();
    ui.horizontal(|ui| {
        ui.label(ui_kit::label(&record.title).color(title_colour));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(small(format_relative_time(record.closed_at), t.subtext0));
            if let Some(ws_name) = &record.workspace_name {
                ui.label(small(ws_name.clone(), t.fg_path));
            }
        });
    });
}

/// One record, two lines high: its row, to be clicked.
fn record_row(
    ui: &mut egui::Ui,
    record: &ClosedSessionRecord,
    selected: bool,
    width: f32,
) -> egui::Response {
    let t = theme::active();
    let bg = if selected {
        t.surface1
    } else {
        egui::Color32::TRANSPARENT
    };
    let on_row = |colour| theme::readable_on(colour, t.bg_term.blend(bg));
    let small = |text: String, colour| {
        egui::RichText::new(text)
            .size(theme::FONT_UI_SM)
            .color(on_row(colour))
    };
    let frame = egui::Frame::NONE
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(theme::R_SM))
        .inner_margin(theme::margin_xy(theme::SP_3, theme::SP_2));
    let lines = |ui: &mut egui::Ui| {
        ui.set_min_width(width);
        ui.vertical(|ui| {
            title_line(ui, record, small, on_row(t.text));
            ui.horizontal(|ui| {
                let cwd = record.cwd.to_string_lossy();
                ui.label(small(shown_cwd(&cwd).into_owned(), t.subtext0));
                let lines = format_line_count(record.line_count);
                ui.label(small(
                    format!("{}  {lines} lines", record.shell),
                    t.subtext0,
                ));
            });
        });
    };
    let drawn = ui.horizontal(|ui| {
        frame.show(ui, lines);
    });
    let id = egui::Id::unique(("closed_sess_row", record.id));
    ui.interact(drawn.response.rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row's click and its menu.
fn row_answers(row: &egui::Response, id: u64, asked: &mut Asked) {
    if row.clicked() {
        asked.restore = Some(id);
    }
    row.context_menu(|ui| {
        if MenuItem::new("Restore").clicked(ui) {
            asked.restore = Some(id);
            ui.close();
        }
        if MenuItem::new("Delete from history").clicked(ui) {
            asked.delete = Some(id);
            ui.close();
        }
    });
}

impl App {
    pub(in crate::app) fn render_closed_sessions_picker(&mut self, ctx: &egui::Context) {
        if !self.show_closed_sessions {
            return;
        }

        if self.closed_sessions_cache.is_none() {
            self.closed_sessions_cache = Some(ClosedSessionManifest::load());
        }

        let screen_rect = ctx.content_rect();
        let t = theme::active();

        let room = ui_kit::overlay_room(ctx);
        let dialog_w = (screen_rect.width() * 0.5).clamp(360.0, 560.0).min(room.x);
        let dialog_h = (screen_rect.height() * 0.6).clamp(240.0, 520.0).min(room.y);

        let mut asked = Asked::default();
        let id = self.vp_id("closed_sessions_dialog");
        let place = ui_kit::OverlayPlace::Top { width: dialog_w };
        let closes = ui_kit::overlay(ctx, id, place, true, |ui, keys| {
            egui::Frame::popup(ui.style())
                .fill(t.bg_term)
                .corner_radius(egui::CornerRadius::same(theme::R_LG))
                .stroke(egui::Stroke::new(theme::STROKE_THIN, t.surface2))
                .inner_margin(theme::margin_same(theme::SP_4))
                .show(ui, |ui| {
                    let inner_w = (dialog_w - theme::SP_4 * 2.0).max(0.0);
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.set_max_height(dialog_h);
                    asked = self.closed_sessions_contents(ui, keys, dialog_w, dialog_h);
                });
        });

        if closes.is_some() {
            self.close_closed_sessions_picker();
        }
        if let Some(id) = asked.restore {
            self.close_closed_sessions_picker();
            self.restore_closed_session(id);
        }

        if let Some(id) = asked.delete {
            if let Some(ref mut manifest) = self.closed_sessions_cache {
                manifest.remove(id);
                manifest.save();
            }
        }
    }

    /// The search box and the records it finds, as picked by the keyboard or
    /// the mouse.
    fn closed_sessions_contents(
        &mut self,
        ui: &mut egui::Ui,
        keys: &ui_kit::OverlayKeys<'_>,
        dialog_w: f32,
        dialog_h: f32,
    ) -> Asked {
        // Up/down/enter navigation, taken before the search box sees them.
        let up = keys.take(egui::Modifiers::NONE, egui::Key::ArrowUp);
        let down = keys.take(egui::Modifiers::NONE, egui::Key::ArrowDown);
        let enter = keys.take(egui::Modifiers::NONE, egui::Key::Enter);

        let search_id = self.vp_id("closed_sessions_search");
        let resp = ui_kit::FramedSearch::new(search_id, &mut self.closed_sessions_query)
            .hint("Search closed sessions...")
            .show(ui);
        if !resp.has_focus() && keys.on_top() {
            resp.request_focus();
        }

        ui.add_space(theme::SP_3);

        let records = self
            .closed_sessions_cache
            .as_ref()
            .map(|m| &m.records[..])
            .unwrap_or(&[]);
        let filtered = matching(records, &self.closed_sessions_query);
        let selected = &mut self.closed_sessions_selected;
        *selected = moved_selection(*selected, filtered.len(), up, down);

        let mut asked = Asked::default();
        if enter {
            asked.restore = filtered.get(*selected).map(|&idx| records[idx].id);
        }

        if filtered.is_empty() {
            ui.add_space(theme::SP_4);
            ui.label(ui_kit::secondary("No recently closed sessions"));
            return asked;
        }
        let row_w = (dialog_w - theme::SP_4 * 4.0).max(0.0);
        egui::ScrollArea::vertical()
            .id_salt("closed_sessions_scroll")
            .max_height(dialog_h - 60.0)
            .show(ui, |ui| {
                for (list_idx, &record_idx) in filtered.iter().enumerate() {
                    let record = &records[record_idx];
                    let row = record_row(ui, record, list_idx == *selected, row_w);
                    row_answers(&row, record.id, &mut asked);
                }
            });
        asked
    }

    fn close_closed_sessions_picker(&mut self) {
        self.show_closed_sessions = false;
        self.closed_sessions_query.clear();
        self.closed_sessions_selected = 0;
        self.closed_sessions_cache = None;
    }
}

fn format_relative_time(epoch_secs: u64) -> String {
    let now = crate::clock::system_now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let diff = now.saturating_sub(epoch_secs);

    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}

fn format_line_count(count: usize) -> String {
    if count >= 1000 {
        format!("{:.1}k", count as f64 / 1000.0)
    } else {
        count.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_folder_is_shown_whole() {
        assert_eq!(shown_cwd(""), "");
        let longest = "a".repeat(MAX_CWD_BYTES);
        assert_eq!(shown_cwd(&longest), longest);
    }

    #[test]
    fn a_long_folder_shows_its_end() {
        let shown = shown_cwd("/Users/someone/projects/with/a/long/path/to/the/folder/alpha");
        assert_eq!(shown, "...e/projects/with/a/long/path/to/the/folder/alpha");
        assert_eq!(shown.len(), MAX_CWD_BYTES);
    }

    #[test]
    fn a_long_folder_is_never_cut_inside_a_character() {
        for name in ["\u{30c6}", "\u{e9}", "\u{1f600}"] {
            for ascii in 0..5 {
                let cwd = format!("{}{}", "a".repeat(ascii), name.repeat(40));
                let shown = shown_cwd(&cwd);
                assert!(shown.len() <= MAX_CWD_BYTES);
                assert!(cwd.ends_with(shown.strip_prefix(CUT_MARK).expect("cut")));
            }
        }
    }

    fn record(title: &str, cwd: &str, workspace: Option<&str>) -> ClosedSessionRecord {
        serde_json::from_value(serde_json::json!({
            "id": 1, "closed_at": 0, "title": title, "cwd": cwd, "shell": "zsh",
            "workspace_id": null, "workspace_name": workspace, "cols": 80, "rows": 24,
            "line_count": 0, "scrollback_file": null, "claude_session_id": null
        }))
        .expect("a record")
    }

    #[test]
    fn a_record_is_found_by_each_thing_it_shows_in_any_case() {
        let records = [
            record("Apple", "/work/pear", Some("Plum")),
            record("fig", "/x", None),
        ];
        for query in ["app", "PEAR", "plu"] {
            assert_eq!(matching(&records, query), [0], "{query}");
        }
        assert_eq!(matching(&records, "zsh"), [0, 1]);
        assert_eq!(matching(&records, ""), [0, 1]);
        assert!(matching(&records, "kiwi").is_empty());
    }

    #[test]
    fn up_and_down_stay_within_the_rows() {
        assert_eq!(moved_selection(0, 3, true, false), 0);
        assert_eq!(moved_selection(1, 3, true, false), 0);
        assert_eq!(moved_selection(1, 3, false, true), 2);
        assert_eq!(moved_selection(2, 3, false, true), 2);
        assert_eq!(moved_selection(1, 3, true, true), 1);
        assert_eq!(moved_selection(7, 3, false, false), 2, "fewer were found");
        assert_eq!(moved_selection(2, 0, false, true), 0);
    }

    #[test]
    fn times_and_line_counts_are_rounded_down() {
        let now = crate::clock::system_now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after the epoch")
            .as_secs();
        for (ago, shown) in [
            (0, "just now"),
            (90, "1m ago"),
            (7_300, "2h ago"),
            (200_000, "2d ago"),
        ] {
            assert_eq!(format_relative_time(now - ago), shown);
        }
        assert_eq!(format_line_count(999), "999");
        assert_eq!(format_line_count(1_250), "1.2k");
    }
}
