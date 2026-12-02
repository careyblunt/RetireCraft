// Type shape ported from `crates/engine/src/model/household.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the benefit becomes a pack `Entitlement`; the household gains the jurisdiction,
// currency, dependants, debts, property, shared events and source links; the scenario gains
// events, overrides, moves, annuities, conversions, the spending rule and stress tests.
//
//! The household (facts) and its scenarios (decisions) (docs/07 §5.2, §5.3, P3). Issue #26 owns
//! this file, and adds `compose` and `decompose`:
//!
//! ```text
//! pub fn compose(household: &Household, scenario: &Scenario) -> Result<Plan, Vec<Issue>>;
//! pub fn decompose(plan: &Plan, previous: &Household) -> (Household, Scenario);
//! ```
//!
//! `compose` applies the scenario's event overrides and hands the engine one flat list (§5.9);
//! both keep the split exhaustive, so a new field doesn't compile until it is assigned to a side.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::debt::Liability;
use crate::model::account::{Account, AccountPolicy};
use crate::model::assumptions::Assumptions;
use crate::model::dependant::Dependant;
use crate::model::drawdown::DrawdownPolicy;
use crate::model::event::{Event, EventOverride};
use crate::model::ids::{
    AccountId, CurrencyCode, EntitlementId, EntitlementKindId, EventId, HouseholdId, PersonId, RegionId, ScenarioId,
};
use crate::model::person::Person;
use crate::model::policy::{AnnuityEvent, ConversionPolicy, RegionMove};
use crate::model::stream::CashFlowStream;
use crate::pack_data::PackData;
use crate::property::Property;
use crate::returns::StressSequence;
use crate::spending::SpendingRule;
use crate::time::YearMonth;

/// The pack and region a household lives in now (§5.2). A scenario can move it (§7.7).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JurisRef {
    /// The pack's id.
    pub pack: String,
    /// One of the pack's regions, where it has them.
    pub region: Option<RegionId>,
}

/// A link to an outside source of facts (§5.2). Always empty at 1.0; kept so that a later importer
/// needs no schema change (§10).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SourceLink {
    /// What kind of source it is.
    pub kind: String,
    /// The reference within that source.
    pub reference: String,
}

/// A right to future income whose amount the pack works out, such as a state or defined-benefit
/// pension (§5.5): a fact.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Entitlement {
    /// Its id.
    pub id: EntitlementId,
    /// The person entitled.
    pub owner: PersonId,
    /// Its name.
    pub name: String,
    /// The pack's entitlement kind.
    pub kind: EntitlementKindId,
    /// The facts the pack needs, such as a forecast amount (§5.6).
    pub pack: PackData,
}

/// A household: the facts about the people and what they own and owe (§5.2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Household {
    /// The file's schema version (§8.2).
    pub schema_version: u32,
    /// Its id.
    pub id: HouseholdId,
    /// Its name.
    pub name: String,
    /// Demo data, always labelled in the interface.
    pub sample: bool,
    /// Where the household lives now.
    pub jurisdiction: JurisRef,
    /// The household's one currency.
    pub currency: CurrencyCode,
    /// The month the balances describe.
    pub as_of: YearMonth,
    /// One or two planners.
    pub people: Vec<Person>,
    /// Any number of dependants (§5.8).
    pub dependants: Vec<Dependant>,
    /// Accounts.
    pub accounts: Vec<Account>,
    /// Mortgages and loans (§5.7).
    pub liabilities: Vec<Liability>,
    /// Homes and other property (§5.7).
    pub properties: Vec<Property>,
    /// Events every scenario shares (§5.9).
    pub events: Vec<Event>,
    /// Entitlements (§5.5).
    pub entitlements: Vec<Entitlement>,
    /// Links to outside sources; always empty at 1.0.
    pub sources: Vec<SourceLink>,
    /// The scenarios.
    pub scenarios: Vec<Scenario>,
}

/// A scenario's decisions about one person (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PersonPolicy {
    /// The month they retire.
    pub retirement: YearMonth,
    /// The age they are assumed to die at; the plan ends after the last death.
    pub life_expectancy_age: u8,
}

/// A scenario's decisions about one entitlement, such as when to claim it (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct EntitlementPolicy {
    /// The pack's decision fields for the entitlement kind (§5.6).
    pub pack: PackData,
}

/// How results are shown (§5.3).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(deny_unknown_fields)]
pub struct DisplayPrefs {
    /// Today's money rather than nominal.
    pub real: bool,
}

/// A scenario: the decisions laid over the household's facts (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Its id.
    pub id: ScenarioId,
    /// Its name.
    pub name: String,
    /// Retirement month and life expectancy for each person.
    pub people: BTreeMap<PersonId, PersonPolicy>,
    /// Contributions for each account.
    pub accounts: BTreeMap<AccountId, AccountPolicy>,
    /// Claiming and other choices for each entitlement.
    pub entitlements: BTreeMap<EntitlementId, EntitlementPolicy>,
    /// Earnings, spending and other streams.
    pub streams: Vec<CashFlowStream>,
    /// Events in this scenario only (§5.9).
    pub events: Vec<Event>,
    /// Changes to shared events (§5.9).
    pub event_overrides: BTreeMap<EventId, EventOverride>,
    /// Inflation, returns and the other assumptions.
    pub assumptions: Assumptions,
    /// The drawdown policy (§7.4).
    pub drawdown: DrawdownPolicy,
    /// Dated changes of region; empty means the household stays put (§7.7).
    pub moves: Vec<RegionMove>,
    /// Annuity purchases (§7.11).
    pub annuities: Vec<AnnuityEvent>,
    /// Conversion policies (§7.8).
    pub conversions: Vec<ConversionPolicy>,
    /// The spending rule (§7.9).
    pub spending_rule: SpendingRule,
    /// Stress tests; each can be switched off (§7.5).
    pub stress: Vec<StressSequence>,
    /// Pack-specific decisions and assumptions (§5.6).
    pub pack: PackData,
    /// Real or nominal display.
    pub display: DisplayPrefs,
}
