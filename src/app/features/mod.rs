//! The parts of the window, a folder each: what it keeps (`state`), what it
//! reads of the app before it draws (`data`), what it draws (`view`, with the
//! parts of the app it uses for that, by name), and what comes of it
//! (`actions`).

pub(in crate::app) mod editor;
mod git;
pub(in crate::app) mod panes;
pub(in crate::app) mod right_panel;
pub(in crate::app) mod terminal;
