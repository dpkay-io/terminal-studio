//! Shortcuts that arrange tabs, splits and side panels.
//!
//! A terminal hands every key to its shell unless it is a shortcut; a file
//! editor keeps its keys for typing. These chords mean nothing to a text
//! editor, so they work while one has the keyboard too — without that, ⇧⌘W
//! could not close an edited file, the one close that asks to save first.
//! Both input paths run them through [`App::apply_layout_shortcut`].

use super::back_navigation::HistoryStep;
use super::input;
use super::pane::PaneContent;
use super::unsplit::Unsplit;
use super::window_id;
use super::App;
use crate::pane_tree::SplitDir;
use crate::shortcuts::AppAction;
use crate::workspace::WindowId;

/// What a layout shortcut leaves for the rest of the frame to do.
#[derive(Default)]
pub(super) struct LayoutRequests {
    pub(super) split: Option<SplitDir>,
    pub(super) unsplit: Option<Unsplit>,
    pub(super) close_pane: bool,
    pub(super) activate_pane: Option<u32>,
}

/// The text box of the right panel's notes in `window`.
pub(super) fn notes_text_id(window: Option<&WindowId>) -> egui::Id {
    window_id(window, "notes_textedit")
}

impl LayoutRequests {
    /// Whether another tab may be in front once these are done.
    pub(super) fn any(&self) -> bool {
        let Self {
            split,
            unsplit,
            close_pane,
            activate_pane,
        } = self;
        split.is_some() || unsplit.is_some() || *close_pane || activate_pane.is_some()
    }

    /// These, over what was asked for `earlier`: what a frame's keys ask wins.
    pub(super) fn over(self, earlier: Self) -> Self {
        Self {
            split: self.split.or(earlier.split),
            unsplit: self.unsplit.or(earlier.unsplit),
            close_pane: self.close_pane || earlier.close_pane,
            activate_pane: self.activate_pane.or(earlier.activate_pane),
        }
    }
}

impl App {
    /// Run one shortcut for which [`AppAction::arranges_layout`] holds.
    pub(super) fn apply_layout_shortcut(
        &mut self,
        action: AppAction,
        requests: &mut LayoutRequests,
    ) {
        match action {
            AppAction::SplitHorizontal => requests.split = Some(SplitDir::Horizontal),
            AppAction::SplitVertical => requests.split = Some(SplitDir::Vertical),
            AppAction::Unsplit | AppAction::UnsplitAll => {
                requests.unsplit = Unsplit::for_action(action, self.pane_state.focused_group_id);
            }
            AppAction::CloseCurrentPane => requests.close_pane = true,
            AppAction::ToggleLeftSidebar
            | AppAction::ToggleRightSidebar
            | AppAction::ToggleTabBar => {
                self.toggle_view(action);
            }
            // Both cycle inside the focused split only. Cycling across every
            // visible pane used to yank focus into another split, which has no
            // way back on the keyboard now that each split owns its own order.
            AppAction::SwitchToLastSession => {
                let allowed = self.tab_cycle_candidates();
                requests.activate_pane = self
                    .pane_state
                    .previous_active_pane(self.pane_state.active_pane_id, &allowed);
            }
            AppAction::GoBack | AppAction::GoForward => {
                if let Some(step) = HistoryStep::for_action(action) {
                    requests.activate_pane = self.history_target(step);
                }
            }
            AppAction::PreviousTab | AppAction::NextTab => {
                if let Some(cur) = self.pane_state.active_pane_id {
                    let allowed = self.tab_cycle_candidates();
                    let target = if action == AppAction::PreviousTab {
                        self.pane_state.prev_pane_in_focused_group(cur, &allowed)
                    } else {
                        self.pane_state.next_pane_in_focused_group(cur, &allowed)
                    };
                    if let Some(pid) = target {
                        requests.activate_pane = Some(pid);
                    }
                }
            }
            _ => {
                // Worked out only when a numbered key is pressed: it filters
                // every pane the way the session list does.
                if let Some(i) = action.tab_index() {
                    if let Some(&pane_id) = self.numbered_tab_targets().get(i) {
                        requests.activate_pane = Some(pane_id);
                    }
                }
            }
        }
    }

