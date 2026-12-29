//! The conflict resolver's pane: opening a conflicted file and writing each
//! choice into it.
//!
//! A choice is written at once, so the pane never holds anything the file
//! does not. That makes one rule enough to never write over what another
//! program did (an editor, `git merge --abort`, the next step of a rebase):
//! a choice is only written while the file still holds what the pane last
//! read or wrote. Otherwise the pane shows the file as it is now, and says so.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::conflict_parser::{
    parse_conflict_file, reconstruct_content, resolve_all, resolve_block, ConflictFile, Resolution,
    MARKER_LEN,
};
use super::feedback::{FlashKind, FlashTarget};
use super::git_paths::git_relative;
use super::git_worker::GitPlace;
use super::pane::{PaneContent, PaneEntry};
use super::ui::conflict_resolver::ConflictAction;
use super::ui::git_panel::GitProblem;
use super::App;

/// Why a conflicted file has no two versions to choose from.
const FILE_GONE: &str = "It was deleted or renamed. Bring it back or leave it as it is, \
     then mark it as resolved with +.";
const NO_MARKERS: &str = "It holds none of git's conflict markers: it was resolved already, \
     or one side deleted it. Keep, edit or delete it, then mark it as resolved with +.";
const NOT_TEXT: &str = "It is not text. Put the version you want in its place, \
     then mark it as resolved with +.";

/// A choice counts only this long after the file was shown again: before that
/// it was aimed at what the pane showed until then, as the second click of a
/// double click is.
const TIME_TO_SEE: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub(super) struct ConflictResolverState {
    pub(super) path: PathBuf,
    /// How long git's markers are in this file.
    pub(super) marker_len: usize,
    pub(super) content: ConflictFile,
    /// Which reading of the file `content` is: another one numbers its
    /// conflicts anew. Choices made here are no other reading.
    pub(super) reading: u64,
    pub(super) resolved_count: usize,
    pub(super) side_by_side: bool,
    /// The last choice was not written, for the file had been changed: since
    /// when the pane shows it as it is now.
    pub(super) shown_again_at: Option<Instant>,
}

/// What became of a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chosen {
    Written,
    /// The file was not what the pane showed: nothing was written, and the
    /// pane shows it as it is now.
    ShownAgain,
    /// The file can't be read or written. The pane shows what it did before.
    Failed,
}

impl ConflictResolverState {
    /// The pane for a file that holds `text`.
    pub(super) fn showing(path: PathBuf, text: &str, marker_len: usize) -> Self {
        Self {
            content: parse_conflict_file(text, marker_len),
            path,
            marker_len,
            reading: 0,
            resolved_count: 0,
            side_by_side: false,
            shown_again_at: None,
        }
    }

    /// Shows the file as it is now, if that is not what the pane shows.
    /// Returns whether it was something else.
    fn refresh(&mut self) -> io::Result<bool> {
        let now = text_of(&self.path)?;
        let changed = now != reconstruct_content(&self.content.blocks);
        if changed {
            self.content = parse_conflict_file(&now, self.marker_len);
            self.reading += 1;
            self.resolved_count = 0;
        }
        Ok(changed)
    }

    fn choose(&mut self, action: ConflictAction, now: Instant) -> Chosen {
        match self.refresh() {
            Ok(true) => self.shown_again_at = Some(now),
            Ok(false) => {}
            Err(e) => return self.failed("read", &e),
        }
        let seen = |shown| now.saturating_duration_since(shown) >= TIME_TO_SEE;
        if !self.shown_again_at.is_none_or(seen) {
            return Chosen::ShownAgain;
        }
        self.shown_again_at = None;
        if self.content.total_conflicts == 0 {
            // Nothing to choose: writing would bring back a file that is gone.
            return Chosen::ShownAgain;
        }
        let mut chosen = self.content.clone();
        let resolved_count = match action {
            ConflictAction::Single {
                conflict_index,
                resolution,
            } => resolve_block(&mut chosen, conflict_index, resolution),
            ConflictAction::AllOurs => resolve_all(&mut chosen, Resolution::Ours),
            ConflictAction::AllTheirs => resolve_all(&mut chosen, Resolution::Theirs),
        };
        let text = reconstruct_content(&chosen.blocks);
        // A link stays one: what it points to is written.
        let written = if self.path.is_symlink() {
            let file = self.path.canonicalize();
            file.and_then(|file| crate::util::atomic_write(&file, &text))
        } else {
            crate::util::atomic_write(&self.path, &text)
        };
        if let Err(e) = written {
            return self.failed("write", &e);
        }
        self.content = chosen;
        self.resolved_count = resolved_count;
        Chosen::Written
    }

