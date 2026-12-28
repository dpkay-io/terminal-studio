//! The scenario's end of its test shells: what each has received, and what
//! it should print. It also knows when a print has reached the terminal's
//! grid, and when a shell has read all that was typed, so a scenario waits
//! for exactly that and never for a time.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, BufReader};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, LazyLock};

use parking_lot::Mutex;

use super::console_screen::{self, ConsoleScreen};
use super::fake_shell::{self, input_mark, position, FromShell, ToShell, OUTPUT_MARK_START};
use super::terminal_screen::TerminalScreen;

/// The prompt every test shell prints.
pub(super) const PROMPT: &str = "ts$ ";

struct Shell {
    name: String,
    cwd: String,
    /// To its writer thread: writing never holds up the scenario, also
    /// while the shell reads nothing because its own output is stuck.
    outbox: mpsc::Sender<ToShell>,
    connected: bool,
    /// It has started, and its prompt is still to be printed.
    needs_prompt: bool,
    /// Typed into it before the last mark it read, and since.
    received: Vec<u8>,
    /// The same, for the scenario's own checks.
    unchecked: Vec<u8>,
    unmarked: Vec<u8>,
    last_mark: u64,
    /// Prints that have not reached the terminal yet.
    unfed: Vec<u64>,
    last_print: u64,
    /// What its console showed after a print, and which (Windows).
    screen: Option<(u64, ConsoleScreen)>,
}

/// A mark on its way to a shell.
pub(super) struct InputMark {
    pid: u32,
    id: u64,
}

/// Whether the system's console sits between a shell and the app.
pub(super) const HAS_CONSOLE: bool = cfg!(windows);

/// By process id: the one thing the app knows about a shell it started.
type Shells = BTreeMap<u32, Shell>;

pub(super) struct ShellLink {
    shells: Arc<Mutex<Shells>>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

impl ShellLink {
    /// Listens for the shells the app is about to start.
    pub(super) fn listen() -> std::io::Result<ShellLink> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        std::env::set_var(fake_shell::PORT_VAR, port.to_string());
        let shells = Arc::new(Mutex::new(Shells::new()));
        let link = ShellLink {
            shells: Arc::clone(&shells),
        };
        std::thread::spawn(move || {
            for shell in listener.incoming().flatten() {
                let shells = Arc::clone(&shells);
                std::thread::spawn(move || {
                    if let Err(e) = listen_to(shell, &shells) {
                        eprintln!("test shell: {e}");
                    }
                });
            }
        });
        Ok(link)
    }

    /// Prints `bytes` in the shell with process id `pid`.
    pub(super) fn print(&self, pid: u32, bytes: &[u8]) {
        let mut shells = self.shells.lock();
        let shell = shells.get_mut(&pid).expect("no such shell");
        shell.print(bytes.to_vec()).expect("the shell is gone");
    }

    pub(super) fn exit(&self, pid: u32, code: i32) {
        let mut shells = self.shells.lock();
        let shell = shells.get_mut(&pid).expect("no such shell");
        shell.send(ToShell::Exit(code)).expect("the shell is gone");
    }

    /// Has the shell with process id `pid` run a program, or stop it.
    pub(super) fn tell(&self, pid: u32, message: ToShell) {
        let mut shells = self.shells.lock();
        let shell = shells.get_mut(&pid).expect("no such shell");
        shell.send(message).expect("the shell is gone");
    }

    /// The prompt of the shell with process id `pid`, as it prints it.
    pub(super) fn prompt(&self, pid: u32) -> Vec<u8> {
        let shells = self.shells.lock();
        prompt_in(&shells.get(&pid).expect("no such shell").cwd)
    }

    /// Why the shell with process id `pid`, which the app shows as
    /// `session`, is not done starting, printing or exiting; `None` once it
    /// is.
    ///
    /// A shell gets its first prompt here, so only while the scenario waits
    /// for the app: in a single frame ([`super::Harness::record_frame`]) no
    /// shell is ever quick enough to show one.
    pub(super) fn busy(&self, pid: u32, session: u32, shown: &TerminalScreen) -> Option<String> {
        let mut shells = self.shells.lock();
        let Some(shell) = shells.get_mut(&pid) else {
            return Some("its shell has not started".into());
        };
        if !shell.connected {
            return Some("the app has not noticed that its shell exited".into());
        }
        if std::mem::take(&mut shell.needs_prompt) {
            let prompt = prompt_in(&shell.cwd);
            if let Err(e) = shell.print(prompt) {
                return Some(format!("its shell takes no prompt: {e}"));
            }
        }
        if !shell.has_arrived() {
            return Some("what its shell printed has not arrived".into());
        }
        if !HAS_CONSOLE && shell.screen.is_none() {
            return None;
        }
        // Marks overtake text and this message too: what the console showed
        // before the last print says nothing.
        let last = shell.last_print;
        let console = match &shell.screen {
            Some((after, console)) if *after == last => console,
            _ => return Some("what its console shows now is not known".into()),
        };
        if console.size() != shown.size() {
            // Resized since then. A print of nothing looks again.
            let size = console.size();
            return Some(match shell.print(Vec::new()) {
                Ok(()) => format!("its console is still {size:?} large"),
                Err(e) => format!("its shell can't look at its console: {e}"),
            });
        }
        (!console_screen::agree(session, shown, console)).then(|| {
            format!("it does not show what its console does yet:\n{console:#?}\nbut\n{shown:#?}")
        })
    }

