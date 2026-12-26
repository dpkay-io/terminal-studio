use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use base64::Engine;
use egui::Context;
use parking_lot::RwLock;
use vte::Perform;

use crate::terminal::Session;

/// Minimal VTE 0.13 performer for OSC 7 (CWD tracking) and OSC 52
/// (clipboard set) tee — all other sequences are no-ops.  Runs on the raw
/// byte stream before alacritty parses it.
struct CwdPerformer {
    new_cwd: Option<PathBuf>,
    new_prompt_ready: bool,
    /// Base64-decoded clipboard text from OSC 52.
    clipboard_text: Option<String>,
}

impl CwdPerformer {
    fn new() -> Self {
        CwdPerformer {
            new_cwd: None,
            new_prompt_ready: false,
            clipboard_text: None,
        }
    }
}

impl Perform for CwdPerformer {
    fn print(&mut self, _: char) {}
    fn execute(&mut self, _: u8) {}
    fn csi_dispatch(&mut self, _: &vte::Params, _: &[u8], _: bool, _: char) {}
    fn esc_dispatch(&mut self, _: &[u8], _: bool, _: u8) {}
    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        match params.first().copied() {
            Some(b"7") => self.handle_osc7(params),
            Some(b"52") => self.handle_osc52(params),
            _ => {}
        }
    }
}

impl CwdPerformer {
    fn handle_osc7(&mut self, params: &[&[u8]]) {
        let Some(&uri_bytes) = params.get(1) else {
            return;
        };
        let Ok(uri) = std::str::from_utf8(uri_bytes) else {
            return;
        };

        let path_str = if let Some(after_scheme) = uri.strip_prefix("file://") {
            if after_scheme.strip_prefix('/').is_some() {
                // file:///path — on Unix the slash is part of the absolute path;
                // on Windows skip it to reach the drive letter.
                if cfg!(target_os = "windows") {
                    &after_scheme[1..]
                } else {
                    after_scheme
                }
            } else {
                // file://hostname/path — skip hostname
                after_scheme
                    .find('/')
                    .map(|i| &after_scheme[i..])
                    .unwrap_or(after_scheme)
            }
        } else {
            return;
        };

        let path_str = percent_decode(path_str);

        #[cfg(target_os = "windows")]
        let path_str = path_str.replace('/', "\\");

        self.new_cwd = Some(PathBuf::from(path_str));
        self.new_prompt_ready = true;
    }

    fn handle_osc52(&mut self, params: &[&[u8]]) {
        // OSC 52 format: \x1b]52;<selection>;<base64_data>\x07
        // params[0] = b"52", params[1] = selection target (e.g. b"c"), params[2] = base64 data
        // A query (empty data or "?") is ignored for now.
        let Some(&data_bytes) = params.get(2) else {
            return;
        };
        // Empty data or "?" means query — ignore
        if data_bytes.is_empty() || data_bytes == b"?" {
            return;
        }
        let engine = base64::engine::general_purpose::STANDARD;
        if let Ok(decoded) = engine.decode(data_bytes) {
            if let Ok(text) = String::from_utf8(decoded) {
                self.clipboard_text = Some(text);
            }
        }
    }
}

