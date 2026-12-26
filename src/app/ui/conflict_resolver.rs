use crate::app::conflict_pane::ConflictResolverState;
use crate::app::conflict_parser::{ConflictBlock, Line, Resolution};
use crate::theme;

/// Said when a choice was not written because the file is another by now.
pub(in crate::app) const CHANGED_OUTSIDE: &str =
    "This file was changed outside the app, so nothing was written. It is shown as it is now.";

/// Said while the file has conflicts this pane can't resolve.
const UNCLEAR: &str = "A conflict here holds a line that looks like one of git's markers, \
     so its two sides can't be told apart. Resolve it in an editor.";

#[derive(Clone, Debug)]
pub(in crate::app) enum ConflictAction {
    Single {
        conflict_index: usize,
        resolution: Resolution,
    },
    AllOurs,
    AllTheirs,
}

/// Return value from `render_conflict_resolver` so callers can apply deferred state changes.
pub(in crate::app) struct ConflictResolverResult {
    /// A conflict block was resolved.
    pub action: Option<ConflictAction>,
    /// The user toggled the view mode; apply this new value to the pane state.
    pub view_toggle: Option<bool>,
}

/// The theme a conflict's lines are drawn with, and the pane's zoom, which
/// their sizes follow (`px`). The toolbar above them keeps its size, as every
/// pane header does.
struct Zoomed<'a> {
    theme: &'a theme::Theme,
    zoom: f32,
}

impl Zoomed<'_> {
    /// `v` (a size or space token) at the pane's zoom.
    fn px(&self, v: f32) -> f32 {
        v * self.zoom
    }
}

impl std::ops::Deref for Zoomed<'_> {
    type Target = theme::Theme;
    fn deref(&self) -> &theme::Theme {
        self.theme
    }
}

/// How far the file is resolved.
fn progress_text(resolved: usize, total: usize) -> String {
    match total {
        0 => "No conflicts left".into(),
        _ => format!("{resolved}/{total} resolved"),
    }
}

/// The conflict resolver pane: its toolbar, then the file's lines at `zoom`
/// (1.0: as designed).
pub(in crate::app) fn render_conflict_resolver(
    ui: &mut egui::Ui,
    state: &ConflictResolverState,
    zoom: f32,
) -> ConflictResolverResult {
    let pane_rect = ui.max_rect();
    let t = theme::active();
    ui.painter().rect_filled(pane_rect, 0.0, t.bg_term);

    let mut action: Option<ConflictAction> = None;
    let mut view_toggle: Option<bool> = None;

    title_row(ui, state, t);
    ui.horizontal_wrapped(|ui| {
        let modes = [(false, "Inline"), (true, "Side by Side")];
        for (side_by_side, label) in modes {
            let active = state.side_by_side == side_by_side;
            let fill = if active { t.accent } else { t.surface1 };
            if choice_button(ui, label, fill, theme::FONT_UI_SM) && !active {
                view_toggle = Some(side_by_side);
            }
        }
        if state.resolved_count < state.content.total_conflicts {
            ui.add_space(theme::SP_4);
            if choice_button(ui, "All Ours", t.success, theme::FONT_UI_SM) {
                action = Some(ConflictAction::AllOurs);
            }
            if choice_button(ui, "All Theirs", t.error, theme::FONT_UI_SM) {
                action = Some(ConflictAction::AllTheirs);
            }
        }
    });
    let notices = [
        (state.changed_outside, CHANGED_OUTSIDE),
        (state.content.unclear > 0, UNCLEAR),
    ];
    for (_, notice) in notices.iter().filter(|(applies, _)| *applies) {
        ui.label(
            egui::RichText::new(*notice)
                .size(theme::FONT_UI_SM)
                .color(t.warning),
        );
    }
    ui.separator();

    let side_by_side = state.side_by_side;
    let total_conflicts = state.content.total_conflicts;

    // ── Scrollable content ──
    egui::ScrollArea::both()
        .id_salt(("conflict_scroll", state.path.display().to_string()))
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let t = &Zoomed { theme: t, zoom };
            let mut line_number: usize = 1;
            for block in &state.content.blocks {
                match block {
                    ConflictBlock::Context { lines } => {
                        for line in lines {
                            render_context_line(ui, line_number, line.text(), t);
                            line_number += 1;
                        }
                    }
                    ConflictBlock::Conflict {
                        index,
                        ours_lines,
                        theirs_lines,
                        ours_label,
                        theirs_label,
                        resolved,
                        ..
                    } => {
                        if let Some(resolution) = resolved {
                            if side_by_side {
                                render_resolved_block_sbs(
                                    ui,
                                    &mut line_number,
                                    ours_lines,
                                    theirs_lines,
                                    resolution,
                                    t,
                                );
                            } else {
                                render_resolved_block(
                                    ui,
                                    &mut line_number,
                                    ours_lines,
                                    theirs_lines,
                                    resolution,
                                    t,
                                );
                            }
                        } else if side_by_side {
                            let block_action = render_conflict_block_sbs(
                                ui,
                                *index,
                                ours_lines,
                                theirs_lines,
                                ours_label,
                                theirs_label,
                                total_conflicts,
                                t,
                            );
                            if action.is_none() {
                                action = block_action;
                            }
                        } else {
                            let block_action = render_conflict_block(
                                ui,
                                *index,
                                ours_lines,
                                theirs_lines,
                                ours_label,
                                theirs_label,
                                total_conflicts,
                                t,
                            );
                            if action.is_none() {
                                action = block_action;
                            }
                        }
                    }
                }
            }
        });

    ConflictResolverResult {
        action,
        view_toggle,
    }
}

