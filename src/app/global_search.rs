//! The search in all sessions: opening and closing it. Its box and results
//! are drawn by the session list, the search runs on `search_worker`.

use super::App;

impl App {
    pub(super) fn toggle_global_search(&mut self) {
        if self.show_global_search {
            self.close_global_search();
            return;
        }
        self.show_global_search = true;
        // Its box takes the keyboard as it is drawn: what is typed next must
        // not go to the shell.
        self.global_search_takes_keyboard = true;
        self.show_left_panel = true;
        self.session_search_active = false;
        self.session_search_query.clear();
    }

    pub(super) fn close_global_search(&mut self) {
        self.show_global_search = false;
        self.global_search_takes_keyboard = false;
        self.global_search_query.clear();
        self.global_search_debouncer.reset();
        self.global_search_selected = 0;
        self.workers.search_worker.cancel();
    }
}
