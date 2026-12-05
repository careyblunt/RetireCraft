// Type shape ported from `crates/engine/src/sim/projection.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: tax lines, margins, fees, shortfall, the pack's state view, property, liabilities,
// active events, conversions and spending cuts are added; warnings carry codes (§7.6).
//
//! What a run produces (docs/07 §7.3). Issue #32 owns this file.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::Serialize;

use crate::income::{Margin, TaxLine};
use crate::issue::Warning;
use crate::juris::StateLine;
use crate::model::ids::{AccountId, ContributionId, EventId, LiabilityId, PersonId, PhaseId, PropertyId, StreamId};
use crate::model::stream::StreamDirection;
use crate::time::YearMonth;

/// One period of a projection (§7.3). Amounts are nominal; `deflator` turns them into plan-start
/// money.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PeriodSnapshot {
    /// The period's index.
    pub period: usize,
    /// The year its fiscal year starts in.
    pub tax_year: i32,
    /// Its first month.
    pub start: YearMonth,
    /// The month after it.
    pub end: YearMonth,
    /// Each account's closing balance.
    pub balances: BTreeMap<AccountId, f64>,
    /// Total income.
    pub income: f64,
    /// Income by stream.
    pub income_by_stream: BTreeMap<StreamId, f64>,
    /// Total spending, after any guardrail cut.
    pub expenses: f64,
    /// Spending by stream.
    pub expenses_by_stream: BTreeMap<StreamId, f64>,
    /// Total tax.
    pub taxes: f64,
    /// The tax on the period's withdrawals.
    pub withdrawal_taxes: f64,
    /// The tax computation's lines.
    pub tax_lines: Vec<TaxLine>,
    /// Each person's marginal rate and next threshold.
    pub margins: BTreeMap<PersonId, Margin>,
    /// Penalties paid on access before an account opens (`Access::Penalised`).
    pub access_penalties: f64,
    /// The drawdown phase in force.
    pub drawdown_phase: Option<PhaseId>,
    /// Contributions into accounts, relief and employer's share included.
    pub contributions: f64,
    /// Contributions by account.
    pub contributions_by_account: BTreeMap<AccountId, f64>,
    /// The employer's share.
    pub employer: f64,
    /// One-time contributions.
    pub one_time_contributions: f64,
    /// Required withdrawals.
    pub required_withdrawals: f64,
    /// Income left over after spending and tax.
    pub surplus: f64,
    /// Withdrawals by account.
    pub withdrawals: BTreeMap<AccountId, f64>,
    /// The amount converted (§7.8).
    pub converted: f64,
    /// The extra tax the conversion caused.
    pub conversion_tax: f64,
    /// The share of discretionary spending cut by the spending rule (§7.9).
    pub spending_cut: f64,
    /// Spending that couldn't be paid (§7.7).
    pub shortfall: f64,
    /// Fees by account (§7.7).
    pub fees: BTreeMap<AccountId, f64>,
    /// Growth across all accounts.
    pub growth: f64,
    /// Each property's value.
    pub property: BTreeMap<PropertyId, f64>,
    /// Each debt's balance.
    pub liabilities: BTreeMap<LiabilityId, f64>,
    /// Accounts plus property minus debts.
    pub net_worth: f64,
    /// Events active in the period.
    pub events_active: Vec<EventId>,
    /// The pack's labelled view of its state.
    pub pack_state: Vec<StateLine>,
    /// Prices at the period's start relative to the plan start.
    pub deflator: f64,
    /// Prices at the period's end relative to the plan start.
    pub deflator_end: f64,
}

/// A stream's name and direction, for the cash-flow lines (§7.3, ported).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct StreamInfo {
    /// Its id.
    pub id: StreamId,
    /// Its name.
    pub name: String,
    /// In or out.
    pub direction: StreamDirection,
}

/// A one-time contribution as it landed (§7.3, ported).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct OneTimeInfo {
    /// The account.
    pub account: AccountId,
    /// The contribution.
    pub id: ContributionId,
    /// Its name.
    pub name: String,
    /// The period it landed in.
    pub period: usize,
    /// The amount.
    pub amount: f64,
}

/// An annuity purchase as it was made (§7.11, #203). Amounts are nominal. A purchase that is
/// refused has none, and its warning says why; one whose amount comes to nothing has none and no
/// warning.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AnnuityPurchaseInfo {
    /// Its position in `Plan::annuities`.
    pub index: usize,
    /// The account the money comes from.
    pub account: AccountId,
    /// The month it is bought in.
    pub month: YearMonth,
    /// The period it is bought in.
    pub period: usize,
    /// The account's balance just before the purchase.
    pub pot_before: f64,
    /// What buys the annuity.
    pub premium: f64,
    /// The tax-free cash taken with it.
    pub tax_free_cash: f64,
    /// The account's balance just after the purchase.
    pub pot_after: f64,
    /// The owner's income in the first year, `premium × rate`; a survivor's or a guarantee's
    /// stream is not in it.
    pub annual_income: f64,
}

/// A whole run of one scenario on one path (§7.3).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Projection {
    /// The engine version (§8.4).
    pub engine_version: &'static str,
    /// The pack's id.
    pub pack: &'static str,
    /// Tax years with published figures (§6.4).
    pub figures_known: RangeInclusive<i32>,
    /// True when the user's figures changed anything.
    pub figures_edited: bool,
    /// The periods.
    pub periods: Vec<PeriodSnapshot>,
    /// Warnings.
    pub warnings: Vec<Warning>,
    /// The streams.
    pub streams: Vec<StreamInfo>,
    /// One-time contributions.
    pub one_time: Vec<OneTimeInfo>,
    /// Annuity purchases made, in the order they were made.
    pub annuity_purchases: Vec<AnnuityPurchaseInfo>,
}

impl Projection {
    /// The first period in which spending could not be paid in full (§7.7), which is the period the
    /// path failed in. `None` for a path that succeeded; a spending-rule cut is not a failure.
    pub fn depleted_period(&self) -> Option<usize> {
        self.periods.iter().find(|p| p.shortfall > 0.0).map(|p| p.period)
    }

    /// Whether the spending rule cut spending in any period of the path (§7.9).
    pub fn ever_cut(&self) -> bool {
        self.periods.iter().any(|p| p.spending_cut > 0.0)
    }

    /// In how many periods the spending rule cut spending (§7.9).
    pub fn periods_cut(&self) -> usize {
        self.periods.iter().filter(|p| p.spending_cut > 0.0).count()
    }
}
