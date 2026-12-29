//! Writing a file tab to disk: the save that asks first when it would destroy
//! something, and the new buffer that has no file yet.
//!
//! It has no view or state of its own: the pane renderer draws the editor, and
//! the "Replace?" dialog the question, so these are methods on `App`.

pub(in crate::app) mod save;
pub(in crate::app) mod save_as;
