//! What the app does with git outside the right panel's git tab.
//!
//! It has no view or state of its own: the diff panes are drawn by the pane
//! renderer, so this is what `App` does to open and read them.

mod open_files;
