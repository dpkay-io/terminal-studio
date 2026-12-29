//! The terminal: what the keyboard and the mouse do in it, its links and its
//! right-click menu.

pub(in crate::app) mod context_menu;
mod find_overlay;
pub(in crate::app) mod input;
mod link_overlay;
pub(in crate::app) mod links;
pub(in crate::app) mod state;
