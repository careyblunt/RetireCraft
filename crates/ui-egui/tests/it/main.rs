//! The integration tests of the screens: one binary (AGENTS.md rule 30).

mod accounts;
mod cash_flow;
mod home_debts;
mod income;
mod overview;
// The tester build's limit: a build with `all-packs` offers every pack.
#[cfg(not(feature = "all-packs"))]
mod packs;
mod projection;
mod shell;
mod timeline;
mod uk;
mod uncertainty;
