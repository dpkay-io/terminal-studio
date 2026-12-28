//! The default shell handed back to the app.

use serde_json::Value;

use super::settings::{scroll_to_end, settings};
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Settings,
        &[("leaving_the_shell_to_the_app", leaving_the_shell)],
    )
}

fn leaving_the_shell(h: &mut Harness) {
    h.setting("default_shell", "nushell-of-mine");
    h.start_in_alpha();
    settings(h);
    scroll_to_end(h);
    h.click_text("nushell-of-mine");
    h.record("a shell of one's own, and the others");
    h.click_text("Auto-detect");
    let text = h.data_file_text("settings.json").expect("saved");
    let saved: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(saved["default_shell"], Value::Null);
    h.record("left to the app again");
}
