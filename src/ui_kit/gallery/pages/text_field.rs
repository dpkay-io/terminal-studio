use crate::ui_kit::gallery::shown::{narrow, specimen, Shown};
use crate::ui_kit::gallery::{Page, Pose, Specimen, Surface};
use crate::ui_kit::TextField;

pub(super) const PAGE: Page = Page {
    name: "text_field",
    on: Surface::Dialog,
    specimens: &[
        specimen!("empty, with a hint", Rest, name = String::new(), |ui| {
            TextField::new(name).hint("Workspace name").show(ui)
        }),
        specimen!("hovered", Hover, name = "notes".to_owned(), |ui| {
            TextField::new(name).show(ui)
        }),
        specimen!("focused", Focus, name = "notes".to_owned(), |ui| {
            TextField::new(name).show(ui)
        }),
        specimen!(
            "narrow, long text",
            Rest,
            name = "a name much longer than the box".to_owned(),
            |ui| { TextField::new(name).show(narrow(ui)) }
        ),
        specimen!(
            "CJK and emoji",
            Rest,
            name = "仕事 💼".to_owned(),
            |ui| { TextField::new(name).show(ui) }
        ),
    ],
};
