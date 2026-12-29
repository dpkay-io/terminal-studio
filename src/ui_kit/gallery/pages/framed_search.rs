use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::FramedSearch;

const HINT: &str = "Search closed sessions...";

pub(super) const PAGE: Page = Page {
    name: "framed_search",
    on: Surface::Dialog,
    specimens: &[
        specimen!("empty", Rest, query = String::new(), |ui| {
            FramedSearch::new(ui.scope_id().with("search"), query)
                .hint(HINT)
                .show(ui)
        }),
        specimen!("hovered", Hover, query = String::new(), |ui| {
            FramedSearch::new(ui.scope_id().with("search"), query)
                .hint(HINT)
                .show(ui)
        }),
        specimen!("focused", Focus, query = String::new(), |ui| {
            FramedSearch::new(ui.scope_id().with("search"), query)
                .hint(HINT)
                .show(ui)
        }),
        specimen!("typed in", Rest, query = "cargo".to_owned(), |ui| {
            FramedSearch::new(ui.scope_id().with("search"), query).show(ui)
        }),
        specimen!("narrow", Rest, query = String::new(), |ui| {
            FramedSearch::new(ui.scope_id().with("search"), query)
                .hint(HINT)
                .show(narrow(ui))
        }),
        specimen!(
            "CJK and emoji",
            Rest,
            query = "検索 🔎".to_owned(),
            |ui| { FramedSearch::new(ui.scope_id().with("search"), query).show(ui) }
        ),
    ],
};
