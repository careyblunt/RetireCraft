//! The integration tests of the screens: one binary (AGENTS.md rule 30).

mod accounts;
mod cash_flow;
mod figures;
mod home_debts;
mod income;
mod overview;
// The tester build's limit: a build with `all-packs` offers every pack.
#[cfg(not(feature = "all-packs"))]
mod packs;
mod projection;
mod scenarios;
mod sentences;
mod settings;
mod shell;
mod spending;
mod timeline;
mod uk;
mod uncertainty;
mod withdrawals;

use std::time::{Duration, Instant};

/// How long a test waits for a run off the window's thread: far longer than any run here takes, so on a loaded machine
/// only a run that never lands fails the wait. A count of frames is no bound: how long a frame takes depends on the load.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(60);

/// Few Monte Carlo paths, for a test that waits on a projection or an Uncertainty run but tests nothing that needs the
/// default count: a run at the default size is slow on a loaded machine and slows every test running beside it.
pub const QUICK_PATHS: u32 = 40;

/// Calls `step` until it returns `true`, with a short sleep between calls, for at most `timeout` of wall-clock time.
/// Returns whether it did. `step` draws a frame, if the test needs one, and then checks.
pub fn wait_until(timeout: Duration, mut step: impl FnMut() -> bool) -> bool {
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
