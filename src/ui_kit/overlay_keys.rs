//! Which of the overlays open over each other (dialogs, pickers, the command
//! palette) Escape closes: the one opened last, which is the one on top.

/// The open overlays of one window, the topmost last, each with the pass it
/// was last drawn in (`drawn_pass_nr`: they stay open in a minimized window).
#[derive(Clone, Default)]
struct OpenOverlays {
    open: Vec<(egui::Id, u64)>,
    /// The last pass any was drawn in, also one that closed in it.
    last_drawn: Option<u64>,
}

impl OpenOverlays {
    /// `id` is drawn in `pass`: one that was not open goes on top, and those
    /// not drawn since the pass before are gone.
    fn seen(&mut self, id: egui::Id, pass: u64) {
        self.last_drawn = Some(pass);
        self.open.retain(|(_, seen)| seen + 1 >= pass);
        match self.open.iter_mut().find(|(open, _)| *open == id) {
            Some((_, seen)) => *seen = pass,
            None => self.open.push((id, pass)),
        }
    }

    fn on_top(&self) -> Option<egui::Id> {
        self.open.last().map(|(id, _)| *id)
    }

    fn close(&mut self, id: egui::Id) {
        self.open.retain(|(open, _)| *open != id);
    }
}

fn slot(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique("open_overlays").with(ctx.viewport_id())
}

/// Whether any overlay was drawn in this frame of the window, or in the last
/// one before it was minimized.
pub fn any_overlay_drawn(ctx: &egui::Context) -> bool {
    let (slot, pass) = (slot(ctx), super::just_shown::drawn_pass_nr(ctx));
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<OpenOverlays>(slot)
            .last_drawn
            == Some(pass)
    })
}

/// Whether the overlay `id` is the one opened last of those open, the one
/// that has the keyboard.
pub fn is_top_overlay(ctx: &egui::Context, id: egui::Id) -> bool {
    let slot = slot(ctx);
    ctx.data_mut(|data| data.get_temp_mut_or_default::<OpenOverlays>(slot).on_top() == Some(id))
}

/// Whether Escape was pressed for the overlay `id`, taking the key if so. An
/// open menu or drop-down takes it first. Every overlay calls this once in
/// each frame it is open.
pub(super) fn escape_closes(ctx: &egui::Context, id: egui::Id) -> bool {
    let slot = slot(ctx);
    let pass = super::just_shown::drawn_pass_nr(ctx);
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<OpenOverlays>(slot)
            .seen(id, pass)
    });
    let closes = is_top_overlay(ctx, id)
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if closes {
        ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<OpenOverlays>(slot).close(id);
        });
    }
    closes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egui_test_frames::run_pass;

    /// One frame with `open` drawn in that order; which of them close.
    fn frame(ctx: &egui::Context, open: &[&str], escape: bool) -> Vec<String> {
        let mut closed = Vec::new();
        let input = egui::RawInput {
            events: escape
                .then_some(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .into_iter()
                .collect(),
            ..Default::default()
        };
        run_pass(ctx, input, |ctx| {
            for name in open {
                if escape_closes(ctx, egui::Id::unique(name)) {
                    closed.push((*name).to_owned());
                }
            }
        });
        closed
    }

    #[test]
    fn escape_closes_the_one_opened_last_whatever_the_order_drawn() {
        let ctx = egui::Context::default();
        assert!(frame(&ctx, &["settings"], false).is_empty());
        assert!(frame(&ctx, &["settings", "palette"], false).is_empty());
        assert_eq!(frame(&ctx, &["settings", "palette"], true), ["palette"]);
        assert_eq!(frame(&ctx, &["settings"], true), ["settings"]);
        // Opened the other way round, drawn in the same order.
        assert!(frame(&ctx, &["palette"], false).is_empty());
        assert!(frame(&ctx, &["settings", "palette"], false).is_empty());
        assert_eq!(frame(&ctx, &["settings", "palette"], true), ["settings"]);
    }

    /// The bug: both were taken for new once a minimized window was back, and
    /// the one drawn last was on top.
    #[test]
    fn the_one_on_top_stays_there_while_the_window_draws_nothing() {
        let ctx = egui::Context::default();
        frame(&ctx, &["palette"], false);
        frame(&ctx, &["settings", "palette"], false);
        for _ in 0..3 {
            run_pass(&ctx, egui::RawInput::default(), super::super::nothing_drawn);
        }
        frame(&ctx, &["settings", "palette"], false);
        assert_eq!(frame(&ctx, &["settings", "palette"], true), ["settings"]);
    }

    #[test]
    fn none_is_drawn_before_the_first() {
        let ctx = egui::Context::default();
        for (open, drawn) in [(None, false), (Some("settings"), true), (None, false)] {
            run_pass(&ctx, egui::RawInput::default(), |ctx| {
                open.map(|name| escape_closes(ctx, egui::Id::unique(name)));
                assert_eq!(any_overlay_drawn(ctx), drawn);
            });
        }
    }

    #[test]
    fn one_that_closed_another_way_is_forgotten() {
        let ctx = egui::Context::default();
        frame(&ctx, &["settings", "palette"], false);
        frame(&ctx, &["settings"], false);
        frame(&ctx, &["settings"], false);
        assert_eq!(frame(&ctx, &["settings"], true), ["settings"]);
    }
}
