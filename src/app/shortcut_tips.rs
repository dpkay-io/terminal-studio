//! A hover text that names the chord of what it does.

use crate::shortcuts::{AppAction, ShortcutRegistry};

/// Shown wherever a binding is listed that the OS takes first.
pub(in crate::app) const OS_RESERVED_NOTE: &str = "used by the system";

/// `desc` with the chord `shortcuts` give `action`.
pub(in crate::app) fn shortcut_tooltip(
    shortcuts: &ShortcutRegistry,
    desc: &str,
    action: AppAction,
) -> String {
    match shortcuts.label_for(action) {
        Some(label) if shortcuts.is_os_reserved(action) => {
            format!("{desc} ({label}, {OS_RESERVED_NOTE})")
        }
        Some(label) => format!("{desc} ({label})"),
        None => desc.to_string(),
    }
}
