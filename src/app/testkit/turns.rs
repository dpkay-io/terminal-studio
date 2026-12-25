//! Drawing and background work take turns, so that it is always known which
//! work a change on screen comes from, however fast or slow a thread is.
//!
//! While the scenario draws, every other thread waits before it hands
//! anything to the app. Once nothing moves any more, one piece of work is
//! done from beginning to end; then the scenario draws again. If the thread
//! did not ask for a frame in its turn, nothing new may show: outside a
//! scenario it would show only with the next input.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};

/// One piece of work that is done.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Done {
    pub(super) name: String,
    /// The thread asked for a frame while it was at it.
    pub(super) asked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Floor {
    /// Nobody waits for anybody: no app is running, or it is quitting and
    /// waits for its threads itself.
    Free,
    /// This thread draws, everybody else waits.
    Drawing(ThreadId),
    /// The next piece of work may begin.
    Open(ThreadId),
}

struct State {
    floor: Floor,
    /// The work that has its turn.
    working: Option<String>,
    /// The work that had it last, until the scenario has heard of it.
    done: Option<Done>,
    /// Closed terminals, by session.
    closed: BTreeSet<u32>,
}

/// Whose turn it is to be.
#[derive(Clone, Copy)]
enum For {
    Itself,
    /// What reads a terminal's output, by session.
    Terminal(u32),
}

struct Turns {
    state: Mutex<State>,
    changed: Condvar,
}

static TURNS: Turns = Turns::new();

thread_local! {
    /// While this thread has its turn: whether it has asked for a frame.
    static ASKED: Cell<Option<bool>> = const { Cell::new(None) };
}

// ── For the threads of the app ───────────────────────────────────────────────

/// A thread's turn, until this is dropped.
#[must_use = "the turn is over once this is dropped"]
pub(crate) struct Turn {
    /// `None`: it did not have to wait for one.
    turns: Option<&'static Turns>,
}

/// Waits for this thread's turn to hand something to the app. Everything
/// from the first change to the request for a frame belongs in one turn.
pub(crate) fn turn(name: impl Into<String>) -> Turn {
    TURNS.take(name.into(), For::Itself)
}

/// A turn for the thread that reads the output of `session`. Once the
/// terminal is closed it waits no more: the app has let go of it, and on
/// Windows may be waiting itself until all output has been read.
pub(crate) fn terminal_turn(session: u32, name: &str) -> Turn {
    TURNS.take(name.into(), For::Terminal(session))
}

/// The app is about to let go of the terminal of `session`.
pub(crate) fn terminal_closes(session: u32) {
    TURNS.state.lock().closed.insert(session);
    TURNS.changed.notify_all();
}

/// There is a new terminal of this number: they start from 1 again after a
/// restart.
pub(super) fn terminal_starts(session: u32) {
    TURNS.state.lock().closed.remove(&session);
}

/// This thread asks for a frame.
pub(super) fn asked() {
    if ASKED.get().is_some() {
        ASKED.set(Some(true));
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(turns) = self.turns {
            turns.give_back();
        }
    }
}

// ── For the scenario ─────────────────────────────────────────────────────────

/// From now on this thread draws, and the others wait for their turns.
pub(super) fn begin() {
    TURNS.set(Floor::Drawing(std::thread::current().id()));
}

/// From now on nobody waits.
pub(super) fn end() {
    TURNS.set(Floor::Free);
}

/// Lets one piece of work be done, if one is waiting or comes up within
/// `wait`. An error if it is not done by `deadline`.
pub(super) fn let_one_work(wait: Duration, deadline: Instant) -> Result<Option<Done>, String> {
    TURNS.let_one_work(wait, deadline)
}

impl Turns {
    const fn new() -> Turns {
        Turns {
            state: Mutex::new(State {
                floor: Floor::Free,
                working: None,
                done: None,
                closed: BTreeSet::new(),
            }),
            changed: Condvar::new(),
        }
    }

    fn set(&self, floor: Floor) {
        let mut state = self.state.lock();
        state.floor = floor;
        state.done = None;
        self.changed.notify_all();
    }

    fn take(&'static self, name: String, whose: For) -> Turn {
        let nothing = Turn { turns: None };
        if ASKED.get().is_some() {
            return nothing; // part of the turn it already has
        }
        let me = std::thread::current().id();
        let mut state = self.state.lock();
        loop {
            if matches!(whose, For::Terminal(id) if state.closed.contains(&id)) {
                return nothing;
            }
            match state.floor {
                Floor::Free => return nothing,
                Floor::Drawing(it) | Floor::Open(it) if it == me => return nothing,
                Floor::Open(_) if state.working.is_none() && state.done.is_none() => break,
                Floor::Drawing(_) | Floor::Open(_) => self.changed.wait(&mut state),
            }
        }
        state.working = Some(name);
        ASKED.set(Some(false));
        Turn { turns: Some(self) }
    }

