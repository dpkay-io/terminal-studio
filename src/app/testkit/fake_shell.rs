//! The shell the app runs in a scenario: this same test program, started
//! under a shell's name. It decides nothing. Every byte typed into it goes
//! to the scenario, and it prints exactly what the scenario sends
//! ([`super::shell_link`]). It never echoes, so what is on screen never
//! depends on how fast it was typed.
//!
//! Both ends talk over a local connection, one JSON message per line.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::console_screen::ConsoleScreen;

/// The port the scenario listens on.
pub(super) const PORT_VAR: &str = "TS_SCENARIO_SHELL_PORT";

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum FromShell {
    Started {
        pid: u32,
        name: String,
        cwd: String,
    },
    Received(Vec<u8>),
    /// Everything typed before this mark has been sent.
    Mark(u64),
    /// What the console shows after print `after`. Windows only: there the
    /// console draws in its own time, and lets marks overtake text.
    Screen {
        after: u64,
        screen: ConsoleScreen,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) enum ToShell {
    /// Print `bytes`, then output mark `id`.
    Print {
        id: u64,
        /// In base64: as numbers it would be several times as long.
        #[serde(with = "as_base64")]
        bytes: Vec<u8>,
    },
    Exit(i32),
    /// Run a program of this name as the shell's child, one that does
    /// nothing, until [`ToShell::Stop`]. Unix only.
    Run(String),
    Stop,
}

/// Bytes as one base64 string.
mod as_base64 {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine as _;
    use serde::{de::Error as _, Deserialize as _, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map_err(D::Error::custom)
    }
}

pub(super) fn send_line(to: &mut impl Write, message: &impl Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    to.write_all(&line)
}

// ── Marks ────────────────────────────────────────────────────────────────────

/// Around the number of an input mark. Private-use characters: no scenario
/// types them, and a console passes them on as text.
const MARK_START: &[u8] = &[0xEE, 0x80, 0x80]; // U+E000
const MARK_END: &[u8] = &[0xEE, 0x80, 0x81]; // U+E001

/// Typed after other input, it tells when the shell has read all of that.
pub(super) fn input_mark(id: u64) -> Vec<u8> {
    [MARK_START, id.to_string().as_bytes(), MARK_END].concat()
}

/// An output mark: an escape sequence no terminal knows, so it shows
/// nothing. `CSI`-free and unanswered.
pub(super) const OUTPUT_MARK_START: &[u8] = b"\x1b]7773;";

fn output_mark(id: u64) -> Vec<u8> {
    let mut mark = OUTPUT_MARK_START.to_vec();
    mark.extend(id.to_string().bytes());
    mark.push(b'\x07');
    mark
}

/// Takes the marks out of what is typed.
#[derive(Default)]
struct MarkFinder {
    /// The start of something that may become a mark.
    held: Vec<u8>,
}

impl MarkFinder {
    fn read(&mut self, bytes: &[u8]) -> Vec<FromShell> {
        self.held.extend_from_slice(bytes);
        let mut found = Vec::new();
        while let Some(start) = position(&self.held, MARK_START) {
            let after = start + MARK_START.len();
            let Some(len) = position(&self.held[after..], MARK_END) else {
                break;
            };
            let id = String::from_utf8_lossy(&self.held[after..after + len]).parse();
            if start > 0 {
                found.push(FromShell::Received(self.held[..start].to_vec()));
            }
            found.extend(id.ok().map(FromShell::Mark));
            self.held.drain(..after + len + MARK_END.len());
        }
        let typed = self.typed_len();
        if typed > 0 {
            found.push(FromShell::Received(self.held.drain(..typed).collect()));
        }
        found
    }

    /// How much of `held` can't be the beginning of a mark.
    fn typed_len(&self) -> usize {
        position(&self.held, MARK_START).unwrap_or_else(|| {
            let all = self.held.len();
            (all.saturating_sub(MARK_START.len() - 1)..all)
                .find(|&at| MARK_START.starts_with(&self.held[at..]))
                .unwrap_or(all)
        })
    }
}

pub(super) fn position(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|w| w == what)
}

// ── The program ──────────────────────────────────────────────────────────────

/// Whether the app started this process as a shell.
fn was_started_as_one() -> bool {
    std::env::var_os(PORT_VAR).is_some() && super::scratch::SHELLS.contains(&own_name().as_str())
}

fn own_name() -> String {
    let program = std::env::args_os().next().unwrap_or_default();
    let stem = std::path::Path::new(&program).file_stem();
    stem.unwrap_or_default().to_string_lossy().into_owned()
}

/// Runs as a shell, or as a program in one, if that is what the app started
/// this process as.
pub(super) fn run_if_started_as_one() -> Option<ExitCode> {
    // Idling first: what a shell starts inherits how it was started.
    if was_started_to_idle() {
        Some(idle())
    } else {
        was_started_as_one().then(run)
    }
}

