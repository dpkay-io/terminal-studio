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
use std::time::Instant;

use parking_lot::{Condvar, Mutex};

use super::console_screen::{self, ConsoleScreen};
use super::fake_shell::{self, input_mark, position, FromShell, ToShell, OUTPUT_MARK_START};

/// The prompt every test shell prints.
pub(super) const PROMPT: &str = "ts$ ";

/// Woken by anything a waiting scenario may be waiting for.
#[derive(Default)]
pub(super) struct Wake {
    woken: Mutex<bool>,
    changed: Condvar,
}

impl Wake {
    pub(super) fn wake(&self) {
        *self.woken.lock() = true;
        self.changed.notify_all();
    }

    /// Until the next `wake` (or one not waited for yet), at most until
    /// `deadline`.
    pub(super) fn wait_until(&self, deadline: Instant) {
        let mut woken = self.woken.lock();
        if !*woken {
            self.changed.wait_until(&mut woken, deadline);
        }
        *woken = false;
    }
}

struct Shell {
    name: String,
    cwd: String,
    link: TcpStream,
    connected: bool,
    /// It has started, and its prompt is still to be printed.
    needs_prompt: bool,
    /// Typed into it before the last mark it read, and since.
    received: Vec<u8>,
    unmarked: Vec<u8>,
    last_mark: u64,
    /// Prints that have not reached the terminal yet.
    unfed: Vec<u64>,
    /// What its console showed after its last print (Windows).
    screen: Option<ConsoleScreen>,
}

/// By process id: the one thing the app knows about a shell it started.
type Shells = BTreeMap<u32, Shell>;

