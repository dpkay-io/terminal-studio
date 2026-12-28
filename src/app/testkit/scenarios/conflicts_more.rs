//! The two sides of a conflict next to each other when one is longer.

use super::git_steps::open_git;
use crate::app::testkit::{Area, Harness, Scenario};

pub(super) fn all() -> Vec<Scenario> {
    Scenario::list(
        Area::Conflicts,
        &[("sides_of_unequal_length", sides_of_unequal_length)],
    )
}

fn sides_of_unequal_length(h: &mut Harness) {
    const LINES: &str = "first of three\nsecond of three\nthird of three";
    let story = |one: &str, two: &str| format!("title\n\n{one}\n\na\nb\nc\nd\ne\n\n{two}\n");
    h.repository("alpha", &[("story.txt", &story("one", "two"))]);
    let commit = |h: &mut Harness, text: String, message: &str| {
        h.write_file("alpha/story.txt", &text);
        h.git("alpha", &["add", "story.txt"]);
        h.git("alpha", &["commit", "-qm", message]);
    };
    h.git("alpha", &["checkout", "-q", "-b", "feature"]);
    commit(h, story(LINES, "their one line"), "on feature");
    h.git("alpha", &["checkout", "-q", "main"]);
    commit(h, story("our one line", LINES), "on main");
    h.git_stops("alpha", &["merge", "feature"]);
    open_git(h);
    let listed = h.texts("story.txt")[0].center();
    h.click(listed, egui::PointerButton::Primary);
    h.settle("the resolver", |p| p.shows("resolved"));
    h.click_text("Side by Side");
    h.record("each side longer in one of the two");

    let both = h.texts("Both")[0].center();
    h.click(both, egui::PointerButton::Primary);
    h.record("the first taken from both, still side by side");
    let both = h.texts("Both")[0].center();
    h.click(both, egui::PointerButton::Primary);
    h.record("the second too");
}
