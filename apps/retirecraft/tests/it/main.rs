//! The integration tests of the desktop app: one binary (AGENTS.md rule 30).

mod i18n_scan;
mod language;
mod launch;
mod settings;
mod shell;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// The number format is one setting of the shared catalogues, so a test that sets a region, or builds an `App` (which
/// does), holds this while it runs and reads what it set.
fn region_guard() -> MutexGuard<'static, ()> {
    static REGION: Mutex<()> = Mutex::new(());
    REGION.lock().unwrap_or_else(PoisonError::into_inner)
}