/// The file, cut at the pane's edge (whole on hover), and how far it is
/// resolved.
fn title_row(ui: &mut egui::Ui, state: &ConflictResolverState, t: &theme::Theme) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(theme::SP_4);
            let progress = progress_text(state.resolved_count, state.conflicts());
            let colour = if state.all_resolved() {
                t.success
            } else {
                t.subtext0
            };
            ui.label(
                egui::RichText::new(progress)
                    .size(theme::FONT_UI_SM)
                    .color(colour),
            );
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let title = egui::RichText::new(format!("\u{26A0} {}", state.path.display()))
                    .strong()
                    .size(theme::FONT_UI_LG)
                    .color(t.warning);
                ui.add(egui::Label::new(title).truncate());
            });
        });
    });
}

/// A filled button whose text reads on `fill`.
fn choice_button(ui: &mut egui::Ui, label: &str, fill: egui::Color32, size: f32) -> bool {
    let text = theme::text_on([fill.r(), fill.g(), fill.b()]);
    let label = egui::RichText::new(label).size(size).color(text);
    let button = egui::Button::new(label)
        .fill(fill)
        .corner_radius(theme::R_SM);
    ui.add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Above a conflict: which one it is, and right after it the sides to choose
/// from, so that they are in view beside lines of any length.
fn choices_bar(
    ui: &mut egui::Ui,
    conflict_index: usize,
    total_conflicts: usize,
    t: &Zoomed<'_>,
) -> Option<ConflictAction> {
    let mut action = None;
    egui::Frame::NONE
        .fill(t.surface1)
        .corner_radius(egui::CornerRadius {
            nw: theme::R_SM,
            ne: theme::R_SM,
            sw: theme::R_NONE,
            se: theme::R_NONE,
        })
        .inner_margin(theme::margin_xy(t.px(theme::SP_3), t.px(theme::SP_1)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let number = conflict_index + 1;
                ui.label(
                    egui::RichText::new(format!("CONFLICT {number}/{total_conflicts}"))
                        .strong()
                        .size(t.px(theme::FONT_UI_SM))
                        .color(t.text),
                );
                ui.add_space(t.px(theme::SP_2));
                for (label, fill, resolution) in [
                    ("Ours", t.success, Resolution::Ours),
                    ("Theirs", t.error, Resolution::Theirs),
                    ("Both", t.accent, Resolution::Both),
                ] {
                    if choice_button(ui, label, fill, t.px(theme::FONT_UI_SM)) {
                        action = Some(ConflictAction::Single {
                            conflict_index,
                            resolution,
                        });
                    }
                }
            });
        });
    action
}

