//! A key pressed while the terminals have the keyboard: a shortcut of the
//! app, a move between splits, or the terminal's.

use crate::app::layout_shortcuts::LayoutRequests;
use crate::app::{input, App};
use crate::editor_group::NavigationDir;

/// Alt and an arrow move the focus to the split that way.
fn split_direction(key: egui::Key, modifiers: &egui::Modifiers) -> Option<NavigationDir> {
    if !modifiers.alt || modifiers.ctrl || modifiers.shift {
        return None;
    }
    match key {
        egui::Key::ArrowLeft => Some(NavigationDir::Left),
        egui::Key::ArrowRight => Some(NavigationDir::Right),
        egui::Key::ArrowUp => Some(NavigationDir::Up),
        egui::Key::ArrowDown => Some(NavigationDir::Down),
        _ => None,
    }
}

impl App {
    pub(super) fn terminal_key(
        &mut self,
        ctx: &egui::Context,
        session: Option<u32>,
        key: egui::Key,
        modifiers: &egui::Modifiers,
        layout: &mut LayoutRequests,
    ) {
        match self.shortcut_registry.match_event(&key, modifiers) {
            Some(action) if action.arranges_layout() => {
                self.apply_layout_shortcut(action, layout);
            }
            // Also a global one, when its chord is a key held back from egui
            // (`raw_input_hook`).
            Some(action) => self.run_action(action, ctx),
            None => {
                // With no split that way the arrow is the terminal's.
                let moved = split_direction(key, modifiers)
                    .is_some_and(|dir| self.focus_split_towards(dir, ctx));
                if !moved {
                    self.press_terminal_key(session, &key, modifiers);
                }
            }
        }
    }

    /// Ctrl+X (and, on Windows, Shift+Delete) arrives as Cut.
    pub(super) fn cut_in_terminal(&mut self, ctx: &egui::Context, session: Option<u32>) {
        let modifiers = ctx.input(|i| i.modifiers);
        if let Some((key, modifiers)) = input::cut_key(&modifiers) {
            self.press_terminal_key(session, &key, &modifiers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    #[test]
    fn alt_and_an_arrow_alone_move_between_splits() {
        let alt = Modifiers::ALT;
        for (key, dir) in [
            (Key::ArrowLeft, NavigationDir::Left),
            (Key::ArrowRight, NavigationDir::Right),
            (Key::ArrowUp, NavigationDir::Up),
            (Key::ArrowDown, NavigationDir::Down),
        ] {
            assert_eq!(split_direction(key, &alt), Some(dir));
            assert_eq!(split_direction(key, &Modifiers::NONE), None);
            assert_eq!(split_direction(key, &(alt | Modifiers::SHIFT)), None);
            assert_eq!(split_direction(key, &(alt | Modifiers::CTRL)), None);
        }
        assert_eq!(split_direction(Key::A, &alt), None);
    }
}
