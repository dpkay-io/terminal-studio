//! Which Claude conversation each terminal holds, as the foreground worker
//! finds it (`claude_session.rs`), taken into the sessions each frame.

use super::App;

/// What the worker's report does to a terminal's conversation id.
#[derive(Debug, PartialEq, Eq)]
enum IdChange {
    Keep,
    Take(String),
    Clear,
}

/// What `found` does to the id `known`. A terminal that was `polled` without a
/// conversation loses its id, unless a command that starts Claude is still
/// waiting to be typed.
fn id_change(
    known: Option<&str>,
    found: Option<String>,
    polled: impl FnOnce() -> bool,
    pending_command: Option<&str>,
) -> IdChange {
    match found {
        Some(id) if known != Some(id.as_str()) => IdChange::Take(id),
        Some(_) => IdChange::Keep,
        None if known.is_some()
            && polled()
            && !pending_command.is_some_and(|c| c.contains("claude")) =>
        {
            IdChange::Clear
        }
        None => IdChange::Keep,
    }
}

impl App {
    pub(super) fn take_claude_ids(&mut self) {
        let worker = &self.workers.foreground_worker;
        let mut captured = false;
        for entry in &mut self.session_state.sessions {
            let change = id_change(
                entry.claude_session_id.as_deref(),
                worker.get_claude_session_id(entry.id),
                || worker.has_polled(entry.id),
                entry.pending_command.as_deref(),
            );
            match change {
                IdChange::Keep => {}
                IdChange::Take(id) => {
                    entry.claude_session_id = Some(id);
                    captured = true;
                }
                // Not saved here: the next save picks it up, which gives the
                // worker time to find Claude again if it is still starting.
                IdChange::Clear => entry.claude_session_id = None,
            }
        }
        if captured {
            self.save_session();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(known: Option<&str>, found: Option<&str>, polled: bool, pending: &str) -> IdChange {
        let pending = Some(pending).filter(|p| !p.is_empty());
        id_change(known, found.map(String::from), || polled, pending)
    }

    #[test]
    fn a_new_conversation_is_taken_and_the_same_one_kept() {
        assert_eq!(
            change(None, Some("a"), true, ""),
            IdChange::Take("a".into())
        );
        assert_eq!(
            change(Some("a"), Some("b"), true, ""),
            IdChange::Take("b".into())
        );
        assert_eq!(change(Some("a"), Some("a"), true, ""), IdChange::Keep);
    }

    #[test]
    fn an_id_the_worker_no_longer_finds_is_cleared_once_it_has_looked() {
        assert_eq!(change(Some("a"), None, true, ""), IdChange::Clear);
        assert_eq!(change(Some("a"), None, true, "ls"), IdChange::Clear);
        assert_eq!(change(Some("a"), None, false, ""), IdChange::Keep);
        assert_eq!(change(None, None, true, ""), IdChange::Keep);
    }

    #[test]
    fn an_id_whose_command_still_waits_is_kept() {
        let waiting = "claude --resume \"a\"";
        assert_eq!(change(Some("a"), None, true, waiting), IdChange::Keep);
    }

    #[test]
    fn the_worker_is_only_asked_whether_it_looked_when_that_decides() {
        let never = || -> bool { panic!("not asked") };
        assert_eq!(
            id_change(Some("a"), Some("a".into()), never, None),
            IdChange::Keep
        );
        assert_eq!(id_change(None, None, never, None), IdChange::Keep);
    }
}
