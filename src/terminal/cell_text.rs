//! The text of one terminal cell: its character and the marks that combine
//! with it (accents, joiners, variation selectors), which take no cell of
//! their own.

use alacritty_terminal::term::cell::{Cell, Flags};

/// Appends everything `cell` holds to `text`. Skip the second half of a wide
/// character ([`holds_no_text`]): it is a blank of its own.
pub fn push_cell_text(text: &mut String, cell: &Cell) {
    text.push(cell.c);
    text.extend(marks(cell));
}

/// The marks that combine with `cell`'s character.
pub fn marks(cell: &Cell) -> &[char] {
    cell.zerowidth().unwrap_or_default()
}

/// Whether `cell` is the second half of the wide character before it.
pub fn is_second_half(cell: &Cell) -> bool {
    cell.flags.contains(Flags::WIDE_CHAR_SPACER)
}

/// Whether `cell` only fills the grid: the second half of a wide character,
/// or the last column of a row that one did not fit in.
pub fn holds_no_text(cell: &Cell) -> bool {
    cell.flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cells_text_includes_its_marks() {
        let mut cell = Cell {
            c: 'e',
            ..Cell::default()
        };
        assert!(marks(&cell).is_empty());
        cell.push_zerowidth('\u{301}');
        let mut text = String::from("caf");
        push_cell_text(&mut text, &cell);
        assert_eq!(text, "cafe\u{301}");
    }
}
