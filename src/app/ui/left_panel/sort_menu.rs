//! The ⇅ button in the session and workspace list headers: a menu of the
//! list's sorts, the current one ticked.

use crate::theme;

/// The sort button's icon.
pub(super) const SORT_ICON: &str = "\u{21C5}";

/// The button's hover text for the current sort.
fn tooltip(current: &str) -> String {
    format!("Sort: {current}")
}

/// Draws the sort button; a pick changes `*current`. Returns whether it did.
pub(super) fn sort_menu_button<S: Copy + PartialEq>(
    ui: &mut egui::Ui,
    current: &mut S,
    all: &[S],
    label: fn(S) -> &'static str,
) -> bool {
    let mut picked = None;
    let response = ui
        .menu_button(
            egui::RichText::new(SORT_ICON).size(theme::FONT_UI_MD),
            |ui| {
                for &sort in all {
                    if crate::ui_kit::radio(ui, *current == sort, label(sort)).clicked() {
                        picked = Some(sort);
                        ui.close();
                    }
                }
            },
        )
        .response;
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip(label(*current)));
    match picked {
        Some(sort) if sort != *current => {
            *current = sort;
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ui::left_panel::list_sort::SessionSort;
    use crate::egui_test_frames::run_ui;

    fn click(pos: egui::Pos2) -> egui::RawInput {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        egui::RawInput {
            events: vec![egui::Event::PointerMoved(pos), press(true), press(false)],
            ..Default::default()
        }
    }

    /// Where each painted text sits, by its text.
    fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    text.galley.rect.translate(text.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    }

    fn rect_of(output: &egui::FullOutput, wanted: &str) -> Option<egui::Rect> {
        texts(output)
            .into_iter()
            .find(|(text, _)| text == wanted)
            .map(|(_, rect)| rect)
    }

    /// One frame of the button over `sort`; whether it reported a change.
    fn frame(
        ctx: &egui::Context,
        input: egui::RawInput,
        sort: &mut SessionSort,
    ) -> (egui::FullOutput, bool) {
        let mut changed = false;
        let output = run_ui(ctx, input, |ui| {
            changed = sort_menu_button(ui, sort, &SessionSort::ALL, SessionSort::label);
        });
        (output, changed)
    }

    #[test]
    fn picking_a_sort_in_the_menu_changes_it() {
        let ctx = egui::Context::default();
        let mut sort = SessionSort::Auto;
        let (first, _) = frame(&ctx, egui::RawInput::default(), &mut sort);
        let button = rect_of(&first, SORT_ICON).expect("the button shows its icon");
        let (opened, changed) = frame(&ctx, click(button.center()), &mut sort);
        assert!(!changed, "opening the menu picks nothing");
        // The menu is drawn the frame after the click opened it.
        let (menu, _) = if rect_of(&opened, "Name").is_some() {
            (opened, false)
        } else {
            frame(&ctx, egui::RawInput::default(), &mut sort)
        };
        for sort in SessionSort::ALL {
            assert!(rect_of(&menu, sort.label()).is_some(), "{sort:?} is listed");
        }
        let name = rect_of(&menu, "Name").expect("Name is listed");
        let (_, changed) = frame(&ctx, click(name.center()), &mut sort);
        assert!(changed);
        assert_eq!(sort, SessionSort::Name);
    }

    #[test]
    fn picking_the_current_sort_changes_nothing() {
        let ctx = egui::Context::default();
        let mut sort = SessionSort::Name;
        let (first, _) = frame(&ctx, egui::RawInput::default(), &mut sort);
        let button = rect_of(&first, SORT_ICON).expect("the button shows its icon");
        let (opened, _) = frame(&ctx, click(button.center()), &mut sort);
        let (menu, _) = if rect_of(&opened, "Name").is_some() {
            (opened, false)
        } else {
            frame(&ctx, egui::RawInput::default(), &mut sort)
        };
        let name = rect_of(&menu, "Name").expect("Name is listed");
        let (_, changed) = frame(&ctx, click(name.center()), &mut sort);
        assert!(!changed, "no save for the same sort");
        assert_eq!(sort, SessionSort::Name);
    }

    #[test]
    fn the_hover_text_names_the_current_sort() {
        assert_eq!(tooltip("Name"), "Sort: Name");
    }
}