    /// Tab and split chords from an editor, which otherwise keeps every key
    /// for typing; the terminals' key handling runs the same ones. Not while
    /// a rename field, a filter box or a menu has the keyboard: the keys are
    /// theirs then.
    pub(super) fn run_editor_layout_keys(
        &mut self,
        ctx: &egui::Context,
        active_is_editor: bool,
        modal_open: bool,
        requests: &mut LayoutRequests,
    ) {
        let text_box_keys_apply = !modal_open && self.text_box_layout_keys_apply(ctx);
        if active_is_editor && text_box_keys_apply {
            while let Some(action) = ctx.input_mut(|i| {
                self.shortcut_registry
                    .consume_where(i, AppAction::arranges_layout)
            }) {
                self.apply_layout_shortcut(action, requests);
            }
        }
        // Ctrl+Tab held back from a text box (`raw_input_hook`, or
        // `hold_extra_window_keys` in an extra window).
        if (active_is_editor || self.notes_has_focus(ctx)) && text_box_keys_apply {
            self.run_held_layout_keys(requests);
        }
    }

    /// Layout chords `raw_input_hook` kept away from a focused text box
    /// (Ctrl+Tab), run like the editor's other layout shortcuts.
    pub(super) fn run_held_layout_keys(&mut self, requests: &mut LayoutRequests) {
        for event in self.terminal.held_keys.take() {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if let Some(action) = self
                .shortcut_registry
                .match_event(&key, &modifiers)
                .filter(|action| action.arranges_layout())
            {
                self.apply_layout_shortcut(action, requests);
            }
        }
    }

    /// The notes box in the right panel; one id per window.
    pub(super) fn notes_text_id(&self) -> egui::Id {
        notes_text_id(self.current_window_id.as_ref())
    }

    /// The right panel's notes have the keyboard: their text box, or their
    /// preview (`notes_preview_id`).
    pub(super) fn notes_has_focus(&self, ctx: &egui::Context) -> bool {
        self.keyboard_focus(ctx)
            .is_some_and(|id| self.notes_ids().contains(&id))
    }

    /// A text box has the keyboard (a file or note editor, the notes, a
    /// rename or search field): the chords it acts on itself are its own.
    pub(super) fn text_box_has_keyboard(&self, ctx: &egui::Context) -> bool {
        super::key_capture::text_box_focused(ctx, self.keyboard_focus(ctx))
    }

    /// What has the keyboard while the right panel's notes do.
    fn notes_ids(&self) -> [egui::Id; 2] {
        [self.notes_text_id(), self.notes_preview_id()]
    }

    /// The widget with the keyboard as the user sees it: while focus is
    /// parked for a held Ctrl+Tab (`hold_extra_window_keys`), the one it
    /// was taken from.
    pub(super) fn keyboard_focus(&self, ctx: &egui::Context) -> Option<egui::Id> {
        seen_focus(self.parked_focus, ctx.memory(|m| m.focused()))
    }

    /// End of a window's frame: notes what has the keyboard, if not the
    /// terminal. egui takes it from a box at the start of the frame Escape is
    /// pressed in, or as Enter ends the box, when the terminal's keys are yet
    /// to be read.
    ///
    /// A widget not drawn this frame (a find bar just closed, the terminal
    /// switched away from) doesn't count: it takes no more keys, and egui
    /// forgets it right after this.
    pub(super) fn remember_keyboard(&mut self, ctx: &egui::Context) {
        // A minimized window draws none of its dialogs; they are still open.
        if !ctx.input(|i| super::window_state::is_minimized(i.viewport())) {
            let at = (self.pane_state.active_pane_id, self.times_tab_asked_for);
            let of_tab = [self.active_term_ui_id, super::ui::active_text_box_id(ctx)];
            crate::ui_kit::give_keyboard_back(ctx, egui::Id::unique(at), &of_tab);
        }
        let focused = ctx.memory(|m| m.focused());
        let left_behind =
            super::ui::tab_keyboard::is_left_behind(ctx, self.pane_state.tab_in_front());
        self.widget_with_keyboard = focused
            // The editor whose tab was left in this frame: what is typed next
            // is not for it.
            .filter(|_| !left_behind)
            .filter(|_| super::key_capture::other_widget_focused(focused, self.active_term_ui_id))
            .filter(|id| ctx.viewport(|v| v.this_pass.used_ids.contains_key(id)));
        super::ui::focus_ring::show_focus_ring(ctx, self.active_term_ui_id);
        super::settling_frame::draw_again_after_change(ctx);
    }

