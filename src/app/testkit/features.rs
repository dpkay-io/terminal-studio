//! What a scenario does, as features of the app, for the check that each one
//! occurs somewhere (`scenarios/coverage_of_features.rs`).
//!
//! Noted as it happens: actions from the keys pressed and the palette, drags
//! where the app resolves them, dialogs and kinds of panes after each frame.

use std::collections::BTreeSet;

use parking_lot::Mutex;

use super::probe::open_dialogs;
use super::scenarios::coverage_of_features as listed;
use crate::app::drag::{DragPayload, DropTarget};
use crate::app::App;
use crate::shortcuts::AppAction;

static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn note(name: impl Into<String>) {
    SEEN.lock().insert(name.into());
}

pub(in crate::app) fn action(action: AppAction) {
    note(listed::action(&action));
}

pub(in crate::app) fn dropped(payload: &DragPayload, target: &DropTarget) {
    note(listed::drag(payload));
    note(listed::drop_at(target));
}

pub(super) fn on_screen(app: &App) {
    for name in open_dialogs(app) {
        note(format!("dialog:{name}"));
    }
    for pane in &app.pane_state.panes {
        note(listed::pane(&pane.content));
    }
}

/// Everything noted, a line each.
pub(super) fn noted() -> String {
    SEEN.lock().iter().map(|name| format!("{name}\n")).collect()
}
