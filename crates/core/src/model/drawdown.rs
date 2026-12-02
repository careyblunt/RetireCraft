// Type shape ported from `crates/engine/src/model/drawdown.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the penalty-free phase start becomes `AccessOpens`; the income target becomes the
// pack's `FillTarget`; a stack names a pack kind.
//
//! Which accounts pay for a shortfall, and in what order (docs/07 §7.4). Issue #26 owns this file;
//! the waterfall itself is `drawdown::phased` (#31).

use serde::{Deserialize, Serialize};

use crate::model::ids::{AccountId, KindId, PersonId, PhaseId, TargetId};
use crate::model::stream::StreamBoundary;

/// The scenario's drawdown policy (§7.4).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum DrawdownPolicy {
    /// In proportion to balances, in the role order (ported default).
    #[default]
    Proportional,
    /// A list of phases, each with its own order.
    Phased(Vec<DrawdownPhase>),
}

/// One phase of a phased policy (§7.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DrawdownPhase {
    /// Its id.
    pub id: PhaseId,
    /// Its name.
    pub name: String,
    /// When it starts; it runs until the next phase starts.
    pub start: PhaseStart,
    /// How it draws.
    pub rule: PhaseRule,
    /// The order it draws in.
    pub stack: Vec<StackEntry>,
}

/// How a phase draws (§7.4).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum PhaseRule {
    /// Down the stack until the period's need is met.
    #[default]
    Stack,
    /// Pension income until a pack target is reached (`Rules::target_room`).
    FillTarget {
        /// The pack's target.
        target: TargetId,
        /// Whose target; `None` for one that belongs to the household.
        person: Option<PersonId>,
    },
}

/// When a phase starts (§7.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum PhaseStart {
    /// At a boundary.
    Boundary(StreamBoundary),
    /// When the pack's `access` rule first opens accounts of this kind.
    AccessOpens(KindId),
}

/// One entry in a phase's order (ported).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StackEntry {
    /// Where the money comes from.
    pub source: StackSource,
    /// A balance the phase leaves in the source.
    pub floor: f64,
}

/// The account or kind a stack entry draws from (§7.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum StackSource {
    /// One account.
    Account(AccountId),
    /// Every account of a pack kind.
    Kind(KindId),
}
