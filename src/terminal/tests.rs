#[cfg(test)]
mod terminal_tests {
    use crate::terminal::Session;
    use alacritty_terminal::{
        grid::Dimensions,
        index::{Column, Line},
        term::TermMode,
        vte::ansi::{Processor, StdSyncHandler},
    };

    fn make_session(cols: u16, rows: u16) -> Session {
        Session::new_for_test(1, cols, rows)
    }

    #[test]
    fn test_session_dimensions() {
        let s = make_session(80, 24);
        assert_eq!(s.term.columns(), 80);
        assert_eq!(s.term.screen_lines(), 24);
    }

    #[test]
    fn resize_bumps_content_generation() {
        let mut s = make_session(80, 24);
        let generation = s.content_generation();
        let before = generation.load(std::sync::atomic::Ordering::Acquire);
        s.resize(40, 12);
        assert_eq!(
            generation.load(std::sync::atomic::Ordering::Acquire),
            before + 1
        );
    }

    #[test]
    fn same_size_resize_does_not_bump() {
        let mut s = make_session(80, 24);
        let generation = s.content_generation();
        let before = generation.load(std::sync::atomic::Ordering::Acquire);
        s.resize(80, 24);
        s.resize(0, 12);
        assert_eq!(
            generation.load(std::sync::atomic::Ordering::Acquire),
            before
        );
    }

    #[test]
    fn test_session_resize() {
        let mut s = make_session(80, 24);
        s.resize(40, 12);
        assert_eq!(s.term.columns(), 40);
        assert_eq!(s.term.screen_lines(), 12);
    }

    #[test]
    fn test_resize_preserves_content() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"hello");
        s.resize(40, 24);
        let grid = s.term.grid();
        assert_eq!(grid[Line(0)][Column(0)].c, 'h');
    }

    #[test]
    fn test_title_via_osc0() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"\x1b]0;My Title\x07");
        assert_eq!(s.title(), "My Title");
    }

    #[test]
    fn test_title_via_osc2() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"\x1b]2;Tab Title\x07");
        assert_eq!(s.title(), "Tab Title");
    }

    #[test]
    fn a_pinned_title_outlasts_the_shell_until_cleared() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        s.pin_title(Some("server".into()));
        // A prompt hook re-setting the title after typing unlocks the
        // restored-title lock must not replace the user's name.
        s.unlock_title();
        proc.advance(&mut s.term, b"\x1b]0;\xe2\x97\x8f dpk\x07");
        assert_eq!(s.title(), "server");
        assert!(s.is_title_pinned());
        // Clearing the name shows what the shell set meanwhile.
        s.pin_title(None);
        assert_eq!(s.title(), "\u{25cf} dpk");
        assert!(!s.is_title_pinned());
    }

    #[test]
    fn test_print_advances_cursor() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"hello");
        let cursor = s.term.grid().cursor.point;
        assert_eq!(cursor.column.0, 5);
        assert_eq!(cursor.line.0, 0);
    }

    #[test]
    fn test_bracketed_paste_mode() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        assert!(!s.term.mode().contains(TermMode::BRACKETED_PASTE));
        proc.advance(&mut s.term, b"\x1b[?2004h");
        assert!(s.term.mode().contains(TermMode::BRACKETED_PASTE));
        proc.advance(&mut s.term, b"\x1b[?2004l");
        assert!(!s.term.mode().contains(TermMode::BRACKETED_PASTE));
    }

    #[test]
    fn test_mouse_report_click() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        assert!(!s.term.mode().contains(TermMode::MOUSE_REPORT_CLICK));
        proc.advance(&mut s.term, b"\x1b[?1000h");
        assert!(s.term.mode().contains(TermMode::MOUSE_REPORT_CLICK));
    }

    #[test]
    fn test_sgr_mouse() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"\x1b[?1006h");
        assert!(s.term.mode().contains(TermMode::SGR_MOUSE));
    }

    #[test]
    fn test_cursor_visibility() {
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        assert!(s.term.mode().contains(TermMode::SHOW_CURSOR));
        proc.advance(&mut s.term, b"\x1b[?25l");
        assert!(!s.term.mode().contains(TermMode::SHOW_CURSOR));
        proc.advance(&mut s.term, b"\x1b[?25h");
        assert!(s.term.mode().contains(TermMode::SHOW_CURSOR));
    }

    #[test]
    fn test_sgr_bold_flag() {
        use alacritty_terminal::term::cell::Flags;
        let mut s = make_session(80, 24);
        let mut proc: Processor<StdSyncHandler> = Processor::new();
        proc.advance(&mut s.term, b"\x1b[1mA\x1b[0m");
        let cell = &s.term.grid()[Line(0)][Column(0)];
        assert!(cell.flags.contains(Flags::BOLD));
    }

    /// The bug: narrowed, a terminal with a few lines hid the first of them above
    /// the view and left as many rows empty at the end.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn narrowing_keeps_the_first_lines_in_view_while_there_is_room() {
        let shown = |s: &Session| {
            let row = |line: usize| {
                let text: String = (0..s.term.columns())
                    .map(|col| s.term.grid()[Line(line as i32)][Column(col)].c)
                    .collect();
                text.trim_end().to_string()
            };
            (0..s.term.screen_lines()).map(row).collect::<Vec<_>>()
        };
        let mut s = make_session(20, 6);
        Processor::<StdSyncHandler>::new()
            .advance(&mut s.term, b"first\r\na line of 18 chars\r\n$ ");
        s.resize(10, 6);
        assert_eq!(s.term.grid().history_size(), 0);
        assert_eq!(shown(&s), ["first", "a line of", "18 chars", "$", "", ""]);
        assert_eq!(s.term.grid().cursor.point.line, Line(3));

        // As many as fit.
        let mut s = Session::new_for_test(1, 20, 4);
        Processor::<StdSyncHandler>::new().advance(
            &mut s.term,
            b"first\r\na line of 18 chars\r\na line of 18 more\r\n$ ",
        );
        s.resize(10, 4);
        assert_eq!(s.term.grid().history_size(), 2);
        assert_eq!(shown(&s), ["18 chars", "a line of", "18 more", "$"]);
    }

    /// Older output that wraps, too, must not come back with it.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn narrowing_a_cleared_terminal_leaves_it_cleared() {
        let mut s = make_session(40, 8);
        let old = "a long line of output that was shown\r\n".repeat(20);
        let mut processor = Processor::<StdSyncHandler>::new();
        processor.advance(&mut s.term, old.as_bytes());
        processor.advance(&mut s.term, b"\x1b[H\x1b[2J$ prompt");
        for cols in [30, 20, 40, 10] {
            s.resize(cols, 8);
            assert_eq!(s.term.grid().cursor.point.line, Line(0), "{cols} columns");
            assert_eq!(s.term.grid()[Line(0)][Column(2)].c, 'p');
        }
    }
}