    fn failed(&self, what: &str, error: &io::Error) -> Chosen {
        log::error!("Failed to {what} {}: {error}", self.path.display());
        Chosen::Failed
    }

    /// The file's conflicts, those this pane can't resolve included.
    pub(super) fn conflicts(&self) -> usize {
        self.content.total_conflicts + self.content.unclear
    }

    pub(super) fn all_resolved(&self) -> bool {
        self.resolved_count == self.conflicts()
    }
}

/// What the file holds. One that is gone holds nothing: writing a choice
/// would bring it back.
fn text_of(path: &Path) -> io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

/// The resolver of the conflicted file `path`, or why there is none.
fn to_resolve(path: &Path, marker_len: usize) -> Result<ConflictResolverState, String> {
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => FILE_GONE.to_string(),
        io::ErrorKind::InvalidData => NOT_TEXT.to_string(),
        _ => format!("It can't be read: {e}"),
    })?;
    let state = ConflictResolverState::showing(path.to_path_buf(), &text, marker_len);
    if state.conflicts() == 0 {
        return Err(NO_MARKERS.into());
    }
    Ok(state)
}

impl App {
    /// Writes a choice made in the resolver pane `pane_id` into its file.
    pub(super) fn resolve_conflict(&mut self, pane_id: u32, action: ConflictAction) {
        let Some(state) = self.conflict_resolver_mut(pane_id) else {
            return;
        };
        let kind = match state.choose(action, crate::clock::now()) {
            Chosen::Written if state.all_resolved() => FlashKind::Success,
            Chosen::Written => return,
            Chosen::ShownAgain => FlashKind::Neutral,
            Chosen::Failed => FlashKind::Error,
        };
        self.flash.trigger(FlashTarget::Pane(pane_id), kind);
    }

    /// Shows the resolver for a conflicted file of `place`: its pane, brought
    /// up to date, or a new one while the file has conflicts to resolve.
    pub(super) fn open_conflict_resolver(&mut self, place: &GitPlace, path: PathBuf) {
        let marker_len = self.marker_len_of(place, &path);
        let open = self.pane_state.panes.iter_mut().find_map(|p| {
            let PaneContent::ConflictResolver(state) = &mut p.content else {
                return None;
            };
            (state.path == path).then_some((p.id, state))
        });
        if let Some((pane_id, state)) = open {
            state.marker_len = marker_len;
            match state.refresh() {
                Ok(_) => state.shown_again_at = None,
                Err(e) => {
                    state.failed("read", &e);
                }
            }
            self.activate_and_scroll_to_pane(pane_id);
            return;
        }
        match to_resolve(&path, marker_len) {
            Ok(state) => self.add_conflict_resolver(state),
            Err(why) => {
                let file = path.file_name().unwrap_or(path.as_os_str());
                let title = format!("Nothing to choose in {}", file.to_string_lossy());
                self.report_git_problem(&place.root, GitProblem::new(title, why));
                self.flash.trigger(FlashTarget::Global, FlashKind::Neutral);
            }
        }
    }

    fn marker_len_of(&self, place: &GitPlace, path: &Path) -> usize {
        let watched = self.watch_state.as_ref();
        let data = watched.and_then(|watched| watched.dir_data.get(&place.cwd));
        let state = data.and_then(|data| data.git.as_ref()?.as_ref().ok());
        let name = git_relative(&place.root, path);
        state
            .zip(name)
            .and_then(|(state, name)| state.marker_lens.get(&name).copied())
            .unwrap_or(MARKER_LEN)
    }

