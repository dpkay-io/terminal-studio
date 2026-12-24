//! Work the app hands to a thread it does not keep track of: a file picker,
//! the sorting of dropped files, saving a closed session. The app says so
//! itself (`crate::util::tracked`), so a scenario can wait for it.

use std::sync::atomic::{AtomicUsize, Ordering};

static UNDER_WAY: AtomicUsize = AtomicUsize::new(0);

/// One piece of work, from before its thread starts until this is dropped.
pub(crate) struct UnderWay(());

pub(crate) fn under_way() -> UnderWay {
    UNDER_WAY.fetch_add(1, Ordering::AcqRel);
    UnderWay(())
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        UNDER_WAY.fetch_sub(1, Ordering::AcqRel);
    }
}

/// How many pieces of work are not done yet.
pub(crate) fn count() -> usize {
    UNDER_WAY.load(Ordering::Acquire)
}
