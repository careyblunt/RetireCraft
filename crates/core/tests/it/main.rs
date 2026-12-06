//! Integration tests for `retirecraft-core` (AGENTS.md rule 30: one binary per crate).

#[cfg(test)]
mod assumptions;
mod debt_property;
#[cfg(test)]
mod figures;
mod historical;
mod household;
// `cfg(test)` is what lets clippy treat the helpers' `expect` as test code (clippy.toml), as in `returns.rs`.
#[cfg(test)]
mod mc_support;
mod monte_carlo;
mod neutrality;
mod pipeline;
mod returns;
mod round_trip;
mod solve;
mod spending;
mod time_grid;
mod timeline;
