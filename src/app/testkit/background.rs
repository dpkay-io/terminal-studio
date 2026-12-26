//! What the app hears from the outside world that a scenario can't have: a
//! newer version on GitHub, the system's load and the macOS menu bar. The
//! scenario says it, and the app takes it as it takes the real thing: on a
//! thread of its own, which has to ask for a frame.
//!
//! The other way round, what the app would have asked of the network or done
//! to its own process is written down with the desktop's requests.

use super::fake_desktop::FakeDesktop;
use super::harness::Harness;
use crate::sys_monitor::SystemStats;
use crate::updater::UpdateStatus;

/// Writes down that the updater was asked to do `what`, in place of doing it.
pub(crate) fn updater_asked(what: &str) {
    let desktop: &dyn std::any::Any = crate::desktop::desktop();
    if let Some(desktop) = desktop.downcast_ref::<FakeDesktop>() {
        desktop.note(format!("updater: {what}"));
    }
}

impl Harness {
    /// The updater reports `status`.
    pub fn update_status(&mut self, status: UpdateStatus) {
        self.rest();
        let ctx = self.ctx().clone();
        let app = self.app.as_ref().expect("the app has quit");
        let checker = app.workers.update_checker.as_ref();
        checker.expect("an update checker").pretend(ctx, status);
        self.look_again();
    }

    /// The system monitor reads `stats`.
    pub fn system_stats(&mut self, stats: SystemStats) {
        self.rest();
        let ctx = self.ctx().clone();
        let app = self.app.as_ref().expect("the app has quit");
        let monitor = app.workers.sys_monitor.as_ref();
        monitor.expect("the system monitor").pretend(ctx, stats);
        self.look_again();
    }

    /// Picks the item of the macOS menu bar that does `action`, which the
    /// system then tells the app as it does a click.
    #[cfg(target_os = "macos")]
    pub fn menu_bar(&mut self, action: crate::shortcuts::AppAction) {
        self.rest();
        let ctx = self.ctx().clone();
        crate::util::spawn_tracked(move || crate::app::macos_menu::choose(action, &ctx));
        self.look_again();
    }
}