    /// The active pane is a file or note editor, which keeps every key for
    /// typing unless a layout shortcut claims it.
    pub(super) fn active_pane_is_text_editor(&self) -> bool {
        self.pane_state
            .active_pane_id
            .and_then(|pid| self.pane_state.panes.iter().find(|p| p.id == pid))
            .is_some_and(|p| {
                matches!(
                    p.content,
                    PaneContent::FileEditor(_) | PaneContent::NoteEditor(_)
                )
            })
    }

    /// Layout keys pressed while an editor or the notes box is in use apply
    /// only when the keyboard is in that text box (or nowhere) and no menu
    /// or popup is open.
    pub(super) fn text_box_layout_keys_apply(&self, ctx: &egui::Context) -> bool {
        !super::floating_layer_open(ctx)
            && text_box_keys_reach_layout(
                self.keyboard_focus(ctx),
                super::ui::active_text_box_id(ctx),
                &self.notes_ids(),
            )
    }

    /// Extra windows: eframe calls `raw_input_hook` only for the main window,
    /// so an extra window's frame starts with an empty held-key list and
    /// holds its own Ctrl+Tab back from a text box here, before any panel
    /// draws.
    ///
    /// By then egui (0.28) has already read the Tab as "move the keyboard to
    /// the next widget" (`Focus::begin_frame`), and the notes box, which has
    /// no `lock_focus`, would hand it on as it draws — as would the first
    /// widget drawn when nothing had it. So for this frame the keyboard is
    /// parked on an id no widget uses, and `restore_parked_focus` gives it
    /// back afterwards.
    pub(super) fn hold_extra_window_keys(&mut self, ctx: &egui::Context) {
        self.parked_focus = None;
        if self.current_window_id.is_none() {
            return;
        }
        self.terminal.held_keys.clear();
        if self.active_pane_is_text_editor() || self.notes_has_focus(ctx) {
            let mut held = std::mem::take(&mut self.terminal.held_keys);
            ctx.input_mut(|i| held.take_from(&mut i.events, input::is_ctrl_tab));
            if !held.is_empty() {
                self.parked_focus = Some(ctx.memory(|m| m.focused()));
                ctx.memory_mut(|m| m.request_focus(parked_focus_id()));
            }
            self.terminal.held_keys = held;
        }
    }

    /// End of an extra window's frame: give the keyboard back to the widget
    /// `hold_extra_window_keys` parked it away from, unless something took
    /// it meanwhile.
    pub(super) fn restore_parked_focus(&mut self, ctx: &egui::Context) {
        let Some(parked_from) = self.parked_focus.take() else {
            return;
        };
        let now = ctx.memory(|m| m.focused());
        ctx.memory_mut(|m| match focus_after_park(parked_from, now) {
            Some(FocusAfterPark::Give(id)) => m.request_focus(id),
            Some(FocusAfterPark::Clear) => m.surrender_focus(parked_focus_id()),
            None => {}
        });
    }
}

/// Where the keyboard is parked during a frame that held a Ctrl+Tab.
const PARKED_FOCUS_SLOT: &str = "ctrl_tab_parked_focus";

fn parked_focus_id() -> egui::Id {
    egui::Id::unique(PARKED_FOCUS_SLOT)
}

/// The focus the user sees: `parked` (the focus before parking) while the
/// keyboard is parked, else `focused`.
fn seen_focus(parked: Option<Option<egui::Id>>, focused: Option<egui::Id>) -> Option<egui::Id> {
    parked.unwrap_or(focused)
}

/// What to do with the keyboard at the end of a parked frame.
#[derive(Debug, PartialEq, Eq)]
enum FocusAfterPark {
    /// Give it back to this widget.
    Give(egui::Id),
    /// Nothing had it before: leave nothing with it.
    Clear,
}

/// `None` when something took the keyboard during the frame: that stays.
fn focus_after_park(
    parked_from: Option<egui::Id>,
    now: Option<egui::Id>,
) -> Option<FocusAfterPark> {
    if now != Some(parked_focus_id()) {
        return None;
    }
    Some(parked_from.map_or(FocusAfterPark::Clear, FocusAfterPark::Give))
}

