//! Panics on any thread of the scenario. A background thread that dies takes
//! nothing else down with it, and its work looks done; the app itself
//! catches some. None may pass unnoticed.

use std::panic::PanicHookInfo;

use parking_lot::Mutex;

static PANICS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Notes every panic from now on, and prints it as before.
pub(super) fn note_them() {
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        PANICS.lock().push(describe(info));
        print(info);
    }));
}

fn describe(info: &PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("without a name");
    let place = info.location().map(ToString::to_string).unwrap_or_default();
    let said = info.payload_as_str().unwrap_or("no message");
    format!("thread {name} panicked at {place}: {said}")
}

/// Every panic so far.
pub(super) fn so_far() -> Vec<String> {
    PANICS.lock().clone()
}
