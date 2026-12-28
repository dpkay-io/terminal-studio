//! What the two frame benchmarks share: the terminal's own
//! (`renderer::terminal_pass`) and the whole app's (`tests/frame_bench.rs`).

/// The printable ASCII characters but the space: what a line is made of.
const FIRST_PRINTABLE: u8 = b'!';
const PRINTABLE: u32 = 94;
/// About one blank in this many characters.
const SPACE_EVERY: u32 = 6;
/// The terminal's colours a line takes its turn through.
const COLOURS: u32 = 8;

/// A coloured line of `cols` characters without a line end, another for each
/// `row`: what a busy program might print.
pub(crate) fn screen_line(row: u32, cols: u16) -> String {
    let mut line = format!("\x1b[3{}m", row % COLOURS);
    for c in 0..u32::from(cols) {
        let n = (row * 31 + c * 7) % PRINTABLE;
        line.push(if n.is_multiple_of(SPACE_EVERY) {
            ' '
        } else {
            (FIRST_PRINTABLE + n as u8) as char
        });
    }
    line
}

/// The median and the 95th percentile of `values`, which are not empty.
pub(crate) fn median_p95(mut values: Vec<f64>) -> (f64, f64) {
    values.sort_by(f64::total_cmp);
    (values[values.len() / 2], values[values.len() * 95 / 100])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_and_p95_are_taken_from_the_sorted_values() {
        let hundred: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        assert_eq!(median_p95(hundred), (51.0, 96.0));
        assert_eq!(median_p95(vec![3.0, 1.0, 2.0]), (2.0, 3.0));
        assert_eq!(median_p95(vec![7.0]), (7.0, 7.0));
    }

    #[test]
    fn a_line_is_as_wide_as_asked_and_each_row_another() {
        let plain = |row| screen_line(row, 40).split_off("\x1b[30m".len());
        assert_eq!(plain(0).chars().count(), 40);
        assert_ne!(plain(0), plain(1));
    }
}