/// Spawned as a dedicated OS thread per PTY session.
fn percent_decode(input: &str) -> String {
    let mut out = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_digit(bytes[i + 1]), hex_digit(bytes[i + 2])) {
                out.push(hi << 4 | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Bytes fed per write lock: keeps each hold short (≈0.6 ms at full
/// speed) so a frame never waits long for the lock.
const FEED_CHUNK_BYTES: usize = 4096;

/// Feed one chunk to the emulator under the caller's write lock and record
/// the change. A view scrolled up stays on the same lines, unless new output
/// is to be followed.
fn advance_chunk(s: &mut Session, processor: &mut Processor<StdSyncHandler>, bytes: &[u8]) {
    let offset_before = s.term.grid().display_offset();
    let history_before = s.term.grid().history_size();
    processor.advance(&mut s.term, bytes);
    if s.follow_output {
        s.term
            .scroll_display(alacritty_terminal::grid::Scroll::Bottom);
        s.mark_content_changed();
        return;
    }
    // alacritty's Grid::scroll_up() resets display_offset to 0.
    // Restore scroll position so the user doesn't snap to the
    // bottom whenever the shell produces output.
    if offset_before > 0 && s.term.grid().display_offset() == 0 {
        let added = s.term.grid().history_size().saturating_sub(history_before);
        let target = (offset_before + added).min(s.term.grid().history_size());
        let delta = target.min(i32::MAX as usize) as i32;
        s.term
            .scroll_display(alacritty_terminal::grid::Scroll::Delta(delta));
    }
    s.mark_content_changed();
}

/// Feeds bytes through the alacritty Processor (main emulator) and a tee
/// VTE parser (OSC-7 CWD tracking). Releases the session write lock between
/// 4 KB chunks so the UI thread can render between bursts.
pub fn reader_thread(
    mut reader: Box<dyn Read + Send>,
    session: Arc<RwLock<Session>>,
    ctx: Context,
    alive: Arc<AtomicBool>,
    is_active: Arc<AtomicBool>,
) {
    let mut processor: Processor<StdSyncHandler> = Processor::new();
    let mut cwd_parser = vte::Parser::new();
    let mut buf = [0u8; 65536];
    let output_gate = session.read().output_gate();
    #[cfg(feature = "testkit")]
    let session_id = session.read().id;

    loop {
        if !alive.load(Ordering::Relaxed) {
            break;
        }

        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                log::debug!("PTY read error: {}", e);
                break;
            }
        };

        if !alive.load(Ordering::Relaxed) {
            break;
        }

        #[cfg(feature = "testkit")]
        let _turn = crate::app::testkit::terminal_turn(session_id, "a terminal's output");

        // ── Tee: scan for OSC 7 / OSC 52 without holding session lock ────────
        let mut cwd_perf = CwdPerformer::new();
        for b in &buf[..n] {
            cwd_parser.advance(&mut cwd_perf, *b);
        }
        if let Some(cwd) = cwd_perf.new_cwd.take() {
            let mut s = session.write();
            s.cwd = cwd;
            s.prompt_ready = cwd_perf.new_prompt_ready;
        }
        // OSC 52: queue clipboard text for the UI thread (arboard fails on
        // non-main threads on Wayland)
        if let Some(text) = cwd_perf.clipboard_text.take() {
            session.write().pending_clipboard = Some(text);
        }

        // ── Feed alacritty Term in 4 KB chunks (UI can render between chunks) ─
        // Waits here while the scrollback saver captures this session.
        let _gate = output_gate.lock();
        let mut pos = 0;
        while pos < n {
            let end = (pos + FEED_CHUNK_BYTES).min(n);
            let mut s = session.write();
            advance_chunk(&mut s, &mut processor, &buf[pos..end]);
            // Hand the lock straight to a parked reader (the UI drawing a
            // frame) instead of taking it again for the next chunk.
            parking_lot::RwLockWriteGuard::unlock_fair(s);
            pos = end;
        }

        // ── Repaint — single request per read(), not per chunk ─────────────
        let repaint_ms = if is_active.load(Ordering::Relaxed) {
            8
        } else {
            100
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(repaint_ms));

        #[cfg(feature = "testkit")]
        crate::app::testkit::output_fed(&buf[..n]);
    }

    #[cfg(feature = "testkit")]
    let _turn = crate::app::testkit::terminal_turn(session_id, "a terminal's end");
    alive.store(false, Ordering::SeqCst);
    ctx.request_repaint();
    log::info!("Session {} reader thread exiting", session.read().id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_chunk_bumps_generation_and_keeps_scroll_position() {
        let mut session = Session::new_for_test(1, 20, 5);
        let mut processor: Processor<StdSyncHandler> = Processor::new();
        let many_lines: Vec<u8> = (0..50)
            .flat_map(|i| format!("line {i}\r\n").into_bytes())
            .collect();
        advance_chunk(&mut session, &mut processor, &many_lines);
        session
            .term
            .scroll_display(alacritty_terminal::grid::Scroll::Delta(10));
        let generation = session.content_generation();
        let before = generation.load(Ordering::Acquire);
        advance_chunk(&mut session, &mut processor, b"more\r\nand more\r\n");
        assert_eq!(generation.load(Ordering::Acquire), before + 1);
        assert_eq!(session.term.grid().display_offset(), 12);

        // "Scroll to bottom on new output".
        session.follow_output = true;
        advance_chunk(&mut session, &mut processor, b"new\r\n");
        assert_eq!(session.term.grid().display_offset(), 0);
    }

    #[test]
    fn test_osc7_file_triple_slash() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"7", b"file:///home/user/project"];
        performer.handle_osc7(params);

        let cwd = performer.new_cwd.as_ref().expect("cwd should be set");
        if cfg!(target_os = "windows") {
            assert_eq!(cwd, &PathBuf::from("home\\user\\project"));
        } else {
            assert_eq!(cwd, &PathBuf::from("/home/user/project"));
        }
    }

    #[test]
    fn test_osc7_file_with_hostname() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"7", b"file://myhost/home/user"];
        performer.handle_osc7(params);

        let cwd = performer.new_cwd.as_ref().expect("cwd should be set");
        if cfg!(target_os = "windows") {
            assert_eq!(cwd, &PathBuf::from("\\home\\user"));
        } else {
            assert_eq!(cwd, &PathBuf::from("/home/user"));
        }
    }

    #[test]
    fn test_osc7_windows_path() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"7", b"file:///C:/Users/test"];
        performer.handle_osc7(params);

        let cwd = performer.new_cwd.as_ref().expect("cwd should be set");
        if cfg!(target_os = "windows") {
            assert_eq!(cwd, &PathBuf::from("C:\\Users\\test"));
        } else {
            assert_eq!(cwd, &PathBuf::from("/C:/Users/test"));
        }
    }

    #[test]
    fn test_osc7_empty_params() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"7"];
        performer.handle_osc7(params);
        assert!(
            performer.new_cwd.is_none(),
            "cwd should not be set for empty URI"
        );
        assert!(!performer.new_prompt_ready);
    }

    #[test]
    fn test_osc7_invalid_scheme() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"7", b"http://foo/bar"];
        performer.handle_osc7(params);
        assert!(
            performer.new_cwd.is_none(),
            "cwd should not be set for http scheme"
        );
        assert!(!performer.new_prompt_ready);
    }

    #[test]
    fn test_osc7_sets_prompt_ready() {
        let mut performer = CwdPerformer::new();
        assert!(!performer.new_prompt_ready);

        let params: &[&[u8]] = &[b"7", b"file:///tmp"];
        performer.handle_osc7(params);
        assert!(
            performer.new_prompt_ready,
            "prompt_ready should be true after valid OSC 7"
        );
    }

    #[test]
    fn test_osc52_valid_base64() {
        let mut performer = CwdPerformer::new();
        // "hello" in base64 is "aGVsbG8="
        let params: &[&[u8]] = &[b"52", b"c", b"aGVsbG8="];
        performer.handle_osc52(params);

        let text = performer
            .clipboard_text
            .as_ref()
            .expect("clipboard_text should be set");
        assert_eq!(text, "hello");
    }

    #[test]
    fn test_osc52_query_ignored() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"52", b"c", b"?"];
        performer.handle_osc52(params);
        assert!(
            performer.clipboard_text.is_none(),
            "query '?' should be ignored"
        );
    }

    #[test]
    fn test_osc52_empty_data_ignored() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"52", b"c", b""];
        performer.handle_osc52(params);
        assert!(
            performer.clipboard_text.is_none(),
            "empty data should be ignored"
        );
    }

    #[test]
    fn test_osc52_invalid_base64_ignored() {
        let mut performer = CwdPerformer::new();
        let params: &[&[u8]] = &[b"52", b"c", b"!!!not-valid-base64!!!"];
        performer.handle_osc52(params);
        assert!(
            performer.clipboard_text.is_none(),
            "invalid base64 should be ignored"
        );
    }
}