fn render_context_line(ui: &mut egui::Ui, line_number: usize, content: &str, t: &Zoomed<'_>) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("{:>4} ", line_number))
                .monospace()
                .size(t.px(theme::FONT_TERM))
                .color(t.overlay0),
        );
        ui.label(
            egui::RichText::new(content)
                .monospace()
                .size(t.px(theme::FONT_TERM))
                .color(t.text),
        );
    });
}

fn render_resolved_block(
    ui: &mut egui::Ui,
    line_number: &mut usize,
    ours_lines: &[Line],
    theirs_lines: &[Line],
    resolution: &Resolution,
    t: &Zoomed<'_>,
) {
    let label = match resolution {
        Resolution::Ours => "Resolved: Ours",
        Resolution::Theirs => "Resolved: Theirs",
        Resolution::Both => "Resolved: Both",
    };
    let resolved_bg = theme::blend_colors(t.surface0, t.overlay0, 0.08);

    egui::Frame::NONE
        .fill(resolved_bg)
        .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(t.px(theme::SP_2));
                ui.label(
                    egui::RichText::new(label)
                        .size(t.px(theme::FONT_UI_SM))
                        .color(t.overlay0)
                        .italics(),
                );
            });
            let primary_lines = match resolution {
                Resolution::Ours => ours_lines,
                Resolution::Theirs => theirs_lines,
                Resolution::Both => ours_lines,
            };
            for line in primary_lines {
                render_context_line(ui, *line_number, line.text(), t);
                *line_number += 1;
            }
            if matches!(resolution, Resolution::Both) {
                for line in theirs_lines {
                    render_context_line(ui, *line_number, line.text(), t);
                    *line_number += 1;
                }
            }
        });
}

fn render_resolved_block_sbs(
    ui: &mut egui::Ui,
    line_number: &mut usize,
    ours_lines: &[Line],
    theirs_lines: &[Line],
    resolution: &Resolution,
    t: &Zoomed<'_>,
) {
    let label = match resolution {
        Resolution::Ours => "Resolved: Ours",
        Resolution::Theirs => "Resolved: Theirs",
        Resolution::Both => "Resolved: Both",
    };
    let resolved_bg = theme::blend_colors(t.surface0, t.overlay0, 0.08);

    egui::Frame::NONE
        .fill(resolved_bg)
        .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(t.px(theme::SP_2));
                ui.label(
                    egui::RichText::new(label)
                        .size(t.px(theme::FONT_UI_SM))
                        .color(t.overlay0)
                        .italics(),
                );
            });

            let col_width = (ui.available_width() - 2.0) / 2.0;
            let max_lines = ours_lines.len().max(theirs_lines.len());

            // Advance line_number by lines produced by the chosen resolution
            let ours_count = match resolution {
                Resolution::Ours | Resolution::Both => ours_lines.len(),
                Resolution::Theirs => 0,
            };
            let theirs_count = match resolution {
                Resolution::Theirs | Resolution::Both => theirs_lines.len(),
                Resolution::Ours => 0,
            };

            ui.horizontal(|ui| {
                // Left column (ours)
                ui.vertical(|ui| {
                    ui.set_width(col_width);
                    let ours_alpha: f32 = match resolution {
                        Resolution::Ours | Resolution::Both => 1.0,
                        Resolution::Theirs => 0.3,
                    };
                    for i in 0..max_lines {
                        if let Some(line) = ours_lines.get(i) {
                            let color = t.success.gamma_multiply(ours_alpha);
                            ui.label(
                                egui::RichText::new(line.text())
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM))
                                    .color(color),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(" ")
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM)),
                            );
                        }
                    }
                });

                // 2px separator
                let sep_height = ui.available_height().max(1.0);
                let (sep_rect, _) =
                    ui.allocate_exact_size(egui::vec2(2.0, sep_height), egui::Sense::hover());
                ui.painter().rect_filled(sep_rect, 0.0, t.overlay0);

                // Right column (theirs)
                ui.vertical(|ui| {
                    ui.set_width(col_width);
                    let theirs_alpha: f32 = match resolution {
                        Resolution::Theirs | Resolution::Both => 1.0,
                        Resolution::Ours => 0.3,
                    };
                    for i in 0..max_lines {
                        if let Some(line) = theirs_lines.get(i) {
                            let color = t.error.gamma_multiply(theirs_alpha);
                            ui.label(
                                egui::RichText::new(line.text())
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM))
                                    .color(color),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(" ")
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM)),
                            );
                        }
                    }
                });
            });

            *line_number += ours_count + theirs_count;
        });
}