fn run() -> ExitCode {
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("test shell: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> std::io::Result<()> {
    let port = std::env::var(PORT_VAR).unwrap_or_default();
    let port: u16 = port.parse().map_err(std::io::Error::other)?;
    // Before saying it has started: until then the terminal would echo.
    console::take_raw_input()?;
    let link = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    link.set_nodelay(true)?;

    // One thread writes, so messages never mix.
    let (messages, outbox) = mpsc::channel::<FromShell>();
    let mut writer = link.try_clone()?;
    std::thread::spawn(move || {
        for message in outbox {
            if send_line(&mut writer, &message).is_err() {
                break;
            }
        }
    });
    let started = FromShell::Started {
        pid: std::process::id(),
        name: own_name(),
        cwd: std::env::current_dir()?.to_string_lossy().into_owned(),
    };
    messages.send(started).map_err(std::io::Error::other)?;

    let screens = messages.clone();
    std::thread::spawn(move || {
        let code = print_what_is_sent(link, &screens).unwrap_or(1);
        std::process::exit(code);
    });

    let mut marks = MarkFinder::default();
    while let Some(typed) = console::read()? {
        for message in marks.read(&typed) {
            messages.send(message).map_err(std::io::Error::other)?;
        }
    }
    Ok(())
}

/// Set for the test program started as a program that only sleeps.
const IDLE_VAR: &str = "TERMINAL_STUDIO_TEST_IDLE";

/// Starts the test program under `name`, to sleep: what the app sees as the
/// program running. Not the system's `sleep`, which may be one program for
/// many tools, chosen by the name it is started with.
#[cfg(unix)]
fn idle_program(name: &str) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt as _;
    /// Nothing reads it: the app shows a program with its arguments.
    const ARGUMENT: &str = "600";
    std::process::Command::new(std::env::current_exe()?)
        .arg0(name)
        .arg(ARGUMENT)
        .env(IDLE_VAR, "1")
        .spawn()
}

fn was_started_to_idle() -> bool {
    std::env::var_os(IDLE_VAR).is_some()
}

fn idle() -> ExitCode {
    /// Longer than any scenario; it is stopped before.
    const LONGER_THAN_ANY_SCENARIO: Duration = Duration::from_secs(600);
    std::thread::sleep(LONGER_THAN_ANY_SCENARIO);
    ExitCode::SUCCESS
}

#[cfg(not(unix))]
fn idle_program(_name: &str) -> std::io::Result<std::process::Child> {
    Err(std::io::ErrorKind::Unsupported.into())
}

fn stop(running: &mut Option<std::process::Child>) {
    if let Some(mut child) = running.take() {
        child.kill().and_then(|()| child.wait()).ok();
    }
}

/// Runs until told to exit or the scenario is gone; the exit code.
fn print_what_is_sent(link: TcpStream, screens: &mpsc::Sender<FromShell>) -> std::io::Result<i32> {
    let mut running: Option<std::process::Child> = None;
    for line in BufReader::new(link).lines() {
        match serde_json::from_str(&line?)? {
            ToShell::Print { id, bytes } => {
                console::write(&[bytes, output_mark(id)].concat())?;
                if let Some(screen) = console::screen() {
                    screens.send(FromShell::Screen { after: id, screen }).ok();
                }
            }
            ToShell::Exit(code) => {
                stop(&mut running);
                return Ok(code);
            }
            ToShell::Run(name) => running = Some(idle_program(&name)?),
            ToShell::Stop => stop(&mut running),
        }
    }
    stop(&mut running);
    Ok(0)
}

#[cfg(unix)]
mod console {
    use std::io::{Read, Write};

    use super::ConsoleScreen;

    /// Keys arrive one by one, unchanged and not echoed.
    pub(super) fn take_raw_input() -> std::io::Result<()> {
        // SAFETY: `mode` is a plain C struct filled in by tcgetattr before it
        // is read, and standard input is open for the whole process.
        let failed = unsafe {
            let mut mode: libc::termios = std::mem::zeroed();
            libc::tcgetattr(libc::STDIN_FILENO, &mut mode) != 0 || {
                libc::cfmakeraw(&mut mode);
                libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &mode) != 0
            }
        };
        if failed {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    /// `None` once the terminal is closed.
    pub(super) fn read() -> std::io::Result<Option<Vec<u8>>> {
        const AT_ONCE: usize = 4096;
        let mut buffer = [0; AT_ONCE];
        let n = std::io::stdin().lock().read(&mut buffer)?;
        Ok((n > 0).then(|| buffer[..n].to_vec()))
    }

    pub(super) fn write(bytes: &[u8]) -> std::io::Result<()> {
        let mut out = std::io::stdout().lock();
        out.write_all(bytes)?;
        out.flush()
    }

    /// Nothing sits between the shell and the app here.
    pub(super) fn screen() -> Option<ConsoleScreen> {
        None
    }
}

#[cfg(windows)]
mod console {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::Console::*;

    use super::ConsoleScreen;

    const UTF8: u32 = 65001;

    fn input() -> HANDLE {
        // SAFETY: no arguments to get wrong; the handle is never closed.
        unsafe { GetStdHandle(STD_INPUT_HANDLE) }
    }

