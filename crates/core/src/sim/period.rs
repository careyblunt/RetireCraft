// Ported from `crates/engine/src/sim/period.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
//
//! One period of the pipeline, steps 1–11 of docs/07 §7.1, with every account-kind match replaced
//! by a pack hook. Issue #32 owns this file.
