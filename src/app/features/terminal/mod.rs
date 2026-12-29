//! The terminal: what the keyboard and the mouse do in it, its links, the find
//! over it and its right-click menu.
//!
//! Unlike a panel it has no `view`, `Data` and actions: the renderer draws it,
//! and its input acts on sessions at once, in the order the events come. So
//! its parts are methods on `App`, over what it keeps (`state`).

pub(in crate::app) mod context_menu;
mod find_overlay;
pub(in crate::app) mod input;
mod link_overlay;
pub(in crate::app) mod links;
pub(in crate::app) mod state;