    fn give_back(&self) {
        let asked = ASKED.take().unwrap_or_default();
        let mut state = self.state.lock();
        if let Some(name) = state.working.take() {
            state.done = Some(Done { name, asked });
        }
        self.changed.notify_all();
    }

    fn let_one_work(&self, wait: Duration, deadline: Instant) -> Result<Option<Done>, String> {
        let me = std::thread::current().id();
        let until = deadline.min(Instant::now() + wait);
        let mut state = self.state.lock();
        state.floor = Floor::Open(me);
        self.changed.notify_all();
        let result = loop {
            if let Some(done) = state.done.take() {
                break Ok(Some(done));
            }
            let until = if state.working.is_some() {
                deadline
            } else {
                until
            };
            if Instant::now() >= until {
                break match &state.working {
                    Some(name) => Err(format!("{name} is still at work")),
                    None => Ok(None),
                };
            }
            self.changed.wait_until(&mut state, until);
        };
        state.floor = Floor::Drawing(me);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    const LONG: Duration = Duration::from_secs(10);
    const SHORT: Duration = Duration::from_millis(20);

    /// Turns of its own for a test, which draws.
    fn drawing() -> &'static Turns {
        let turns: &'static Turns = Box::leak(Box::new(Turns::new()));
        turns.set(Floor::Drawing(thread::current().id()));
        turns
    }

    fn next(turns: &Turns) -> Option<(String, bool)> {
        let done = turns.let_one_work(LONG, Instant::now() + LONG).unwrap();
        done.map(|done| (done.name, done.asked))
    }

    #[test]
    fn work_waits_until_it_is_let_and_one_is_done_at_a_time() {
        let turns = drawing();
        let (at_work, log) = mpsc::channel();
        let threads: Vec<_> = (0..3)
            .map(|_| {
                let at_work = at_work.clone();
                thread::spawn(move || {
                    let _turn = turns.take("work".into(), For::Itself);
                    at_work.send(()).unwrap();
                })
            })
            .collect();
        thread::sleep(SHORT);
        for done_before in 0..3 {
            assert_eq!(log.try_iter().count(), usize::from(done_before > 0));
            assert_eq!(next(turns), Some(("work".into(), false)));
        }
        threads.into_iter().for_each(|t| t.join().unwrap());
        let more = turns.let_one_work(SHORT, Instant::now() + LONG).unwrap();
        assert_eq!(more, None);
    }

    #[test]
    fn only_a_request_of_the_thread_itself_in_its_turn_counts() {
        let turns = drawing();
        let work = |name: &'static str, in_turn: fn(), afterwards: fn()| {
            thread::spawn(move || {
                let turn = turns.take(name.into(), For::Itself);
                in_turn();
                drop(turn);
                afterwards();
            });
            next(turns).unwrap()
        };
        assert!(work("asks", asked, || {}).1);
        assert!(!work("asks too late", || {}, asked).1);
        let another = || thread::spawn(asked).join().unwrap();
        assert!(!work("another asks", another, || {}).1);
    }

    #[test]
    fn nobody_waits_for_itself_or_when_there_are_no_turns() {
        let turns = drawing();
        drop(turns.take("the one that draws".into(), For::Itself));
        thread::spawn(move || {
            let _turn = turns.take("outer".into(), For::Itself);
            drop(turns.take("inner".into(), For::Itself));
            asked();
        });
        assert_eq!(next(turns), Some(("outer".into(), true)));

        turns.set(Floor::Free);
        let free = thread::spawn(move || drop(turns.take("work".into(), For::Itself)));
        free.join().unwrap();
    }

    #[test]
    fn a_closed_terminal_is_waited_for_no_more() {
        const SESSION: u32 = 1;
        let turns = drawing();
        let (done, is_done) = mpsc::channel();
        thread::spawn(move || {
            drop(turns.take("output".into(), For::Terminal(SESSION)));
            done.send(()).unwrap();
        });
        assert!(is_done.recv_timeout(SHORT).is_err(), "it waits");
        turns.state.lock().closed.insert(SESSION);
        turns.changed.notify_all();
        is_done.recv_timeout(LONG).unwrap();
    }

    #[test]
    fn work_that_does_not_end_is_named() {
        let turns = drawing();
        let (end, ended) = mpsc::channel::<()>();
        thread::spawn(move || {
            let _turn = turns.take("endless".into(), For::Itself);
            ended.recv().ok();
        });
        let result = turns.let_one_work(LONG, Instant::now() + 5 * SHORT);
        assert_eq!(result, Err("endless is still at work".into()));
        drop(end);
    }
}
