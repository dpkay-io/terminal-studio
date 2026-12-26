//! Restored sessions on screen whose shell is not running yet, and why.
//!
//! Such a tab stays a [`DeferredTerminal`](super::pane::PaneContent), with its
//! folder, name and saved output, so nothing is lost and it can still start.

use std::collections::HashMap;

use super::spawn_guard::NextSpawn;
use super::state::MAX_SESSIONS;

/// Why a restored session on screen has not started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NotStarted {
    /// Several started just before it: it follows by itself in a moment.
    Soon,
    /// As many run as may: it follows by itself once one is closed.
    TooMany,
    /// Its shell could not be started: tried again when asked, or when the
    /// tab is shown again.
    Failed,
    /// Terminals were started without end, and none is until a restart.
    Stopped,
}

impl NotStarted {
    /// What keeps a session from being started now, with `running` ones
    /// there and the next start allowed at `next`.
    pub(super) fn before_starting(running: usize, next: NextSpawn) -> Option<Self> {
        match next {
            NextSpawn::Never => Some(NotStarted::Stopped),
            _ if running >= MAX_SESSIONS => Some(NotStarted::TooMany),
            NextSpawn::In(_) => Some(NotStarted::Soon),
            NextSpawn::Now => None,
        }
    }

    /// Whether it is left alone until asked to try again; the others go on
    /// by themselves as soon as they may.
    pub(super) fn waits_for_the_user(self) -> bool {
        self == NotStarted::Failed
    }

    /// What the tab says; `keeps_output` when there is saved output.
    pub(super) fn message(self, keeps_output: bool) -> String {
        let mut message = self.reason();
        if keeps_output && matches!(self, NotStarted::Failed | NotStarted::Stopped) {
            message.push_str(" Its saved output is kept.");
        }
        message
    }

    fn reason(self) -> String {
        match self {
            NotStarted::Soon => "This terminal starts in a moment\u{2026}".to_owned(),
            NotStarted::TooMany => format!(
                "{MAX_SESSIONS} terminals are running, the most there can be. \
                 This one starts when you close another."
            ),
            NotStarted::Failed => "This terminal could not be started.".to_owned(),
            NotStarted::Stopped => "Too many terminals were started at once. This one starts \
                 after Terminal Studio is restarted."
                .to_owned(),
        }
    }
}

/// The restored sessions a window shows that have not started, by pane.
#[derive(Default)]
pub(super) struct NotStartedTabs(HashMap<u32, NotStarted>);

impl NotStartedTabs {
    pub(super) fn get(&self, pane_id: u32) -> Option<NotStarted> {
        self.0.get(&pane_id).copied()
    }

    /// Whether `pane_id` may be tried again without being asked to.
    pub(super) fn may_try(&self, pane_id: u32) -> bool {
        self.get(pane_id)
            .is_none_or(|why| !why.waits_for_the_user())
    }

    /// Notes why `pane_id` has not started; whether that is news.
    pub(super) fn note(&mut self, pane_id: u32, why: NotStarted) -> bool {
        self.0.insert(pane_id, why) != Some(why)
    }

    /// Forgets `pane_id`: it started, or is to be tried again.
    pub(super) fn forget(&mut self, pane_id: u32) {
        self.0.remove(&pane_id);
    }

    /// Forgets every tab that is not among the `shown` ones, so it is tried
    /// again when it is shown again.
    pub(super) fn keep_shown(&mut self, shown: &[u32]) {
        self.0.retain(|pane_id, _| shown.contains(pane_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SOON: NextSpawn = NextSpawn::In(Duration::from_secs(1));

    #[test]
    fn only_a_limit_keeps_a_session_from_starting() {
        let why = NotStarted::before_starting;
        assert_eq!(why(0, NextSpawn::Now), None);
        assert_eq!(why(MAX_SESSIONS - 1, NextSpawn::Now), None);
        assert_eq!(why(0, SOON), Some(NotStarted::Soon));
        assert_eq!(why(MAX_SESSIONS, NextSpawn::Now), Some(NotStarted::TooMany));
        assert_eq!(why(MAX_SESSIONS, SOON), Some(NotStarted::TooMany));
        assert_eq!(why(0, NextSpawn::Never), Some(NotStarted::Stopped));
        assert_eq!(
            why(MAX_SESSIONS, NextSpawn::Never),
            Some(NotStarted::Stopped),
            "closing one would not help"
        );
    }

    #[test]
    fn a_failed_one_is_tried_again_only_when_asked_or_shown_again() {
        let mut tabs = NotStartedTabs::default();
        assert!(tabs.may_try(1), "never tried");
        assert!(tabs.note(1, NotStarted::Failed));
        assert!(!tabs.note(1, NotStarted::Failed), "nothing new");
        assert!(!tabs.may_try(1));

        tabs.keep_shown(&[1, 2]);
        assert!(!tabs.may_try(1), "still on screen");
        tabs.keep_shown(&[2]);
        assert!(tabs.may_try(1), "it was away");

        tabs.note(1, NotStarted::Failed);
        tabs.forget(1);
        assert!(tabs.may_try(1), "asked to");
    }

    #[test]
    fn one_held_back_by_a_limit_goes_on_by_itself() {
        let mut tabs = NotStartedTabs::default();
        for why in [NotStarted::Soon, NotStarted::TooMany, NotStarted::Stopped] {
            assert!(tabs.note(1, why));
            assert!(tabs.may_try(1), "{why:?}");
        }
    }

    #[test]
    fn the_message_names_the_limit_and_only_output_there_is() {
        let message = NotStarted::TooMany.message(true);
        assert!(message.starts_with(&MAX_SESSIONS.to_string()), "{message}");
        for why in [NotStarted::Failed, NotStarted::Stopped] {
            assert!(why.message(true).ends_with("Its saved output is kept."));
            assert!(!why.message(false).contains("output"), "{why:?}");
        }
    }
}