#[allow(clippy::too_many_arguments)]
fn render_conflict_block_sbs(
    ui: &mut egui::Ui,
    conflict_index: usize,
    ours_lines: &[Line],
    theirs_lines: &[Line],
    ours_label: &str,
    theirs_label: &str,
    total_conflicts: usize,
    t: &Zoomed<'_>,
) -> Option<ConflictAction> {
    let ours_bg = theme::blend_colors(t.surface0, t.success, theme::BLEND_SUBTLE);
    let theirs_bg = theme::blend_colors(t.surface0, t.error, theme::BLEND_SUBTLE);

    let action = choices_bar(ui, conflict_index, total_conflicts, t);

    // Side-by-side columns
    let col_width = (ui.available_width() - 2.0) / 2.0;
    let max_lines = ours_lines.len().max(theirs_lines.len());

    ui.horizontal(|ui| {
        // Left column — OURS
        egui::Frame::NONE
            .fill(ours_bg)
            .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
            .show(ui, |ui| {
                ui.set_width(col_width);
                ui.horizontal(|ui| {
                    let (border_rect, _) = ui.allocate_exact_size(
                        egui::vec2(3.0, ui.spacing().interact_size.y),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(border_rect, 0.0, t.success);
                    ui.add_space(t.px(theme::SP_1));
                    ui.label(
                        egui::RichText::new(format!("\u{25C0} OURS ({})", ours_label))
                            .size(t.px(theme::FONT_UI_SM))
                            .strong()
                            .color(t.success),
                    );
                });
                for i in 0..max_lines {
                    ui.horizontal(|ui| {
                        let (border_rect, _) = ui.allocate_exact_size(
                            egui::vec2(3.0, ui.spacing().interact_size.y),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(border_rect, 0.0, t.success);
                        ui.add_space(t.px(theme::SP_1));
                        if let Some(line) = ours_lines.get(i) {
                            ui.label(
                                egui::RichText::new(line.text())
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM))
                                    .color(t.success),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(" ")
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM)),
                            );
                        }
                    });
                }
            });

        // 2px separator
        let sep_height = ui.available_height().max(1.0);
        let (sep_rect, _) =
            ui.allocate_exact_size(egui::vec2(2.0, sep_height), egui::Sense::hover());
        ui.painter().rect_filled(sep_rect, 0.0, t.overlay0);

        // Right column — THEIRS
        egui::Frame::NONE
            .fill(theirs_bg)
            .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
            .show(ui, |ui| {
                ui.set_width(col_width);
                ui.horizontal(|ui| {
                    let (border_rect, _) = ui.allocate_exact_size(
                        egui::vec2(3.0, ui.spacing().interact_size.y),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(border_rect, 0.0, t.error);
                    ui.add_space(t.px(theme::SP_1));
                    ui.label(
                        egui::RichText::new(format!("\u{25B6} THEIRS ({})", theirs_label))
                            .size(t.px(theme::FONT_UI_SM))
                            .strong()
                            .color(t.error),
                    );
                });
                for i in 0..max_lines {
                    ui.horizontal(|ui| {
                        let (border_rect, _) = ui.allocate_exact_size(
                            egui::vec2(3.0, ui.spacing().interact_size.y),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(border_rect, 0.0, t.error);
                        ui.add_space(t.px(theme::SP_1));
                        if let Some(line) = theirs_lines.get(i) {
                            ui.label(
                                egui::RichText::new(line.text())
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM))
                                    .color(t.error),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(" ")
                                    .monospace()
                                    .size(t.px(theme::FONT_TERM)),
                            );
                        }
                    });
                }
            });
    });

    action
}