/// Whether a layout key pressed while a file editor or the notes box is in
/// use belongs to the layout: only when the keyboard is in the active pane's
/// own text box, the right panel's notes (`notes`: text box, preview), or
/// nowhere. Never while a rename field, a filter box or any other input has
/// it.
fn text_box_keys_reach_layout(
    focused: Option<egui::Id>,
    active_text_box: Option<egui::Id>,
    notes: &[egui::Id],
) -> bool {
    match focused {
        None => true,
        Some(id) => Some(id) == active_text_box || notes.contains(&id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> egui::Id {
        egui::Id::unique(name)
    }

    /// The right panel's notes: text box and preview.
    fn notes() -> [egui::Id; 2] {
        [id("notes"), id("notes_preview")]
    }

    #[test]
    fn a_frames_keys_win_over_what_was_asked_before_it() {
        let earlier = || LayoutRequests {
            split: Some(SplitDir::Horizontal),
            unsplit: Some(Unsplit::All),
            close_pane: true,
            activate_pane: Some(1),
        };
        let kept = LayoutRequests::default().over(earlier());
        assert_eq!(kept.split, Some(SplitDir::Horizontal));
        assert_eq!(kept.unsplit, Some(Unsplit::All));
        assert!(kept.close_pane);
        assert_eq!(kept.activate_pane, Some(1));

        let keys = LayoutRequests {
            split: Some(SplitDir::Vertical),
            unsplit: Some(Unsplit::Split(4)),
            close_pane: false,
            activate_pane: Some(2),
        };
        let won = keys.over(earlier());
        assert_eq!(won.split, Some(SplitDir::Vertical));
        assert_eq!(won.unsplit, Some(Unsplit::Split(4)));
        assert!(won.close_pane, "a close asked for is never taken back");
        assert_eq!(won.activate_pane, Some(2));
    }

    #[test]
    fn parked_focus_is_seen_as_where_it_was() {
        assert_eq!(
            seen_focus(Some(Some(id("notes"))), Some(parked_focus_id())),
            Some(id("notes"))
        );
        assert_eq!(seen_focus(Some(None), Some(parked_focus_id())), None);
    }

    #[test]
    fn unparked_focus_is_seen_as_it_is() {
        assert_eq!(seen_focus(None, Some(id("filter"))), Some(id("filter")));
        assert_eq!(seen_focus(None, None), None);
    }

    #[test]
    fn parked_focus_goes_back_where_it_was() {
        assert_eq!(
            focus_after_park(Some(id("notes")), Some(parked_focus_id())),
            Some(FocusAfterPark::Give(id("notes")))
        );
        assert_eq!(
            focus_after_park(None, Some(parked_focus_id())),
            Some(FocusAfterPark::Clear)
        );
    }

    #[test]
    fn focus_taken_during_a_parked_frame_is_kept() {
        assert_eq!(
            focus_after_park(Some(id("notes")), Some(id("editor"))),
            None
        );
        assert_eq!(focus_after_park(Some(id("notes")), None), None);
    }

    #[test]
    fn layout_keys_reach_layout_when_nothing_has_the_keyboard() {
        assert!(text_box_keys_reach_layout(
            None,
            Some(id("editor")),
            &notes()
        ));
    }

    #[test]
    fn layout_keys_reach_layout_from_the_active_text_box() {
        assert!(text_box_keys_reach_layout(
            Some(id("editor")),
            Some(id("editor")),
            &notes()
        ));
    }

    #[test]
    fn layout_keys_reach_layout_from_the_notes_box_or_preview() {
        for focused in notes() {
            assert!(text_box_keys_reach_layout(
                Some(focused),
                Some(id("editor")),
                &notes()
            ));
        }
    }

    #[test]
    fn layout_keys_stay_in_a_rename_or_filter_field() {
        assert!(!text_box_keys_reach_layout(
            Some(id("rename")),
            Some(id("editor")),
            &notes()
        ));
        assert!(!text_box_keys_reach_layout(
            Some(id("rename")),
            None,
            &notes()
        ));
    }
}
