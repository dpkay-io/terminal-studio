mod tests;

pub mod cell_text;
pub mod selection;
pub mod written_lines;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use alacritty_terminal::{
    event::{Event, EventListener},
    grid::{Dimensions, GridCell},
    index::Line,
    term::{Config, Term, TermMode},
};
use egui::Context;
use parking_lot::Mutex;

// ── TermSize: adapter so we can construct Term with just cols/rows ────────────

pub struct TermSize {
    pub cols: usize,
    pub lines: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

// ── EventProxy: bridges alacritty events back to our session state ────────────

pub struct EventProxy {
    #[allow(dead_code)]
    pub id: u32,
    title: Arc<Mutex<String>>,
    pub title_locked: Arc<AtomicBool>,
    pub ctx: Context,
    pub pty_tx: mpsc::SyncSender<Vec<u8>>,
    bell: Arc<AtomicBool>,
}

impl EventProxy {
    pub fn new(
        id: u32,
        title: Arc<Mutex<String>>,
        ctx: Context,
        pty_tx: mpsc::SyncSender<Vec<u8>>,
        bell: Arc<AtomicBool>,
    ) -> Self {
        EventProxy {
            id,
            title,
            title_locked: Arc::new(AtomicBool::new(false)),
            ctx,
            pty_tx,
            bell,
        }
    }
}

impl EventListener for EventProxy {
    fn send_event(&self, event: Event) {
        match event {
            Event::Title(s) if !self.title_locked.load(Ordering::Relaxed) => {
                *self.title.lock() = s;
            }
            Event::Title(_) => {}
            #[allow(clippy::collapsible_match)]
            Event::PtyWrite(s) => {
                if self.pty_tx.try_send(s.into_bytes()).is_err() {
                    log::warn!(
                        "pty_tx full — PtyWrite response dropped for session {}",
                        self.id
                    );
                }
            }
            Event::Bell => {
                self.bell.store(true, Ordering::Relaxed);
                self.ctx.request_repaint();
            }
            Event::MouseCursorDirty | Event::CursorBlinkingChange => {
                self.ctx
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            _ => {}
        }
    }
}

// ── Session ───────────────────────────────────────────────────────────────────

pub struct Session {
    pub id: u32,
    pub term: Term<EventProxy>,
    pub cwd: PathBuf,
    /// The shell reported a prompt and no command was typed since.
    pub prompt_ready: bool,
    /// New output brings a scrolled-up view back to the live screen
    /// (`scroll_on_output`); otherwise it stays on its lines.
    pub follow_output: bool,
    title: Arc<Mutex<String>>,
    title_locked: Arc<AtomicBool>,
    /// A name the user gave the session. It wins over every title the shell
    /// or a program sets, until the user clears it.
    pinned_title: Mutex<Option<String>>,
    pub bell: Arc<AtomicBool>,
    pub pending_clipboard: Option<String>,
    /// Bumped on every change to the grid's content (output, resize,
    /// restored output), always while the write lock is held, so a reader
    /// that sees the same value under two read locks saw the same content.
    /// Scrolling the view changes nothing and doesn't bump it.
    content_generation: Arc<AtomicU64>,
    /// Held by the PTY reader while it feeds output, and by the scrollback
    /// saver while it captures in slices, so output waits (in the OS
    /// buffer) instead of moving the lines mid-capture. The UI never takes
    /// it. Lock order: this gate, then the session lock.
    output_gate: Arc<Mutex<()>>,
}

impl Session {
    pub fn new(
        id: u32,
        cols: u16,
        rows: u16,
        cwd: Option<PathBuf>,
        ctx: Context,
        pty_tx: mpsc::SyncSender<Vec<u8>>,
        scrollback_lines: usize,
    ) -> Self {
        let title = Arc::new(Mutex::new(format!("Session {}", id)));
        let bell = Arc::new(AtomicBool::new(false));
        let proxy = EventProxy::new(id, title.clone(), ctx, pty_tx, bell.clone());
        let title_locked = proxy.title_locked.clone();
        let config = Config {
            scrolling_history: scrollback_lines,
            ..Config::default()
        };
        let size = TermSize {
            cols: cols as usize,
            lines: rows as usize,
        };
        let term = Term::new(config, &size, proxy);
        Session {
            id,
            term,
            cwd: cwd.unwrap_or_default(),
            prompt_ready: false,
            follow_output: false,
            title,
            title_locked,
            pinned_title: Mutex::new(None),
            bell,
            pending_clipboard: None,
            content_generation: Arc::new(AtomicU64::new(0)),
            output_gate: Arc::new(Mutex::new(())),
        }
    }