#[allow(clippy::too_many_arguments)]
fn render_conflict_block(
    ui: &mut egui::Ui,
    conflict_index: usize,
    ours_lines: &[Line],
    theirs_lines: &[Line],
    ours_label: &str,
    theirs_label: &str,
    total_conflicts: usize,
    t: &Zoomed<'_>,
) -> Option<ConflictAction> {
    let ours_bg = theme::blend_colors(t.surface0, t.success, theme::BLEND_SUBTLE);
    let theirs_bg = theme::blend_colors(t.surface0, t.error, theme::BLEND_SUBTLE);

    let action = choices_bar(ui, conflict_index, total_conflicts, t);

    // Ours section
    egui::Frame::NONE
        .fill(ours_bg)
        .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(t.px(theme::SP_2));
                ui.label(
                    egui::RichText::new(format!("\u{25C0} OURS ({})", ours_label))
                        .size(t.px(theme::FONT_UI_SM))
                        .strong()
                        .color(t.success),
                );
            });
            for line in ours_lines {
                ui.horizontal(|ui| {
                    let (border_rect, _) = ui.allocate_exact_size(
                        egui::vec2(3.0, ui.spacing().interact_size.y),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(border_rect, 0.0, t.success);
                    ui.add_space(t.px(theme::SP_1));
                    ui.label(
                        egui::RichText::new(line.text())
                            .monospace()
                            .size(t.px(theme::FONT_TERM))
                            .color(t.success),
                    );
                });
            }
        });

    // Separator
    ui.horizontal(|ui| {
        ui.add_space(t.px(theme::SP_2));
        ui.label(
            egui::RichText::new("\u{2550}".repeat(30))
                .monospace()
                .size(t.px(theme::FONT_UI_SM))
                .color(t.overlay0),
        );
    });

    // Theirs section
    egui::Frame::NONE
        .fill(theirs_bg)
        .inner_margin(theme::margin_xy(0.0, t.px(theme::SP_1)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(t.px(theme::SP_2));
                ui.label(
                    egui::RichText::new(format!("\u{25B6} THEIRS ({})", theirs_label))
                        .size(t.px(theme::FONT_UI_SM))
                        .strong()
                        .color(t.error),
                );
            });
            for line in theirs_lines {
                ui.horizontal(|ui| {
                    let (border_rect, _) = ui.allocate_exact_size(
                        egui::vec2(3.0, ui.spacing().interact_size.y),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(border_rect, 0.0, t.error);
                    ui.add_space(t.px(theme::SP_1));
                    ui.label(
                        egui::RichText::new(line.text())
                            .monospace()
                            .size(t.px(theme::FONT_TERM))
                            .color(t.error),
                    );
                });
            }
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::content_zoom::ZOOM_DEFAULT;
    use crate::egui_test_frames::run_ui;

    const CONFLICTED: &str =
        "a\n<<<<<<< HEAD\nours line\n=======\ntheirs line\n>>>>>>> branch\nb\n";

    fn state(side_by_side: bool) -> ConflictResolverState {
        let path = std::path::PathBuf::from("/repo/conflicted.txt");
        ConflictResolverState {
            side_by_side,
            ..ConflictResolverState::showing(
                path,
                CONFLICTED,
                crate::app::conflict_parser::MARKER_LEN,
            )
        }
    }

    /// How tall every block of the conflicted file comes out at `zoom`.
    fn blocks_height(zoom: f32, side_by_side: bool) -> f32 {
        let state = state(side_by_side);
        let ctx = egui::Context::default();
        let mut h = 0.0;
        let _ = run_ui(&ctx, egui::RawInput::default(), |ui| {
            let t = &Zoomed {
                theme: theme::active(),
                zoom,
            };
            h = ui
                .vertical(|ui| {
                    for block in &state.content.blocks {
                        match block {
                            ConflictBlock::Context { lines } => {
                                for line in lines {
                                    render_context_line(ui, 1, line.text(), t);
                                }
                            }
                            ConflictBlock::Conflict {
                                index,
                                ours_lines,
                                theirs_lines,
                                ours_label,
                                theirs_label,
                                ..
                            } => {
                                let draw = if side_by_side {
                                    render_conflict_block_sbs
                                } else {
                                    render_conflict_block
                                };
                                let _ = draw(
                                    ui,
                                    *index,
                                    ours_lines,
                                    theirs_lines,
                                    ours_label,
                                    theirs_label,
                                    1,
                                    t,
                                );
                            }
                        }
                    }
                })
                .response
                .rect
                .height();
        });
        h
    }

    #[test]
    fn a_zoomed_conflict_is_bigger_both_ways() {
        for side_by_side in [false, true] {
            let normal = blocks_height(ZOOM_DEFAULT, side_by_side);
            let zoomed = blocks_height(2.0, side_by_side);
            assert!(
                zoomed > normal * 1.4,
                "side by side {side_by_side}: {zoomed} vs {normal}"
            );
        }
    }

    #[test]
    fn a_file_without_conflicts_says_so() {
        assert_eq!(progress_text(1, 2), "1/2 resolved");
        assert_eq!(progress_text(0, 0), "No conflicts left");
    }

    #[test]
    fn the_whole_pane_draws_zoomed() {
        for side_by_side in [false, true] {
            let ctx = egui::Context::default();
            let state = state(side_by_side);
            let _ = run_ui(&ctx, egui::RawInput::default(), |ui| {
                let r = render_conflict_resolver(ui, &state, 2.0);
                assert!(r.action.is_none() && r.view_toggle.is_none());
            });
        }
    }

    /// The texts painted by a pane `width` wide, and where.
    fn texts_at(width: f32, state: &ConflictResolverState) -> Vec<(String, egui::Rect)> {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        let draw = || {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            run_ui(&ctx, input, |ui| {
                let _ = render_conflict_resolver(ui, state, ZOOM_DEFAULT);
            })
        };
        draw();
        let texts = draw()
            .shapes
            .into_iter()
            .filter_map(|shape| match shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_string(),
                    text.visual_bounding_rect().intersect(shape.clip_rect),
                )),
                _ => None,
            });
        texts.filter(|(_, rect)| rect.is_positive()).collect()
    }

    /// The bug: in a narrow pane, or beside a long line, the choices were out
    /// of view.
    #[test]
    fn every_choice_is_in_view_in_a_narrow_pane_beside_long_lines() {
        const NARROW: f32 = 320.0;
        let long = "x".repeat(400);
        let text = CONFLICTED.replace("ours line", &long);
        let path = std::path::PathBuf::from("/a/long/way/down/in/the/repo/conflicted.txt");
        for side_by_side in [false, true] {
            let state = ConflictResolverState {
                side_by_side,
                ..ConflictResolverState::showing(
                    path.clone(),
                    &text,
                    crate::app::conflict_parser::MARKER_LEN,
                )
            };
            let texts = texts_at(NARROW, &state);
            for label in [
                "Side by Side",
                "All Ours",
                "All Theirs",
                "Ours",
                "Theirs",
                "Both",
            ] {
                let (_, rect) = texts
                    .iter()
                    .find(|(text, _)| text == label)
                    .unwrap_or_else(|| panic!("{label} is not in view"));
                assert!(rect.right() <= NARROW, "{label} ends at {rect:?}");
            }
        }
    }
}
