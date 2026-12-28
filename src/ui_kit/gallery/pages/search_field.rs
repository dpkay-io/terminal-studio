use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::SearchField;

pub(super) const PAGE: Page = Page {
    name: "search_field",
    on: Surface::Panel,
    specimens: &[
        specimen!("empty", Rest, query = String::new(), |ui| {
            SearchField::new(ui.scope_id().with("search"), query)
                .hint("Search")
                .show(ui)
        }),
        specimen!("focused", Focus, query = String::new(), |ui| {
            SearchField::new(ui.scope_id().with("search"), query)
                .hint("Search")
                .show(ui)
        }),
        specimen!("typed in", Rest, query = "cargo".to_owned(), |ui| {
            SearchField::new(ui.scope_id().with("search"), query)
                .hint("Search")
                .show(ui)
        }),
        specimen!(
            "long text",
            Rest,
            query = "a search for many more words than the box can show at once, so that the rest of them \
             are out of sight to the right of what is seen"
                .to_owned(),
            |ui| { SearchField::new(ui.scope_id().with("search"), query).show(ui) }
        ),
        specimen!("narrow", Rest, query = "cargo build".to_owned(), |ui| {
            SearchField::new(ui.scope_id().with("search"), query).show(narrow(ui))
        }),
        specimen!(
            "CJK and emoji",
            Rest,
            query = "検索 🔎".to_owned(),
            |ui| { SearchField::new(ui.scope_id().with("search"), query).show(ui) }
        ),
    ],
};
