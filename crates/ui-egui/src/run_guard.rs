//! The owner's hold on a run going on a thread of its own: what a screen keeps of a run's `RunControl`, which asks the
//! run to stop when it is dropped. A screen, or the shell model that keeps its run, that goes away while its run is
//! still going so leaves no thread working for nobody (§7.5 `RunControl`).
//!
//! The hold only asks: it sets the run's cancel flag and does not wait for the thread, so dropping it never blocks the
//! window. It cannot be cloned, so the one owner of a run is the one that stops it; the run's thread holds a plain
//! share ([`CancelOnDrop::share`]), whose drop asks nothing. A run handed on, as the shell's cache keeps one across
//! screens, is moved, not dropped, so it goes on.

use retirecraft_ops::project::RunControl;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::Ordering;

/// What a run's thread watches to know it should stop.
pub(crate) trait Cancel {
    /// Asks the run to stop, without waiting for it.
    fn cancel(&self);
}

impl Cancel for RunControl {
    fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// The owner's hold on a run's control, which cancels the run when dropped.
pub(crate) struct CancelOnDrop<C: Cancel>(Arc<C>);

impl<C: Cancel> CancelOnDrop<C> {
    /// The hold on `control`, for a run about to start.
    pub(crate) fn new(control: C) -> Self {
        CancelOnDrop(Arc::new(control))
    }

    /// A share of the control for the run's thread, which watches it and counts its progress there.
    pub(crate) fn share(&self) -> Arc<C> {
        Arc::clone(&self.0)
    }
}

impl<C: Cancel> Deref for CancelOnDrop<C> {
    type Target = C;

    fn deref(&self) -> &C {
        &self.0
    }
}

impl<C: Cancel> Drop for CancelOnDrop<C> {
    fn drop(&mut self) {
        // A run that has already finished is not hurt by being asked to stop.
        self.0.cancel();
    }
}
