// Ported from `crates/engine/src/sim/survivor.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! What happens at a death (docs/07 §7.2): survivor continuation of streams and the expense
//! step-down stay in the core; what happens to the deceased's accounts is the pack's `on_death`
//! (§6.1, C5). Issue #32 owns this file.
