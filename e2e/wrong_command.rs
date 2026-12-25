//! End-to-end check of PR 85 with the real app, one file, no dependencies:
//!   rustc -O --edition 2021 e2e/wrong_command.rs -o e2e-run
//!   e2e-run <app> <expect: fixed|old>
//! Everything it writes goes to a fresh temp folder, the app included
//! (APPDATA, XDG_CONFIG_HOME, HOME). It only ends processes it started.
//!
//!   A  a program running in a terminal is saved, and started again after a restart
//!   B  a terminal at its prompt saves no command, and nothing is typed after a restart
//!   C  Windows: the shell gets the id of an ended process whose child still runs.
//!      old: that child's command is saved and run after a restart; fixed: neither
//!      Other systems: such a child never keeps the ended process as its parent
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const ORPHANS: usize = if cfg!(windows) { 400 } else { 40 };
#[cfg(windows)]
const TRIES: usize = 40;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("worker") | Some("orphan") => idle(&args[1], Path::new(&args[2])),
        Some("parent") => {
            detached(Command::new(&args[2]).arg("orphan").arg(&args[3])).spawn().expect("orphan");
        }
        Some("leftover") => leftover(Path::new(&args[2])),
        Some("starttime") => starttime(args[2].parse().unwrap()),
        // The old app on macOS: a saved command comes back with all its
        // arguments as one. Counted as started, and reported.
        Some(one) if args.len() == 2 && one.starts_with("worker ") => {
            fs::write(Path::new(&one[7..]).join("glued.txt"), "").unwrap();
            idle("worker", Path::new(&one[7..]))
        }
        Some(app) if args.len() == 3 => run(Path::new(app), &args[2]),
        _ => { eprintln!("usage: e2e-run <app> <fixed|old>"); exit(2) }
    }
}

/// Notes that it was started, then waits to be told to stop (15 minutes at most).
fn idle(role: &str, dir: &Path) {
    let line = format!("{role} {}\n", std::process::id());
    fs::OpenOptions::new().create(true).append(true).open(dir.join("runs.txt")).unwrap().write_all(line.as_bytes()).unwrap();
    println!("{role} is running");
    let end = Instant::now() + Duration::from_secs(900);
    while !dir.join("stop").exists() && Instant::now() < end { std::thread::sleep(Duration::from_millis(300)); }
}

fn detached(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x8); } // DETACHED_PROCESS
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

struct T { dir: PathBuf, app: PathBuf, failed: Vec<String> }

impl T {
    fn check(&mut self, ok: bool, what: &str) {
        println!("  {} {what}", if ok { "PASS" } else { "FAIL" });
        if !ok { self.failed.push(what.into()); }
    }
    fn data(&self) -> PathBuf { self.dir.join("config").join("terminal-studio") }
    fn runs(&self, role: &str) -> usize {
        fs::read_to_string(self.dir.join("runs.txt")).unwrap_or_default().lines().filter(|l| l.starts_with(role)).count()
    }
    fn session(&self) -> String { fs::read_to_string(self.data().join("session.json")).unwrap_or_default() }

