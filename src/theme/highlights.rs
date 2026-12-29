//! What is laid over content to point something out: the marks on what a find
//! found, and the flash of a pane.

use egui::Color32;

use super::rgba_unmultiplied;

pub const ALPHA_FLASH: u8 = 120;

pub const FLASH_DURATION_MS: u64 = 350;

const ALPHA_FIND_MATCH: u8 = 50;
const ALPHA_FIND_CURRENT: u8 = 100;
const FIND_MATCH_RGB: [u8; 3] = [255, 255, 0];
const FIND_CURRENT_RGB: [u8; 3] = [255, 165, 0];

/// Behind a match of a find, and behind the one gone to.
pub fn find_mark(current: bool) -> Color32 {
    let ([r, g, b], alpha) = if current {
        (FIND_CURRENT_RGB, ALPHA_FIND_CURRENT)
    } else {
        (FIND_MATCH_RGB, ALPHA_FIND_MATCH)
    };
    rgba_unmultiplied(r, g, b, alpha)
}
