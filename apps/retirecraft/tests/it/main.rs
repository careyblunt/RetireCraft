//! The integration tests of the desktop app: one binary (AGENTS.md rule 30).

mod accessibility;
mod close;
mod formats;
mod i18n_scan;
mod language;
mod launch;
mod script;
mod settings;
mod shell;
mod theme;

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a test waits for a run off the window's thread: far longer than any run here takes, so on a loaded machine
/// only a run that never lands fails the wait. A count of frames is no bound: how long a frame takes depends on the load.
const RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// Calls `step` until it returns `true`, with a short sleep between calls, for at most `timeout` of wall-clock time.
/// Returns whether it did. `step` draws a frame, if the test needs one, and then checks.
fn wait_until(timeout: Duration, mut step: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if step() {
            return true;
        }
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The number format is one setting of the shared catalogues, so a test that sets a region, or builds an `App` (which
/// does), holds this while it runs and reads what it set.
fn region_guard() -> MutexGuard<'static, ()> {
    static REGION: Mutex<()> = Mutex::new(());
    REGION.lock().unwrap_or_else(PoisonError::into_inner)
}
