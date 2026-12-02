//! Moves, annuity purchases and conversions: dated decisions on a scenario (docs/07 §7.7, §7.8,
//! §7.11). Seam-owned; the pipeline (#32) runs them.

use serde::{Deserialize, Serialize};

use crate::model::ids::{AccountId, PersonId, RegionId, TargetId};
use crate::model::stream::{GrowthRule, StreamBoundary};

/// A dated change of region (§7.7). The region in force at the end of a period applies to the
/// whole period.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RegionMove {
    /// When the move happens.
    pub from: StreamBoundary,
    /// The pack region moved to.
    pub region: RegionId,
}

/// How much of an account buys an annuity (§7.11).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum AnnuityAmount {
    /// A share of the balance, 0 to 1.
    Share(f64),
    /// A fixed amount.
    Fixed(f64),
}

/// How an annuity's income rises (§7.11).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Escalation {
    /// Flat.
    Level,
    /// A fixed yearly rate.
    Fixed(f64),
    /// With prices.
    Inflation,
}

/// An annuity purchase (§7.11).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AnnuityEvent {
    /// The account the money comes from: a kind in `Rules::annuity_sources`.
    pub from: AccountId,
    /// When it is bought.
    pub when: StreamBoundary,
    /// How much is used.
    pub amount: AnnuityAmount,
    /// Take any tax-free share first, as the pack allows.
    pub tax_free_first: bool,
    /// Yearly income per unit of premium, from a quote.
    pub rate: f64,
    /// How the income rises.
    pub escalation: Escalation,
    /// The person and share that continue after the owner's death.
    pub survivor: Option<(PersonId, f64)>,
    /// Years the income is paid even if the owner dies first.
    pub guarantee_years: Option<u8>,
}

/// How much a conversion moves each period (§7.8).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ConversionRule {
    /// Until taxable income reaches a pack target (`Rules::target_room`).
    FillTarget {
        /// The pack's target.
        target: TargetId,
        /// Whose target; `None` for the household's.
        person: Option<PersonId>,
    },
    /// A yearly amount.
    Fixed {
        /// The amount, in plan-start money.
        amount: f64,
        /// How it grows.
        growth: GrowthRule,
    },
    /// A total spread evenly over a number of years.
    Spread {
        /// The total.
        total: f64,
        /// The years.
        years: u32,
    },
}

/// A yearly policy for moving money between wrappers, with tax paid on the move (§7.8). The pack
/// lists the allowed pairs (`Rules::conversions`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ConversionPolicy {
    /// The account the money leaves.
    pub from: AccountId,
    /// The account it enters.
    pub to: AccountId,
    /// How much moves.
    pub rule: ConversionRule,
    /// When it starts.
    pub start: StreamBoundary,
    /// When it ends, inclusive: it runs in every period from the one holding `start` to the one
    /// holding `end`.
    pub end: StreamBoundary,
    /// An account the tax on the move is paid from; `None` for the drawdown order.
    pub pay_tax_from: Option<AccountId>,
}
