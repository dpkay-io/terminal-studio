//! One page per component file of `ui_kit`, under the file's name. A new
//! component is a small file here and its two lines below.

#![allow(unused_braces, reason = "rustfmt puts a long specimen's call in them")]

mod badge;
mod button;
mod choices;
mod confirm_dialog;
mod dialog;
mod empty_state;
mod icon_button;
mod list_row;
mod marks;
mod menu;
mod overlay;
mod popup;
mod scroll;
mod search_field;
mod section_header;
mod split_divider;
mod swatch;
mod tab_strip;
mod text;
mod text_field;
mod toggle;
mod tooltip;

pub(crate) const PAGES: &[&super::Page] = &[
    &badge::PAGE,
    &button::PAGE,
    &choices::PAGE,
    &confirm_dialog::PAGE,
    &dialog::PAGE,
    &empty_state::PAGE,
    &icon_button::PAGE,
    &list_row::PAGE,
    &marks::PAGE,
    &menu::PAGE,
    &overlay::PAGE,
    &popup::PAGE,
    &scroll::PAGE,
    &search_field::PAGE,
    &section_header::PAGE,
    &split_divider::PAGE,
    &swatch::PAGE,
    &tab_strip::PAGE,
    &text::PAGE,
    &text_field::PAGE,
    &toggle::PAGE,
    &tooltip::PAGE,
];