    /// Whether everything every shell was told to print has reached its
    /// terminal.
    pub(super) fn all_arrived(&self) -> bool {
        let mut shells = self.shells.lock();
        shells.values_mut().all(Shell::has_arrived)
    }

    /// Whether the shell with process id `pid` runs and reads its keys
    /// itself: its terminal echoes none any more.
    pub(super) fn has_started(&self, pid: u32) -> bool {
        self.shells.lock().contains_key(&pid)
    }

    /// Whether the shell with process id `pid` has started and been given
    /// its prompt: only then can it be told to print something else.
    pub(super) fn is_ready(&self, pid: u32) -> bool {
        let shells = self.shells.lock();
        shells.get(&pid).is_some_and(|shell| !shell.needs_prompt)
    }

    /// Sends a mark through `input`, the way the app types into the shell.
    /// Once the shell [has read](Self::has_read) it, it has read all before.
    pub(super) fn mark_input(&self, pid: u32, input: &mpsc::SyncSender<Vec<u8>>) -> InputMark {
        let id = next_id();
        input.send(input_mark(id)).ok(); // closing: nothing more is typed
        InputMark { pid, id }
    }

    pub(super) fn has_read(&self, mark: &InputMark) -> bool {
        let shells = self.shells.lock();
        let shell = shells.get(&mark.pid);
        shell.is_none_or(|shell| !shell.connected || shell.last_mark >= mark.id)
    }

    pub(super) fn name(&self, pid: u32) -> Option<String> {
        Some(self.shells.lock().get(&pid)?.name.clone())
    }

    /// What was typed into the shell since the last call, up to the last
    /// mark: what comes later may still be on its way.
    pub(super) fn take_received(&self, pid: u32) -> Vec<u8> {
        let mut shells = self.shells.lock();
        shells
            .get_mut(&pid)
            .map(|shell| std::mem::take(&mut shell.received))
            .unwrap_or_default()
    }

    /// The same for what the scenario has not checked yet: the recording
    /// still gets all of it.
    pub(super) fn take_unchecked(&self, pid: u32) -> Vec<u8> {
        let mut shells = self.shells.lock();
        shells
            .get_mut(&pid)
            .map(|shell| std::mem::take(&mut shell.unchecked))
            .unwrap_or_default()
    }
}

impl Shell {
    /// A shell that has just said who it is, and is told things over `link`.
    fn new(name: String, cwd: String, link: TcpStream) -> Shell {
        Shell {
            name,
            cwd,
            outbox: writer_to(link),
            connected: true,
            needs_prompt: true,
            received: Vec::new(),
            unchecked: Vec::new(),
            unmarked: Vec::new(),
            last_mark: 0,
            unfed: Vec::new(),
            last_print: 0,
            screen: None,
        }
    }

    /// Forgets the prints that have reached the terminal; whether all have.
    fn has_arrived(&mut self) -> bool {
        let fed = FED.lock();
        self.unfed.retain(|id| !fed.contains(id));
        self.unfed.is_empty()
    }

    fn print(&mut self, bytes: Vec<u8>) -> std::io::Result<()> {
        let id = next_id();
        self.unfed.push(id);
        self.last_print = id;
        self.send(ToShell::Print { id, bytes })
    }

    /// Fails once writing to the shell has failed.
    fn send(&self, message: ToShell) -> std::io::Result<()> {
        let gone = |_| std::io::Error::from(std::io::ErrorKind::BrokenPipe);
        self.outbox.send(message).map_err(gone)
    }
}

