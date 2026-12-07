// Type shape ported from `crates/engine/src/model/account.rs` and `model/household.rs` in
// eelozano/retirement at 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique
// Lozano. MIT licence. Changes: the account kind becomes a pack-namespaced `KindId` with a
// neutral `Role` and `PackData`; plan types, the statutory-maximum rule and the employer match's
// destination go to the pack that needs them; `fee` is added (§7.7).
//
//! Accounts and the contributions a scenario makes to them (docs/07 §5.2, §5.3). Issue #26 owns
//! this file.

use serde::{Deserialize, Serialize};

use crate::model::ids::{AccountId, ContributionId, KindId, PersonId};
use crate::model::stream::{GrowthRule, StreamBoundary};
use crate::pack_data::PackData;
use crate::time::YearMonth;

/// How the core reasons about an account without knowing its kind (§5.2). It drives the default
/// drawdown order, whether the account has a cost basis, and whether growth is taxed while the
/// money stays in it. The pack derives it from the kind.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(deny_unknown_fields)]
pub enum Role {
    /// A pension or retirement account funded before tax.
    PreTaxPension,
    /// A wrapper whose growth and withdrawals are free of tax.
    TaxFreeWrapper,
    /// An ordinary investment account with a cost basis.
    Taxable,
    /// Cash.
    Cash,
    /// A wrapper for health costs.
    HealthWrapper,
    /// Anything else.
    Other,
}

/// The risk tier an account's money is invested at, or a fixed rate (§5.2, ported).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum AllocationRef {
    /// The most aggressive tier.
    VeryAggressive,
    /// The aggressive tier.
    Aggressive,
    /// The moderate tier.
    Moderate,
    /// The conservative tier.
    Conservative,
    /// The most conservative tier.
    VeryConservative,
    /// A fixed yearly rate, as a fraction, with no volatility.
    FixedRate(f64),
}

/// Where an observation came from (§5.2). Always `Manual` at 1.0; kept for a later importer (§10).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum ObservationSource {
    /// Typed by the user.
    #[default]
    Manual,
}

/// An account's balance on a date (§5.2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    /// The month the balance describes.
    pub as_of: YearMonth,
    /// The balance.
    pub balance: f64,
    /// The cost basis, for an account whose role has one.
    pub cost_basis: Option<f64>,
    /// Where it came from.
    pub source: ObservationSource,
}

/// An account: a fact (§5.2). Every account has one owner; a joint account is two accounts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Account {
    /// Its id.
    pub id: AccountId,
    /// Its one owner.
    pub owner: PersonId,
    /// Its name.
    pub name: String,
    /// The pack-namespaced kind.
    pub kind: KindId,
    /// Derived from the kind by the pack; stored for readability.
    pub role: Role,
    /// The yearly charge as a fraction of the balance (§7.7).
    pub fee: f64,
    /// How its money is invested.
    pub allocation: AllocationRef,
    /// Balances over time; the latest at or before the plan start is used.
    pub observations: Vec<Observation>,
    /// Kind-specific facts, validated by the pack (§5.6).
    pub pack: PackData,
}

/// A yearly rise in a contribution's percentage (ported).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StepUp {
    /// Percentage points added each year.
    pub points_per_year: f64,
    /// The percentage it stops at.
    pub cap: f64,
}

/// How a recurring contribution's amount is worked out (§5.3, ported).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ContributionRule {
    /// A share of the owner's earnings streams.
    PercentOfEarnings {
        /// The share, as a fraction.
        percent: f64,
        /// An optional yearly rise.
        step_up: Option<StepUp>,
    },
    /// A yearly amount.
    FlatAmount {
        /// The amount, in plan-start money.
        amount: f64,
        /// How it grows.
        growth: GrowthRule,
    },
    /// The most the pack's law lets the member pay into this account (#69). The core asks the pack
    /// for it (`Rules::contribution_maximum`) and adds it to the member's amount before the
    /// employer match, so events and the match apply as to any other rule; `contribute` then
    /// applies the pack's limits and relief as usual. A pack with no maximum for the account gives
    /// a warning, and the rule contributes nothing.
    PackMaximum,
}

/// A recurring contribution the scenario makes to an account (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Contribution {
    /// Its id.
    pub id: ContributionId,
    /// Its name.
    pub name: String,
    /// How the amount is worked out.
    pub rule: ContributionRule,
    /// When it starts.
    pub start: StreamBoundary,
    /// When it ends.
    pub end: StreamBoundary,
}

/// A single contribution on a date (§5.3, ported).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OneTimeContribution {
    /// Its id.
    pub id: ContributionId,
    /// Its name.
    pub name: String,
    /// The amount, in plan-start money.
    pub amount: f64,
    /// How the amount grows to its date.
    pub growth: GrowthRule,
    /// When it is paid.
    pub date: StreamBoundary,
}

/// One tier of an employer's matching (ported).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MatchTier {
    /// The slice of earnings the employee pays in, as a fraction.
    pub employee_percent: f64,
    /// The share of that slice the employer matches, as a fraction.
    pub match_percent: f64,
}

/// What an employer pays in (§5.3). The pack applies limits and relief to it (`contribute`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EmployerRule {
    /// A share of earnings paid whatever the employee pays, as a fraction.
    pub fixed_percent: f64,
    /// Matching tiers.
    pub tiers: Vec<MatchTier>,
}

/// The decisions a scenario makes about one account (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct AccountPolicy {
    /// Recurring contributions.
    pub contributions: Vec<Contribution>,
    /// One-time contributions.
    pub one_time: Vec<OneTimeContribution>,
    /// The employer's share, if any.
    pub employer: Option<EmployerRule>,
    /// Pack-specific decisions about the account (§5.6).
    pub pack: PackData,
}

impl AllocationRef {
    /// The risk tier the allocation is invested at; `None` for a fixed rate, which needs no assumption.
    pub fn tier(self) -> Option<crate::model::assumptions::Tier> {
        use crate::model::assumptions::Tier;
        match self {
            AllocationRef::VeryAggressive => Some(Tier::VeryAggressive),
            AllocationRef::Aggressive => Some(Tier::Aggressive),
            AllocationRef::Moderate => Some(Tier::Moderate),
            AllocationRef::Conservative => Some(Tier::Conservative),
            AllocationRef::VeryConservative => Some(Tier::VeryConservative),
            AllocationRef::FixedRate(_) => None,
        }
    }
}