    fn output() -> HANDLE {
        // SAFETY: as above.
        unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
    }

    fn check(ok: i32) -> std::io::Result<()> {
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    /// Keys arrive one by one, unchanged and not echoed; escape sequences
    /// work both ways.
    pub(super) fn take_raw_input() -> std::io::Result<()> {
        let out_mode = ENABLE_PROCESSED_OUTPUT
            | ENABLE_WRAP_AT_EOL_OUTPUT
            | ENABLE_VIRTUAL_TERMINAL_PROCESSING
            | DISABLE_NEWLINE_AUTO_RETURN;
        // SAFETY: plain calls on this process's own console handles.
        unsafe {
            check(SetConsoleOutputCP(UTF8))?;
            check(SetConsoleMode(input(), ENABLE_VIRTUAL_TERMINAL_INPUT))?;
            check(SetConsoleMode(output(), out_mode))
        }
    }

    /// `None` once the console is closed.
    pub(super) fn read() -> std::io::Result<Option<Vec<u8>>> {
        const AT_ONCE: usize = 4096;
        let mut buffer = [0u16; AT_ONCE];
        let mut n = 0u32;
        // SAFETY: the buffer is as long as said, and both pointers live
        // through the call.
        check(unsafe {
            ReadConsoleW(
                input(),
                buffer.as_mut_ptr().cast(),
                AT_ONCE as u32,
                &mut n,
                std::ptr::null(),
            )
        })?;
        let typed = String::from_utf16_lossy(&buffer[..n as usize]);
        Ok((n > 0).then(|| typed.into_bytes()))
    }

    pub(super) fn write(bytes: &[u8]) -> std::io::Result<()> {
        /// The console takes only so much in one call.
        const AT_ONCE: usize = 8192;
        let text: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
        let mut rest = text.as_slice();
        while !rest.is_empty() {
            let mut written = 0u32;
            let n = rest.len().min(AT_ONCE) as u32;
            // SAFETY: `rest` holds at least `n` units.
            check(unsafe {
                WriteConsoleW(
                    output(),
                    rest.as_ptr().cast(),
                    n,
                    &mut written,
                    std::ptr::null(),
                )
            })?;
            rest = &rest[written as usize..];
        }
        Ok(())
    }

    /// What the console shows now.
    pub(super) fn screen() -> Option<ConsoleScreen> {
        // SAFETY: a plain C struct, filled in before it is read.
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
        // SAFETY: `info` lives through the call.
        check(unsafe { GetConsoleScreenBufferInfo(output(), &mut info) }).ok()?;
        let shown = info.srWindow;
        let columns = usize::try_from(shown.Right - shown.Left + 1).ok()?;
        let mut rows = Vec::new();
        for y in shown.Top..=shown.Bottom {
            let mut row = vec![0u16; columns];
            let mut read = 0u32;
            let from = COORD {
                X: shown.Left,
                Y: y,
            };
            // SAFETY: `row` has room for `columns` units.
            check(unsafe {
                ReadConsoleOutputCharacterW(
                    output(),
                    row.as_mut_ptr(),
                    columns as u32,
                    from,
                    &mut read,
                )
            })
            .ok()?;
            let text = String::from_utf16_lossy(&row[..read as usize]);
            rows.push(text.trim_end().to_owned());
        }
        let cursor = info.dwCursorPosition.Y - shown.Top;
        Some(ConsoleScreen {
            columns,
            rows,
            cursor: usize::try_from(cursor).ok()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything received, and the marks with how much came before each.
    fn read_all(chunks: &[&[u8]]) -> (Vec<u8>, Vec<(usize, u64)>) {
        let mut finder = MarkFinder::default();
        let (mut typed, mut marks) = (Vec::new(), Vec::new());
        for chunk in chunks {
            for message in finder.read(chunk) {
                match message {
                    FromShell::Received(bytes) => typed.extend(bytes),
                    FromShell::Mark(id) => marks.push((typed.len(), id)),
                    other => panic!("{other:?}"),
                }
            }
        }
        (typed, marks)
    }

    #[test]
    fn marks_are_taken_out_wherever_the_input_is_cut() {
        let all = [
            b"echo \x1b[A\xc3\xa9".to_vec(),
            input_mark(12),
            b"hi\r".to_vec(),
        ]
        .concat();
        let expected = (b"echo \x1b[A\xc3\xa9hi\r".to_vec(), vec![(10, 12)]);
        for cut in 0..=all.len() {
            let (a, b) = all.split_at(cut);
            assert_eq!(read_all(&[a, b]), expected, "cut at {cut}");
        }
    }

    #[test]
    fn a_character_like_a_marks_start_is_typed_on() {
        // U+E123 shares the first byte of a mark, U+E03F the first two.
        let typed = concat!('\u{E123}', 'x', '\u{E03F}', 'y').as_bytes();
        let one_by_one: Vec<&[u8]> = typed.chunks(1).collect();
        assert_eq!(read_all(&one_by_one), (typed.to_vec(), vec![]));
    }
}
