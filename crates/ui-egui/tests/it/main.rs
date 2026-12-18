//! The integration tests of the screens: one binary (AGENTS.md rule 30).

mod account_task;
mod accounts;
mod balance_task;
mod cash_flow;
mod chart_parts;
mod chart_view;
mod choices;
mod contributions_task;
mod create;
mod debt_task;
mod empty;
mod event_task;
mod event_tiles;
mod events;
mod events_hub;
mod expense_task;
mod expenses_by;
mod expenses_hub;
mod figures;
mod home_debts;
mod household;
mod hub;
mod income;
mod income_by_year;
mod manage;
mod net_worth;
mod outline;
mod override_task;
mod overview;
mod pension_incomes;
// The tester build's limit: a build with `all-packs` offers every pack.
#[cfg(not(feature = "all-packs"))]
mod packs;
mod projection;
mod property_task;
mod recorded;
mod rule_hub;
mod rule_task;
mod scenarios;
mod search_task;
mod sentences;
mod settings;
mod shell;
mod spending;
mod start;
mod task;
mod timeline;
mod uk;
mod uncertainty;
mod value_task;
mod withdrawals;

use craft::i18n::Region;
use retirecraft_ui::i18n::{region, set_region};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// A region a test writes numbers for, held for the test's length. The number format is one setting of the shared
/// catalogues, so a test that sets a region holds the one lock while it runs, and the region it found is put back when
/// the guard is dropped.
pub struct RegionGuard {
    before: Region,
    _held: MutexGuard<'static, ()>,
}

impl RegionGuard {
    /// Takes the lock and writes numbers for the region `tag` until the guard is dropped.
    pub fn set(tag: &str) -> RegionGuard {
        static REGION: Mutex<()> = Mutex::new(());
        let held = REGION.lock().unwrap_or_else(PoisonError::into_inner);
        let before = region();
        set_region(&Region::from_setting(tag));
        RegionGuard { before, _held: held }
    }
}

impl Drop for RegionGuard {
    fn drop(&mut self) {
        set_region(&self.before);
    }
}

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
