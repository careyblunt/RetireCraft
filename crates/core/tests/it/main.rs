//! Integration tests for `retirecraft-core` (AGENTS.md rule 30: one binary per crate).

mod debt_property;
mod historical;
mod household;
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
