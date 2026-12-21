//! The packs the window offers (#164, #553). The window offers every pack `retirecraft-ops` has: the UK and US packs,
//! and the flat test pack where it is built in. Start lists the samples of an offered pack, and the window refuses,
//! with a message, to open a household of a pack that is not offered. The CLI and the MCP server are not limited.
//!
//! The list is code, not a setting and not a build feature, so a tester cannot change it. Pack ids are compared as
//! `retirecraft-ops` reports them, on a sample or a household (R1).

use std::cell::RefCell;

/// The packs the window offers.
const OFFERED_PACKS: &[&str] = &["uk", "us", "flat"];

thread_local! {
    /// A narrower list set by [`offering`], for the tests of the refusal that no pack takes in a build offering all.
    static NARROWED: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Whether the window offers the pack with id `id`: its samples on Start, and its households to open.
pub fn offered(id: &str) -> bool {
    let narrowed = NARROWED.with(|list| list.borrow().as_ref().map(|list| list.iter().any(|p| p == id)));
    narrowed.unwrap_or_else(|| OFFERED_PACKS.contains(&id))
}

/// Runs `body` on this thread with the window offering only `packs`, so the refusal of a pack that is not offered can
/// be tested. The list is put back when `body` returns, or unwinds. For tests only: no build calls it.
#[doc(hidden)]
pub fn offering<R>(packs: &[&str], body: impl FnOnce() -> R) -> R {
    struct Restore(Option<Vec<String>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            NARROWED.with(|list| *list.borrow_mut() = self.0.take());
        }
    }
    let before = NARROWED.with(|list| list.borrow_mut().replace(packs.iter().map(|p| (*p).to_owned()).collect()));
    let _restore = Restore(before);
    body()
}