pub(super) struct ShellLink {
    shells: Arc<Mutex<Shells>>,
    wake: Arc<Wake>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

impl ShellLink {
    /// Listens for the shells the app is about to start.
    pub(super) fn listen(wake: Arc<Wake>) -> std::io::Result<ShellLink> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        std::env::set_var(fake_shell::PORT_VAR, port.to_string());
        let shells = Arc::new(Mutex::new(Shells::new()));
        let link = ShellLink {
            shells: Arc::clone(&shells),
            wake: Arc::clone(&wake),
        };
        std::thread::spawn(move || {
            for shell in listener.incoming().flatten() {
                let (shells, wake) = (Arc::clone(&shells), Arc::clone(&wake));
                std::thread::spawn(move || {
                    if let Err(e) = listen_to(shell, &shells, &wake) {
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
        fake_shell::send_line(&mut shell.link, &ToShell::Exit(code)).expect("the shell is gone");
    }

    /// The prompt of the shell with process id `pid`, as it prints it.
    pub(super) fn prompt(&self, pid: u32) -> Vec<u8> {
        let shells = self.shells.lock();
        prompt_in(&shells.get(&pid).expect("no such shell").cwd)
    }

    /// Why the shell with process id `pid`, which shows `screen` in the app
    /// as `session`, `columns` wide, is not done starting, printing or
    /// exiting; `None` once it is.
    ///
    /// A shell gets its first prompt here, so only while the scenario waits
    /// for the app: in a single frame ([`super::Harness::record_frame`]) no
    /// shell is ever quick enough to show one.
    pub(super) fn busy(
        &self,
        pid: u32,
        session: u32,
        columns: usize,
        screen: &[String],
    ) -> Option<String> {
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
        let fed = FED.lock();
        shell.unfed.retain(|id| !fed.contains(id));
        if !shell.unfed.is_empty() {
            return Some("what its shell printed has not arrived".into());
        }
        let console = shell.screen.as_ref()?;
        if console.size() != (columns, screen.len()) {
            // Resized since the last print: what the console showed then
            // says nothing about now. A print of nothing looks again.
            let size = console.size();
            return Some(match shell.print(Vec::new()) {
                Ok(()) => format!("its console is still {size:?} large"),
                Err(e) => format!("its shell can't look at its console: {e}"),
            });
        }
        let (console, restored) = (&console.rows, console_screen::restored(session));
        (!console_screen::agree(screen, console, &restored)).then(|| {
            format!("it does not show what its console does yet:\n{console:#?}\nbut\n{screen:#?}")
        })
    }

    /// Sends a mark through `input`, the way the app types into the shell,
    /// and waits until the shell has read up to it. An error past `deadline`.
    pub(super) fn wait_for_input(
        &self,
        pid: u32,
        input: &mpsc::SyncSender<Vec<u8>>,
        deadline: Instant,
    ) -> Result<(), String> {
        let id = next_id();
        if input.send(input_mark(id)).is_err() {
            return Ok(()); // closing: nothing more is typed
        }
        loop {
            match self.shells.lock().get(&pid) {
                Some(shell) if shell.connected && shell.last_mark < id => {}
                _ => return Ok(()),
            }
            if Instant::now() >= deadline {
                return Err("its shell has not read what was typed".into());
            }
            self.wake.wait_until(deadline);
        }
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
}

impl Shell {
    fn print(&mut self, bytes: Vec<u8>) -> std::io::Result<()> {
        let id = next_id();
        self.unfed.push(id);
        fake_shell::send_line(&mut self.link, &ToShell::Print { id, bytes })
    }
}

/// Reports the folder the way a real shell's prompt hook does (OSC 7).
fn prompt_in(cwd: &str) -> Vec<u8> {
    let path = cwd.replace('%', "%25").replace('\\', "/");
    let slash = if path.starts_with('/') { "" } else { "/" };
    format!("\x1b]7;file://{slash}{path}\x07{PROMPT}").into_bytes()
}

/// Reads one shell's messages until it is gone.
fn listen_to(link: TcpStream, shells: &Mutex<Shells>, wake: &Wake) -> std::io::Result<()> {
    link.set_nodelay(true)?;
    let mut lines = BufReader::new(link.try_clone()?).lines();
    let Some(first) = lines.next() else {
        return Ok(());
    };
    let FromShell::Started { pid, name, cwd } = serde_json::from_str(&first?)? else {
        return Err(std::io::Error::other("it did not say who it is"));
    };
    {
        let shell = Shell {
            name,
            link,
            connected: true,
            needs_prompt: true,
            received: Vec::new(),
            unmarked: Vec::new(),
            last_mark: 0,
            unfed: Vec::new(),
            screen: None,
            cwd,
        };
        shells.lock().insert(pid, shell);
    }
    wake.wake();
    // An error is the connection closing with the shell.
    for line in lines.map_while(Result::ok) {
        let message = serde_json::from_str(&line)?;
        if let Some(shell) = shells.lock().get_mut(&pid) {
            match message {
                FromShell::Started { .. } => {}
                FromShell::Received(bytes) => shell.unmarked.extend(bytes),
                FromShell::Mark(id) => {
                    let typed = std::mem::take(&mut shell.unmarked);
                    shell.received.extend(typed);
                    shell.last_mark = id;
                }
                FromShell::Screen(screen) => shell.screen = Some(screen),
            }
        }
        wake.wake();
    }
    if let Some(shell) = shells.lock().get_mut(&pid) {
        shell.connected = false;
    }
    wake.wake();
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

    #[test]
    fn after_a_resize_the_console_is_looked_at_again() {
        const PID: u32 = 7;
        const SESSION: u32 = 4242; // no other test restores text into it
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let link = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut asked = BufReader::new(listener.accept().unwrap().0).lines();
        let mut shell = Shell {
            name: "sh".into(),
            cwd: "/".into(),
            link,
            connected: true,
            needs_prompt: false,
            received: Vec::new(),
            unmarked: Vec::new(),
            last_mark: 0,
            unfed: Vec::new(),
            screen: None,
        };
        let screen = |columns| ConsoleScreen {
            columns,
            rows: vec!["ts$".into(), String::new()],
        };
        shell.screen = Some(screen(80));
        let shells = ShellLink {
            shells: Arc::new(Mutex::new(Shells::from([(PID, shell)]))),
            wake: Arc::default(),
        };
        let shown = screen(80).rows;
        assert_eq!(shells.busy(PID, SESSION, 80, &shown), None);

        // The same text, but the terminal is narrower now.
        assert!(shells.busy(PID, SESSION, 70, &shown).is_some());
        let look: ToShell = serde_json::from_str(&asked.next().unwrap().unwrap()).unwrap();
        let ToShell::Print { id, bytes } = look else {
            panic!("{look:?}");
        };
        assert!(bytes.is_empty());

        // Not before that has arrived, and the console has the new size.
        shells.shells.lock().get_mut(&PID).unwrap().screen = Some(screen(70));
        assert!(shells.busy(PID, SESSION, 70, &shown).is_some());
        FED.lock().insert(id);
        assert_eq!(shells.busy(PID, SESSION, 70, &shown), None);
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