/// A thread that writes what it is given to `link`, in order, until the
/// sender is dropped or a write fails.
fn writer_to(mut link: TcpStream) -> mpsc::Sender<ToShell> {
    let (outbox, messages) = mpsc::channel::<ToShell>();
    std::thread::spawn(move || {
        for message in messages {
            if let Err(e) = fake_shell::send_line(&mut link, &message) {
                eprintln!("test shell: {e}");
                break;
            }
        }
    });
    outbox
}

fn prompt_in(cwd: &str) -> Vec<u8> {
    format!("{}{PROMPT}", folder_report(cwd)).into_bytes()
}

/// Reports the folder the way a real shell's prompt hook does (OSC 7).
pub(super) fn folder_report(cwd: &str) -> String {
    let path = cwd.replace('%', "%25").replace('\\', "/");
    let slash = if path.starts_with('/') { "" } else { "/" };
    format!("\x1b]7;file://{slash}{path}\x07")
}

/// Reads one shell's messages until it is gone.
fn listen_to(link: TcpStream, shells: &Mutex<Shells>) -> std::io::Result<()> {
    link.set_nodelay(true)?;
    let mut lines = BufReader::new(link.try_clone()?).lines();
    let Some(first) = lines.next() else {
        return Ok(());
    };
    let FromShell::Started { pid, name, cwd } = serde_json::from_str(&first?)? else {
        return Err(std::io::Error::other("it did not say who it is"));
    };
    shells.lock().insert(pid, Shell::new(name, cwd, link));
    // An error is the connection closing with the shell.
    for line in lines.map_while(Result::ok) {
        let message = serde_json::from_str(&line)?;
        if let Some(shell) = shells.lock().get_mut(&pid) {
            match message {
                FromShell::Started { .. } => {}
                FromShell::Received(bytes) => shell.unmarked.extend(bytes),
                FromShell::Mark(id) => {
                    let typed = std::mem::take(&mut shell.unmarked);
                    shell.unchecked.extend_from_slice(&typed);
                    shell.received.extend(typed);
                    shell.last_mark = id;
                }
                FromShell::Screen { after, screen } => shell.screen = Some((after, screen)),
            }
        }
    }
    if let Some(shell) = shells.lock().get_mut(&pid) {
        shell.connected = false;
    }
    Ok(())
}

// ── Output marks, on the app's reader threads ────────────────────────────────

/// The output marks that have been fed to a terminal.
static FED: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Default::default);