    /// A new config with one terminal, and `command` saved for it.
    fn fresh(&self, command: Option<&str>) {
        let _ = fs::remove_dir_all(self.dir.join("config"));
        fs::create_dir_all(self.data()).unwrap();
        fs::create_dir_all(self.dir.join("home")).unwrap();
        let command = command.map_or("null".into(), json);
        let cwd = json(&self.dir.join("home").to_string_lossy());
        fs::write(self.data().join("session.json"), format!(
            r#"{{"sessions":[{{"cwd":{cwd},"command":{command}}}],"panes":[{{"content":{{"Terminal":{{"session_index":0}}}},"manual_width":null}}],"active_pane_index":0}}"#)).unwrap();
        fs::write(self.data().join("settings.json"), r#"{"last_update_check":4102444800}"#).unwrap();
    }

    fn start(&self) -> App {
        let _ = fs::remove_dir_all(self.data().join("logs"));
        let err = fs::File::create(self.dir.join("stderr.txt")).unwrap();
        let config = self.dir.join("config");
        let home = self.dir.join("home");
        let mut cmd = Command::new(&self.app);
        cmd.arg("--no-singleton").current_dir(&home)
            .env("RUST_LOG", "debug").env("APPDATA", &config).env("XDG_CONFIG_HOME", &config)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(err);
        if !cfg!(windows) { cmd.env("HOME", &home); }
        App(cmd.spawn().expect("the app starts"))
    }

    fn log(&self) -> String {
        let mut all = fs::read_to_string(self.dir.join("stderr.txt")).unwrap_or_default();
        for f in fs::read_dir(self.data().join("logs")).into_iter().flatten().flatten() {
            all += &String::from_utf8_lossy(&fs::read(f.path()).unwrap_or_default());
        }
        all
    }
    fn replayed(&self) -> Option<String> {
        self.log().lines().find(|l| l.contains("replaying command")).map(|l| l.split("replaying command").nth(1).unwrap().to_string())
    }

    /// Waits for a new session file (it names a new output file) the app wrote after it captured the terminal's
    /// output (10 s of quiet; the running program is long known then).
    fn saved_command(&self, app: &mut App) -> Result<Option<String>, String> {
        let old = fs::read_to_string(self.dir.join("last-save.txt")).unwrap_or_default();
        let end = Instant::now() + Duration::from_secs(100);
        while Instant::now() < end {
            app.alive()?;
            let s = self.session();
            if let Some(file) = value(&s, "scrollback_file").flatten().filter(|f| *f != old) {
                fs::write(self.dir.join("last-save.txt"), file).unwrap();
                return Ok(value(&s, "command").flatten());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(format!("no save within 100 s; session.json: {:.600}", self.session()))
    }

    /// The next start has no saved output: then a saved command is typed.
    fn forget_output(&self) {
        let mut n = 0;
        let mut dirs = vec![self.data()];
        while let Some(d) = dirs.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                if e.path().is_dir() { dirs.push(e.path()) }
                else if e.path().extension().is_some_and(|x| x == "zst") { fs::remove_file(e.path()).unwrap(); n += 1; }
            }
        }
        println!("  (removed {n} saved output file(s))");
    }

    fn no_crash(&mut self, step: &str) {
        let crash = fs::read_to_string(self.data().join("crash.log")).unwrap_or_default();
        let ok = !crash.contains("PANIC") && !self.log().contains("panicked at");
        self.check(ok, &format!("{step}: no thread panicked"));
        if !ok { println!("{crash}"); }
    }
}

struct App(Child);
impl App {
    fn alive(&mut self) -> Result<(), String> {
        match self.0.try_wait() { Ok(Some(s)) => Err(format!("the app ended by itself: {s}")), _ => Ok(()) }
    }
    fn end(mut self) { let _ = self.0.kill(); let _ = self.0.wait(); std::thread::sleep(Duration::from_millis(1500)); }
}

fn json(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

/// The first value of `key`: `None` no such key, `Some(None)` null.
fn value(text: &str, key: &str) -> Option<Option<String>> {
    let rest = text.split_once(&format!("\"{key}\""))?.1.trim_start().strip_prefix(':')?.trim_start();
    let Some(rest) = rest.strip_prefix('"') else { return Some(None) };
    let (mut out, mut chars) = (String::new(), rest.chars());
    while let Some(c) = chars.next() { match c { '"' => break, '\\' => out.extend(chars.next()), c => out.push(c) } }
    Some(Some(out))
}

fn run(app: &Path, expect: &str) {
    assert!(["fixed", "old"].contains(&expect));
    let base = if cfg!(target_os = "macos") { PathBuf::from("/private/tmp") } else { std::env::temp_dir() };
    let dir = base.join(format!("ts-e2e-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let me = std::env::current_exe().unwrap();
    let worker = dir.join(format!("e2e-worker-{}{EXE}", std::process::id()));
    let orphan = dir.join(format!("e2e-orphan-{}{EXE}", std::process::id()));
    fs::copy(&me, &worker).unwrap();
    fs::copy(&me, &orphan).unwrap();
    println!("app {} ({expect}), folder {}", app.display(), dir.display());
    let mut t = T { dir: dir.clone(), app: app.canonicalize().unwrap(), failed: vec![] };
    for (name, step) in [("A", a as fn(&mut T, &str) -> Result<(), String>), ("B", b), ("C", c)] {
        println!("{name}");
        if let Err(e) = step(&mut t, expect) { t.check(false, &format!("{name}: {e}")); println!("--- end of log\n{}", tail(&t.log(), 25)); }
    }
    fs::write(dir.join("stop"), "").unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let left: Vec<_> = processes().into_iter().filter(|p| p.2.contains(&format!("e2e-worker-{}", std::process::id())) || p.2.contains(&format!("e2e-orphan-{}", std::process::id()))).collect();
    t.check(left.is_empty(), &format!("nothing left running {left:?}"));
    println!("RESULT {} {}", if t.failed.is_empty() { "PASS" } else { "FAIL" }, t.failed.join(" | "));
    exit(if t.failed.is_empty() { 0 } else { 1 });
}

fn tail(s: &str, n: usize) -> String { let l: Vec<_> = s.lines().collect(); l[l.len().saturating_sub(n)..].join("\n") }

fn a(t: &mut T, expect: &str) -> Result<(), String> {
    let worker = t.dir.join(format!("e2e-worker-{}{EXE}", std::process::id()));
    let call = if cfg!(windows) { "& " } else { "" };
    t.fresh(Some(&format!("{call}\"{}\" worker \"{}\"", worker.display(), t.dir.display())));
    let mut app = t.start();
    let saved = t.saved_command(&mut app)?;
    println!("  saved command: {saved:?}");
    t.check(t.runs("worker") == 1, "A: the saved command was typed and ran once");
    t.check(saved.as_deref().is_some_and(|c| c.contains("e2e-worker") && c.contains("worker")), "A: the running program is saved, with its command line");
    t.no_crash("A");
    app.end();
    t.forget_output();
    let mut app = t.start();
    let again = t.saved_command(&mut app)?;
    println!("  after the restart typed: {:?}", t.replayed());
    t.check(t.runs("worker") == 2, "A: after the restart it ran again");
    let glued = t.dir.join("glued.txt").exists();
    if expect == "old" && cfg!(target_os = "macos") {
        t.check(glued, "A: the old app on macOS joins its arguments into one");
    } else {
        t.check(!glued, "A: its arguments are kept apart");
    }
    t.check(again == saved, "A: and is saved again, the same");
    app.end();
    Ok(())
}

fn b(t: &mut T, _: &str) -> Result<(), String> {
    t.fresh(None);
    let mut app = t.start();
    let saved = t.saved_command(&mut app)?;
    t.check(saved.is_none(), &format!("B: no command saved at a prompt (got {saved:?})"));
    app.end();
    t.forget_output();
    let mut app = t.start();
    t.saved_command(&mut app)?;
    t.check(t.replayed().is_none(), "B: nothing typed after the restart");
    t.no_crash("B");
    app.end();
    Ok(())
}

/// Ends `ORPHANS` processes whose children live on, and returns their ids.
fn orphans(t: &T) -> HashSet<u32> {
    let (me, orphan) = (std::env::current_exe().unwrap(), t.dir.join(format!("e2e-orphan-{}{EXE}", std::process::id())));
    let mut parents: Vec<Child> = (0..ORPHANS).map(|_| detached(Command::new(&me).arg("parent").arg(&orphan).arg(&t.dir)).spawn().unwrap()).collect();
    let ids = parents.iter_mut().map(|p| { p.wait().unwrap(); p.id() }).collect();
    let end = Instant::now() + Duration::from_secs(60);
    while t.runs("orphan") < ORPHANS && Instant::now() < end { std::thread::sleep(Duration::from_millis(100)); }
    drop(parents); // the ids are free only now
    ids
}

#[cfg(not(windows))]
fn c(t: &mut T, _: &str) -> Result<(), String> {
    let ended = orphans(t);
    let orphans: Vec<_> = processes().into_iter().filter(|p| p.2.contains(&format!("e2e-orphan-{}", std::process::id()))).collect();
    t.check(orphans.len() == ORPHANS, &format!("C: {} of {ORPHANS} programs run on after their parent ended", orphans.len()));
    t.check(!orphans.is_empty() && orphans.iter().all(|p| !ended.contains(&p.1)), "C: none of them names the ended process as its parent");
    Ok(())
}

#[cfg(windows)]
fn c(t: &mut T, expect: &str) -> Result<(), String> {
    let ended = orphans(t);
    println!("  {} programs run on after their parent ended", t.runs("orphan"));
    for attempt in 1..=TRIES {
        // Ended ids are given out again in turn; threads use them up fast.
        let mut used = 0;
        while used < 400_000 { used += 1; if ended.contains(&std::thread::spawn(|| unsafe { win::GetCurrentThreadId() }).join().unwrap()) { break; } }
        t.fresh(None);
        let mut app = t.start();
        let mut shell = None;
        let end = Instant::now() + Duration::from_secs(20);
        while shell.is_none() && Instant::now() < end {
            app.alive()?;
            std::thread::sleep(Duration::from_millis(200));
            shell = processes().into_iter().find(|p| p.1 == app.0.id() && p.2.eq_ignore_ascii_case("powershell.exe")).map(|p| p.0);
        }
        let shell = shell.ok_or("the app started no shell")?;
        let below: Vec<_> = processes().into_iter().filter(|p| p.1 == shell && p.2.contains("e2e-orphan-")).collect();
        println!("  try {attempt}: {used} ids used up, the shell got id {shell}, orphans naming it as parent: {}", below.len());
        if below.is_empty() { app.end(); continue; }
        let saved = t.saved_command(&mut app)?;
        println!("  saved command: {saved:?}");
        let before = t.runs("orphan");
        app.end();
        t.forget_output();
        let mut app = t.start();
        t.saved_command(&mut app)?;
        println!("  after the restart typed: {:?}, wrong program started: {}", t.replayed(), t.runs("orphan") - before);
        if expect == "old" {
            t.check(saved.as_deref().is_some_and(|c| c.contains("e2e-orphan")), "C: the old app saves the wrong command");
            t.check(t.runs("orphan") > before, "C: the old app runs it after a restart");
        } else {
            t.check(saved.is_none(), "C: no wrong command is saved");
            t.check(t.replayed().is_none() && t.runs("orphan") == before, "C: nothing is typed or run after a restart");
        }
        t.no_crash("C");
        app.end();
        return Ok(());
    }
    Err(format!("the shell never got an ended process's id in {TRIES} tries: not tested"))
}

/// `(id, parent, name)` of every process; elsewhere than on Windows its command
/// line, as Linux cuts names to 15 characters.
#[cfg(not(windows))]
fn processes() -> Vec<(u32, u32, String)> {
    let out = Command::new("ps").args(["-axo", "pid=,ppid=,args="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        Some((w.next()?.parse().ok()?, w.next()?.parse().ok()?, w.collect::<Vec<_>>().join(" ")))
    }).collect()
}

#[cfg(not(windows))]
fn starttime(_: u32) { println!("Windows only") }

#[cfg(not(windows))]
fn leftover(_: &Path) { println!("Windows only") }

/// What of the app's processes is left once it is gone, three times each:
/// ended by force, and closed as a user does (close button, Enter in the dialog).
#[cfg(windows)]
fn leftover(app: &Path) {
    let dir = std::env::temp_dir().join(format!("ts-e2e-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let worker = dir.join("e2e-worker.exe");
    fs::copy(std::env::current_exe().unwrap(), &worker).unwrap();
    let t = T { dir: dir.clone(), app: app.canonicalize().unwrap(), failed: vec![] };
    let mut left_over = 0;
    let only = std::env::args().nth(3); // "force": ten times by force, with a program running
    let hows: &[&str] = if only.is_some() { &["force"; 10] } else { &["force", "close", "force", "close", "force", "close"] };
    for &how in hows {
        for command in [None, Some(format!("& \"{}\" worker \"{}\"", worker.display(), dir.display()))] {
            if only.is_some() && command.is_none() { continue; }
            t.fresh(command.as_deref());
            let mut app = t.start();
            let started = Instant::now();
            // How the processes below it come and go in its first 8 seconds.
            let mut last = usize::MAX;
            while started.elapsed() < Duration::from_secs(8) {
                let all = processes();
                let children: Vec<_> = all.iter().filter(|p| p.1 == app.0.id()).collect();
                if children.len() != last { last = children.len(); println!("  {:.1} s: {} processes in all, right below the app: {:?}", started.elapsed().as_secs_f32(), all.len(), children); }
                std::thread::sleep(Duration::from_millis(100));
            }
            if let Err(e) = app.alive() { println!("{how}: {e}"); continue; }
            let id = app.0.id();
            let all = processes();
            let mut below = vec![id];
            let mut at = 0;
            while at < below.len() { let up = below[at]; below.extend(all.iter().filter(|p| p.1 == up && p.0 != up).map(|p| p.0)); at += 1; }
            let ours: Vec<_> = all.into_iter().filter(|p| below[1..].contains(&p.0)).collect();
            let names = |v: &[(u32, u32, String)]| v.iter().map(|p| format!("{} {}<-{}", p.2, p.0, p.1)).collect::<Vec<_>>().join(", ");
            println!("{how}, {}: app {id}, below it: {}", if command.is_some() { "a program running" } else { "at the prompt" }, names(&ours));
            if ours.is_empty() {
                fn show(d: &Path) { for f in fs::read_dir(d).into_iter().flatten().flatten() { let f = f.path(); if f.is_dir() { show(&f) } else if f.to_string_lossy().contains(".log") { println!("  log {}:\n{}", f.display(), fs::read_to_string(&f).unwrap_or_default().lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")); } } }
                show(&dir);
            }
            if how == "force" { let _ = app.0.kill(); } else {
                win::close(id);
                let end = Instant::now() + Duration::from_secs(15);
                while app.alive().is_ok() && Instant::now() < end { std::thread::sleep(Duration::from_millis(500)); win::enter(id); }
                println!("   closed: {:?}", app.0.try_wait());
                let _ = app.0.kill();
            }
            let _ = app.0.wait();
            let gone = Instant::now();
            for seconds in [1, 3, 10] {
                while gone.elapsed() < Duration::from_secs(seconds) { std::thread::sleep(Duration::from_millis(50)); }
                let now = processes();
                let left: Vec<_> = ours.iter().filter(|p| now.contains(p)).cloned().collect();
                println!("   after {seconds} s left: {}", if left.is_empty() { "nothing".into() } else { names(&left) });
                if seconds == 10 && !left.is_empty() {
                    left_over += 1;
                    for p in &left { win::end(p.0); } // ours: started by the app this test started
                }
            }
        }
    }
    println!("RESULT {left_over} of {} runs left something behind", if only.is_some() { 10 } else { 12 });
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(windows)]
mod win {
    #[repr(C)]
    pub struct Entry { pub size: u32, _a: u32, pub pid: u32, _b: usize, _c: u32, _d: u32, pub parent: u32, _e: i32, _f: u32, pub name: [u16; 260] }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentThreadId() -> u32;
        pub fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        pub fn Process32FirstW(snap: isize, e: *mut Entry) -> i32;
        pub fn Process32NextW(snap: isize, e: *mut Entry) -> i32;
        pub fn CloseHandle(h: isize) -> i32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn GetProcessTimes(h: isize, a: *mut u64, b: *mut u64, c: *mut u64, d: *mut u64) -> i32;
        pub fn GetLastError() -> u32;
        fn TerminateProcess(h: isize, code: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(f: extern "system" fn(isize, isize) -> i32, l: isize) -> i32;
        fn GetWindowThreadProcessId(w: isize, pid: *mut u32) -> u32;
        fn IsWindowVisible(w: isize) -> i32;
        fn PostMessageW(w: isize, m: u32, wp: usize, lp: isize) -> i32;
    }
    struct Find { pid: u32, found: Vec<isize> }
    extern "system" fn each(w: isize, l: isize) -> i32 {
        unsafe {
            let find = &mut *(l as *mut Find);
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == find.pid && IsWindowVisible(w) != 0 { find.found.push(w); }
        }
        1
    }
    fn windows(pid: u32) -> Vec<isize> {
        let mut find = Find { pid, found: vec![] };
        unsafe { EnumWindows(each, &mut find as *mut Find as isize); }
        find.found
    }
    pub fn close(pid: u32) { for w in windows(pid) { unsafe { PostMessageW(w, 0x10, 0, 0); } } } // WM_CLOSE
    pub fn enter(pid: u32) { for w in windows(pid) { unsafe { PostMessageW(w, 0x100, 0x0D, 0x1C0001); PostMessageW(w, 0x101, 0x0D, 0xC01C0001); } } }
    pub fn end(pid: u32) { unsafe { let h = OpenProcess(1, 0, pid); if h != 0 { TerminateProcess(h, 1); CloseHandle(h); } } }
}

#[cfg(windows)]
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    unsafe {
        let snap = win::CreateToolhelp32Snapshot(2, 0);
        let mut e: win::Entry = std::mem::zeroed();
        e.size = std::mem::size_of::<win::Entry>() as u32;
        let mut more = win::Process32FirstW(snap, &mut e);
        while more != 0 {
            let n = e.name.iter().position(|&c| c == 0).unwrap_or(260);
            all.push((e.pid, e.parent, String::from_utf16_lossy(&e.name[..n])));
            more = win::Process32NextW(snap, &mut e);
        }
        win::CloseHandle(snap);
    }
    all
}

/// What the fix asks Windows, for one process: when did it start?
#[cfg(windows)]
fn starttime(pid: u32) {
    unsafe {
        let h = win::OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
        if h == 0 { println!("process {pid}: NOT readable, error {}", win::GetLastError()); return; }
        let (mut s, mut x, mut k, mut u) = (0u64, 0, 0, 0);
        let ok = win::GetProcessTimes(h, &mut s, &mut x, &mut k, &mut u);
        println!("process {pid}: readable={} started={s}", ok != 0);
        win::CloseHandle(h);
    }
}