    fn add_conflict_resolver(&mut self, state: ConflictResolverState) {
        let pane_id = self.pane_state.next_pane_id;
        self.pane_state.next_pane_id += 1;
        self.pane_state.panes.push(PaneEntry {
            id: pane_id,
            content: PaneContent::ConflictResolver(state),
            manual_width: None,
            last_size: (0, 0),
            labels: vec![],
            last_active_at: crate::util::now_millis(),
            workspace_id: self.active_group,
        });
        self.pane_state.pane_trees.insert(
            pane_id,
            crate::pane_tree::PaneNode::Leaf {
                pane_id,
                last_size: (0, 0),
            },
        );
        self.pane_state
            .add_pane_to_group(self.pane_state.focused_group_id, pane_id, None);
        self.activate_and_scroll_to_pane(pane_id);
    }

    fn conflict_resolver_mut(&mut self, pane_id: u32) -> Option<&mut ConflictResolverState> {
        let pane = self.pane_state.panes.iter_mut().find(|p| p.id == pane_id)?;
        match &mut pane.content {
            PaneContent::ConflictResolver(state) => Some(state),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = "\
top
<<<<<<< HEAD
one of ours
=======
one of theirs
>>>>>>> br
middle
<<<<<<< HEAD
two of ours
=======
two of theirs
>>>>>>> br
";

    impl ConflictResolverState {
        /// A choice made once the pane was seen.
        fn choose_later(&mut self, action: ConflictAction) -> Chosen {
            let shown = self.shown_again_at;
            self.choose(
                action,
                shown.map_or_else(Instant::now, |at| at + TIME_TO_SEE),
            )
        }
    }

    fn take(conflict_index: usize, resolution: Resolution) -> ConflictAction {
        ConflictAction::Single {
            conflict_index,
            resolution,
        }
    }

    /// A conflicted file and the pane opened on it.
    fn opened(text: &str) -> (tempfile::TempDir, ConflictResolverState) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("story.txt");
        std::fs::write(&path, text).unwrap();
        (dir, ConflictResolverState::showing(path, text, MARKER_LEN))
    }

    fn read(state: &ConflictResolverState) -> String {
        std::fs::read_to_string(&state.path).unwrap()
    }

    #[test]
    fn each_choice_is_written_at_once() {
        let (_dir, mut state) = opened(TWO);
        assert_eq!(
            state.choose_later(take(0, Resolution::Ours)),
            Chosen::Written
        );
        assert!(read(&state).starts_with("top\none of ours\nmiddle\n<<<<<<< HEAD\n"));
        assert!(!state.all_resolved());
        assert_eq!(
            state.choose_later(ConflictAction::AllTheirs),
            Chosen::Written
        );
        assert_eq!(read(&state), "top\none of ours\nmiddle\ntwo of theirs\n");
        assert!(state.all_resolved());
    }

    /// The bug: choosing a side put a file in the place of the link.
    #[cfg(unix)]
    #[test]
    fn a_link_stays_one_and_its_file_is_written() {
        let (dir, state) = opened(TWO);
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&state.path, &link).unwrap();
        let mut through_link = ConflictResolverState::showing(link.clone(), TWO, MARKER_LEN);
        let chosen = through_link.choose_later(ConflictAction::AllOurs);
        assert_eq!(chosen, Chosen::Written);
        assert!(link.is_symlink());
        assert_eq!(read(&state), "top\none of ours\nmiddle\ntwo of ours\n");
    }

