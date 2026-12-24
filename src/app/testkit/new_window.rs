//! What a window is opened with: everything the app set, for the recording.

use std::fmt::Debug;

use egui::ViewportBuilder;

/// One line, naming every field that is set. A field added by a later egui
/// has to be named here before this compiles.
pub(super) fn describe(builder: &ViewportBuilder) -> String {
    let ViewportBuilder {
        title,
        app_id,
        position,
        inner_size,
        min_inner_size,
        max_inner_size,
        clamp_size_to_monitor_size,
        fullscreen,
        maximized,
        resizable,
        transparent,
        decorations,
        icon,
        active,
        visible,
        fullsize_content_view,
        movable_by_window_background,
        title_shown,
        titlebar_buttons_shown,
        titlebar_shown,
        has_shadow,
        drag_and_drop,
        taskbar,
        close_button,
        minimize_button,
        maximize_button,
        window_level,
        mouse_passthrough,
        window_type,
        override_redirect,
        monitor,
    } = builder;
    let icon = icon.as_ref().map(|icon| (icon.width, icon.height));
    let set: Vec<String> = [
        field("title", title),
        field("app_id", app_id),
        field("position", position),
        field("inner_size", inner_size),
        field("min_inner_size", min_inner_size),
        field("max_inner_size", max_inner_size),
        field("clamp_size_to_monitor_size", clamp_size_to_monitor_size),
        field("fullscreen", fullscreen),
        field("maximized", maximized),
        field("resizable", resizable),
        field("transparent", transparent),
        field("decorations", decorations),
        field("icon", &icon),
        field("active", active),
        field("visible", visible),
        field("fullsize_content_view", fullsize_content_view),
        field("movable_by_window_background", movable_by_window_background),
        field("title_shown", title_shown),
        field("titlebar_buttons_shown", titlebar_buttons_shown),
        field("titlebar_shown", titlebar_shown),
        field("has_shadow", has_shadow),
        field("drag_and_drop", drag_and_drop),
        field("taskbar", taskbar),
        field("close_button", close_button),
        field("minimize_button", minimize_button),
        field("maximize_button", maximize_button),
        field("window_level", window_level),
        field("mouse_passthrough", mouse_passthrough),
        field("window_type", window_type),
        field("override_redirect", override_redirect),
        field("monitor", monitor),
    ]
    .into_iter()
    .flatten()
    .collect();
    format!("opened with {}", set.join(", "))
}

fn field<T: Debug>(name: &str, value: &Option<T>) -> Option<String> {
    value.as_ref().map(|value| format!("{name} {value:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_is_named_and_nothing_else() {
        let builder = ViewportBuilder::default()
            .with_title("beta")
            .with_decorations(false)
            .with_min_inner_size([400.0, 300.0]);
        assert_eq!(
            describe(&builder),
            "opened with title \"beta\", min_inner_size [400.0 300.0], decorations false"
        );
        let on_top = builder.clone().with_always_on_top();
        assert_ne!(describe(&builder), describe(&on_top));
    }
}
