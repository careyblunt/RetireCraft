//! Spending rules (guardrails) and sustainable spending (docs/07 §7.9, §7.10). Issue #33 owns this
//! file and adds the rule's application and the sustainable-spending search.

use serde::{Deserialize, Serialize};

use crate::model::stream::StreamBoundary;

/// What a guardrail measures (§7.9). Both start at the reference point: the first retirement, or
/// the plan start if everyone has already retired.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub enum GuardrailMeasure {
    /// The portfolio at the period's start over the same period's portfolio in the deterministic
    /// projection.
    #[default]
    PlannedPath,
    /// The period's planned withdrawal over the portfolio at its start, as a multiple of the same
    /// ratio at the reference point.
    WithdrawalRate {
        /// A boundary after which the rule stops applying.
        until: Option<StreamBoundary>,
    },
}

/// How cut spending returns (§7.9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub enum Restore {
    /// At once.
    #[default]
    AtOnce,
    /// In steps of this share of the cut each period.
    InSteps(f64),
}

/// A scenario's spending rule (§7.9). Essential expenses are never cut.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub enum SpendingRule {
    /// No rule.
    #[default]
    None,
    /// Cut discretionary spending while the measure is past `trigger`, until it passes `release`.
    Guardrail {
        /// What it measures.
        measure: GuardrailMeasure,
        /// The value past which spending is cut.
        trigger: f64,
        /// The value past which it is restored.
        release: f64,
        /// The cut, as a fraction of discretionary spending.
        cut: f64,
        /// How it is restored.
        restore: Restore,
    },
}