    /// For use in unit tests — uses a dropped channel (PtyWrite silently ignored)
    /// and a headless Context.
    #[cfg(test)]
    pub fn new_for_test(id: u32, cols: u16, rows: u16) -> Self {
        let title = Arc::new(Mutex::new(format!("Session {}", id)));
        let bell = Arc::new(AtomicBool::new(false));
        let (tx, _rx) = mpsc::sync_channel(64);
        let ctx = Context::default();
        let proxy = EventProxy::new(id, title.clone(), ctx, tx, bell.clone());
        let title_locked = proxy.title_locked.clone();
        let config = Config {
            scrolling_history: 100_000,
            ..Config::default()
        };
        let size = TermSize {
            cols: cols as usize,
            lines: rows as usize,
        };
        let term = Term::new(config, &size, proxy);
        Session {
            id,
            term,
            cwd: PathBuf::new(),
            prompt_ready: false,
            follow_output: false,
            title,
            title_locked,
            pinned_title: Mutex::new(None),
            bell,
            pending_clipboard: None,
            content_generation: Arc::new(AtomicU64::new(0)),
            output_gate: Arc::new(Mutex::new(())),
        }
    }

    pub fn set_title(&self, title: String) {
        *self.title.lock() = title;
    }

    pub fn lock_title(&self) {
        self.title_locked.store(true, Ordering::Relaxed);
    }

    pub fn unlock_title(&self) {
        self.title_locked.store(false, Ordering::Relaxed);
    }

    /// Gives the session a name of the user's, or with `None` goes back to
    /// the title the shell or program sets.
    pub fn pin_title(&self, title: Option<String>) {
        *self.pinned_title.lock() = title;
    }

    pub fn is_title_pinned(&self) -> bool {
        self.pinned_title.lock().is_some()
    }

    /// The user's name for the session when it has one, else the latest
    /// title the shell or program set.
    pub fn title(&self) -> String {
        if let Some(pinned) = self.pinned_title.lock().as_ref() {
            return pinned.clone();
        }
        self.title.lock().clone()
    }

    /// A handle to the content generation, readable without the lock.
    pub fn content_generation(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.content_generation)
    }

    /// A handle to the output gate (see the field).
    pub fn output_gate(&self) -> Arc<Mutex<()>> {
        Arc::clone(&self.output_gate)
    }

    /// Record a change to the grid's content. Takes `&mut self` so it can
    /// only be called under the write lock.
    pub fn mark_content_changed(&mut self) {
        self.content_generation.fetch_add(1, Ordering::Release);
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let unchanged =
            self.term.columns() == cols as usize && self.term.screen_lines() == rows as usize;
        if cols == 0 || rows == 0 || unchanged {
            return;
        }
        let size = TermSize {
            cols: cols as usize,
            lines: rows as usize,
        };
        let history_before = self.term.grid().history_size();
        // On Windows the console keeps a screen of its own and draws it again.
        let may_refill =
            !cfg!(target_os = "windows") && !self.term.mode().contains(TermMode::ALT_SCREEN);
        let gained = if may_refill {
            self.rows_gained_at(cols.into())
        } else {
            0
        };
        self.term.resize(size);
        let history = self.term.grid().history_size();
        let added = history.saturating_sub(history_before);
        self.fill_empty_end(added.min(gained));
        self.mark_content_changed();
    }

    /// How many rows more the lines on screen take in a terminal `cols` wide.
    fn rows_gained_at(&self, cols: usize) -> usize {
        let grid = self.term.grid();
        let old_cols = self.term.columns();
        let (mut before, mut after) = (0, 0);
        let mut full_rows = 0;
        for line in 0..self.term.screen_lines() as i32 {
            let row = &grid[Line(line)];
            before += 1;
            if written_lines::is_wrapped(row) {
                full_rows += 1;
                continue;
            }
            let in_last_row = row[..].iter().rev().skip_while(|c| c.is_empty()).count();
            let cells = std::mem::take(&mut full_rows) * old_cols + in_last_row;
            after += cells.div_ceil(cols).max(1);
        }
        after += (full_rows * old_cols).div_ceil(cols);
        after.saturating_sub(before)
    }

    /// Narrowed, the lines that wrap push the first ones out of view, even
    /// with nothing below the last. Brings back what fits of `scrolled_out`.
    fn fill_empty_end(&mut self, scrolled_out: usize) {
        let grid = self.term.grid();
        let (cols, lines) = (self.term.columns(), self.term.screen_lines());
        let cursor = grid.cursor.point.line.0;
        let is_empty = |line: i32| line > cursor && grid[Line(line)].is_clear();
        let empty = (0..lines as i32)
            .rev()
            .take_while(|line| is_empty(*line))
            .count();
        let fits = scrolled_out.min(empty).min(lines.saturating_sub(1));
        if fits == 0 {
            return;
        }
        // Shorter, the screen loses its empty end; tall again, it is filled
        // from the scrollback.
        for lines in [lines - fits, lines] {
            self.term.resize(TermSize { cols, lines });
        }
    }
}
