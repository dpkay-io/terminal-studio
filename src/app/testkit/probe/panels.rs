//! The side panels of each window, as the app keeps them.

use egui::Vec2;

use super::super::windows::Windows;
use crate::app::App;

/// A part of a side panel that can be folded away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// Its share of the panel's height.
    pub ratio: f32,
    pub collapsed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panels {
    /// The window's size on the screen.
    pub size: Vec2,
    pub workspaces: Fold,
    pub notes: Fold,
    pub notes_preview: bool,
    pub left_width: f32,
    pub right_width: f32,
}

/// Of the main window, then of each further one.
pub(super) fn panels(app: &App, windows: &Windows) -> Vec<Panels> {
    let fold = |ratio, collapsed| Fold { ratio, collapsed };
    let size_of = |id| {
        let window = windows.open.iter().find(|w| w.id == id);
        window.map_or(Vec2::ZERO, |w| w.rect.size())
    };
    let main = Panels {
        size: size_of(egui::ViewportId::ROOT),
        workspaces: fold(app.workspace_panel_ratio, app.workspace_panel_collapsed),
        notes: fold(
            app.right_panel.view.notes_ratio,
            app.right_panel.view.notes_collapsed,
        ),
        notes_preview: app.right_panel.view.notes_preview,
        left_width: app.left_panel_width,
        right_width: app.right_panel.view.width,
    };
    let further = app.extra_windows.iter().map(|w| {
        let view = &w.view;
        Panels {
            size: size_of(w.viewport_id),
            workspaces: fold(view.workspace_panel_ratio, view.workspace_panel_collapsed),
            notes: fold(
                view.right_panel.notes_ratio,
                view.right_panel.notes_collapsed,
            ),
            notes_preview: view.right_panel.notes_preview,
            left_width: view.left_panel_width,
            right_width: view.right_panel.width,
        }
    });
    std::iter::once(main).chain(further).collect()
}