thread_local! {
    /// The end of what this reader thread fed last: a mark may be cut.
    static TAIL: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Called by a terminal's reader thread after it has fed `bytes` to the
/// terminal: notes every output mark in them.
pub fn output_fed(bytes: &[u8]) {
    if !super::is_running() {
        return;
    }
    // For the log: on Windows the console has its own say in what arrives.
    let reader = std::thread::current();
    let reader = reader.name().unwrap_or_default();
    eprintln!("{reader} fed \"{}\"", bytes.escape_ascii());
    TAIL.with_borrow_mut(|tail| {
        tail.extend_from_slice(bytes);
        for id in take_marks(tail) {
            FED.lock().insert(id);
        }
    });
}

/// The marks in `bytes`, which keeps only what may be the start of another.
fn take_marks(bytes: &mut Vec<u8>) -> Vec<u64> {
    /// Longer than any mark.
    const KEEP: usize = 32;
    let mut marks = Vec::new();
    while let Some(start) = position(bytes, OUTPUT_MARK_START) {
        let digits = start + OUTPUT_MARK_START.len();
        let Some(len) = bytes[digits..].iter().position(|b| !b.is_ascii_digit()) else {
            break; // cut: the rest comes with the next bytes
        };
        let id = String::from_utf8_lossy(&bytes[digits..digits + len]);
        marks.extend(id.parse::<u64>());
        bytes.drain(..digits + len);
    }
    let extra = bytes.len().saturating_sub(KEEP);
    bytes.drain(..extra);
    marks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminal::Session;
    use std::time::Duration;

    #[test]
    fn output_marks_are_found_wherever_the_output_is_cut() {
        let all = b"text\x1b]7773;7\x07more\x1b]7773;18\x1b\\end".to_vec();
        for cut in 0..=all.len() {
            let mut tail = all[..cut].to_vec();
            let mut found = take_marks(&mut tail);
            tail.extend_from_slice(&all[cut..]);
            found.extend(take_marks(&mut tail));
            assert_eq!(found, [7, 18], "cut at {cut}");
        }
    }

    const PID: u32 = 7;

    /// One shell that has printed nothing yet, and what it is told.
    fn one_shell() -> (ShellLink, impl Iterator<Item = ToShell>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let link = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let told = BufReader::new(listener.accept().unwrap().0).lines();
        let shell = Shell::new("sh".into(), "/".into(), link);
        let shells = ShellLink {
            shells: Arc::new(Mutex::new(Shells::from([(PID, shell)]))),
        };
        let told = told.map(|line| serde_json::from_str(&line.unwrap()).unwrap());
        (shells, told)
    }

    /// The number of the next print, which has reached the terminal.
    fn arrived(told: &mut impl Iterator<Item = ToShell>) -> (u64, Vec<u8>) {
        let Some(ToShell::Print { id, bytes }) = told.next() else {
            panic!("no print");
        };
        FED.lock().insert(id);
        (id, bytes)
    }

    /// Far more than a connection holds, so that writing it on the
    /// scenario's thread would never end.
    #[test]
    fn printing_does_not_wait_for_the_shell_to_read() {
        const PARTS: u8 = 32;
        const PART: usize = 1 << 20;
        const PATIENCE: Duration = Duration::from_secs(30);
        let (shells, mut told) = one_shell();
        let (printed, done) = mpsc::channel();
        let printer = std::thread::spawn(move || {
            (0..PARTS).for_each(|part| shells.print(PID, &vec![part; PART]));
            printed.send(shells).ok();
        });
        let shells = done.recv_timeout(PATIENCE).expect("printing waits");
        printer.join().unwrap();
        for part in 0..PARTS {
            assert_eq!(arrived(&mut told).1, vec![part; PART]);
        }
        drop(shells);
        assert!(told.next().is_none(), "the writer ends with the shell");
    }

    #[test]
    fn a_shell_is_ready_once_it_was_given_its_prompt() {
        let (shells, mut told) = one_shell();
        assert!(!shells.is_ready(PID + 1), "it has not started");
        assert!(!shells.is_ready(PID));
        let nothing = TerminalScreen::of(&Session::new_for_test(1, 80, 24));
        assert!(shells.busy(PID, 1, &nothing).is_some());
        assert!(shells.is_ready(PID));
        assert_eq!(arrived(&mut told).1, prompt_in("/"));
    }

    #[test]
    fn only_the_console_as_it_is_now_counts() {
        const SESSION: u32 = 4242; // no other test uses it
        let session = Session::new_for_test(SESSION, 80, 24);
        console_screen::starts(SESSION, &session);
        let mut shown = TerminalScreen::of(&session);
        shown.rows[0] = "ts$".into();
        let (shells, mut told) = one_shell();
        let busy = |shown: &TerminalScreen| shells.busy(PID, SESSION, shown);
        let screen = |after, shown: &TerminalScreen| {
            let console = ConsoleScreen {
                columns: shown.columns,
                rows: shown.rows.clone(),
                cursor: shown.cursor,
            };
            shells.shells.lock().get_mut(&PID).unwrap().screen = Some((after, console));
        };

        assert!(busy(&shown).is_some(), "the prompt is on its way");
        let (prompt, _) = arrived(&mut told);
        // The mark was faster than the screen it belongs to.
        screen(prompt - 1, &shown);
        assert!(busy(&shown).is_some());
        screen(prompt, &shown);
        assert_eq!(busy(&shown), None);

        // The same text, but the terminal is narrower now.
        shown.columns = 70;
        console_screen::has_size(SESSION, 70, 24);
        assert!(busy(&shown).is_some());
        let (look, nothing) = arrived(&mut told);
        assert!(nothing.is_empty());
        assert!(busy(&shown).is_some());
        screen(look, &shown);
        assert_eq!(busy(&shown), None);
    }

    #[test]
    fn what_was_received_is_handed_over_once() {
        let (shells, _told) = one_shell();
        shells.shells.lock().get_mut(&PID).unwrap().unchecked = b"ls\r".to_vec();
        assert_eq!(shells.take_unchecked(PID), b"ls\r");
        assert!(shells.take_unchecked(PID).is_empty());
        assert!(shells.take_unchecked(PID + 1).is_empty(), "no such shell");
    }

    #[test]
    fn long_output_keeps_only_a_short_tail() {
        let mut tail = vec![b'x'; 100_000];
        assert!(take_marks(&mut tail).is_empty());
        assert!(tail.len() < 100);
    }

    #[test]
    fn the_prompt_reports_the_folder_as_shells_do() {
        assert_eq!(
            prompt_in("/work/50% off"),
            b"\x1b]7;file:///work/50%25 off\x07ts$ "
        );
        assert_eq!(prompt_in("C:\\work"), b"\x1b]7;file:///C:/work\x07ts$ ");
    }
}