    /// The bug: clicking such a file did nothing at all.
    #[test]
    fn a_file_without_two_versions_to_choose_from_says_why() {
        let (dir, state) = opened(TWO);
        assert_eq!(to_resolve(&state.path, MARKER_LEN).unwrap().conflicts(), 2);
        let gone = dir.path().join("gone.txt");
        assert_eq!(to_resolve(&gone, MARKER_LEN).unwrap_err(), FILE_GONE);
        std::fs::write(&state.path, "kept by one side\n").unwrap();
        assert_eq!(to_resolve(&state.path, MARKER_LEN).unwrap_err(), NO_MARKERS);
        std::fs::write(&state.path, [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(to_resolve(&state.path, MARKER_LEN).unwrap_err(), NOT_TEXT);
    }

    /// The bug: the second click of a double click on All Ours was made for
    /// every conflict of a file that had only just come up.
    #[test]
    fn a_file_shown_again_is_seen_before_a_choice_in_it_counts() {
        let (_dir, mut state) = opened(TWO);
        let edited = TWO.replace("middle", "middle, edited elsewhere");
        std::fs::write(&state.path, &edited).unwrap();
        let shown = Instant::now();
        let all = || ConflictAction::AllOurs;

        assert_eq!(state.choose(all(), shown), Chosen::ShownAgain);
        let second_click = shown + TIME_TO_SEE / 2;
        assert_eq!(state.choose(all(), second_click), Chosen::ShownAgain);
        assert_eq!(read(&state), edited);
        assert!(state.shown_again_at.is_some(), "the pane still says so");

        assert_eq!(state.choose(all(), shown + TIME_TO_SEE), Chosen::Written);
        assert_eq!(state.conflicts(), state.resolved_count);
    }

    #[test]
    fn a_file_changed_outside_is_shown_and_never_written_over() {
        let (_dir, mut state) = opened(TWO);
        let edited = TWO.replace("middle", "middle, edited elsewhere");
        std::fs::write(&state.path, &edited).unwrap();

        let chosen = state.choose_later(take(0, Resolution::Ours));
        assert_eq!(chosen, Chosen::ShownAgain);
        assert_eq!(read(&state), edited);
        assert!(state.shown_again_at.is_some(), "and the pane says so");
        assert_eq!(state.reading, 1);

        // Now that it is shown, the same choice counts.
        assert_eq!(
            state.choose_later(take(0, Resolution::Ours)),
            Chosen::Written
        );
        assert!(!state.shown_again_at.is_some());
        assert_eq!(state.reading, 1, "a choice made here is no other reading");
        assert!(read(&state).starts_with("top\none of ours\nmiddle, edited elsewhere\n"));
    }

    #[test]
    fn an_aborted_merge_stays_aborted() {
        let (_dir, mut state) = opened(TWO);
        state.choose_later(take(0, Resolution::Ours));
        let restored = "top\none of ours\nmiddle\ntwo of ours\n";
        std::fs::write(&state.path, restored).unwrap();
        let chosen = state.choose_later(take(1, Resolution::Theirs));
        assert_eq!(chosen, Chosen::ShownAgain);
        assert_eq!(read(&state), restored);
        assert_eq!(state.content.total_conflicts, 0, "nothing left to choose");
    }

    #[test]
    fn a_deleted_file_is_not_brought_back() {
        let (_dir, mut state) = opened(TWO);
        std::fs::remove_file(&state.path).unwrap();
        assert_eq!(
            state.choose_later(ConflictAction::AllOurs),
            Chosen::ShownAgain
        );
        assert!(!state.path.exists());
        assert_eq!(state.content.total_conflicts, 0);
        state.choose_later(ConflictAction::AllOurs);
        assert!(!state.path.exists(), "nor by choosing again");
    }

    #[test]
    fn a_conflict_it_cannot_resolve_is_never_done() {
        let unclear = "<<<<<<< HEAD\nInstall\n=======\na\n=======\nb\n>>>>>>> br\n";
        let (_dir, mut state) = opened(&format!("{TWO}{unclear}"));
        assert_eq!(state.choose_later(ConflictAction::AllOurs), Chosen::Written);
        assert!(read(&state).ends_with(unclear));
        assert_eq!((state.resolved_count, state.conflicts()), (2, 3));
        assert!(!state.all_resolved());
    }

    #[test]
    fn a_choice_that_cannot_be_written_is_not_shown_as_made() {
        let (_dir, mut state) = opened(TWO);
        // A folder in the file's place can be neither read nor written.
        std::fs::remove_file(&state.path).unwrap();
        std::fs::create_dir(&state.path).unwrap();
        assert_eq!(state.choose_later(ConflictAction::AllOurs), Chosen::Failed);
        assert_eq!(state.resolved_count, 0);
        assert_eq!(state.content.total_conflicts, 2);
    }

    #[test]
    fn opening_it_again_shows_the_next_conflict() {
        let (_dir, mut state) = opened(TWO);
        state.choose_later(ConflictAction::AllOurs);
        assert!(!state.refresh().unwrap(), "its own writes are no change");
        assert!(state.all_resolved());
        std::fs::write(&state.path, TWO.replace("one", "three")).unwrap();
        assert!(state.refresh().unwrap());
        assert_eq!(
            (state.resolved_count, state.content.total_conflicts),
            (0, 2)
        );
    }
}
