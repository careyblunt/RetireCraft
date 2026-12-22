// Type shape ported from `crates/engine/src/model/plan.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: built by `compose` from a household and a scenario, with each fact beside the
// scenario's decision about it; the benefit list becomes entitlements; the jurisdiction,
// currency, dependants, debts, property and events are added.
//
//! The flat plan the engine runs (docs/07 §5.3). `compose` builds it (#26, which owns this file);
//! the engine never sees a household, a scenario or an event override.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::debt::Liability;
use crate::model::account::{Account, AccountPolicy};
use crate::model::assumptions::{Assumption, Assumptions, NotEntered, Resolved, RunKind, Tier};
use crate::model::dependant::Dependant;
use crate::model::drawdown::DrawdownPolicy;
use crate::model::event::Event;
use crate::model::household::{DisplayPrefs, Entitlement, EntitlementPolicy, JurisRef, PersonPolicy};
use crate::model::ids::{CurrencyCode, HouseholdId, ScenarioId};
use crate::model::person::Person;
use crate::model::policy::{AnnuityEvent, ConversionPolicy, RegionMove};
use crate::model::stream::CashFlowStream;
use crate::pack_data::PackData;
use crate::property::Property;
use crate::returns::StressSequence;
use crate::spending::SpendingRule;
use crate::time::YearMonth;

/// A person with the scenario's decisions about them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlanPerson {
    /// The facts.
    pub person: Person,
    /// The decisions.
    pub policy: PersonPolicy,
}

/// An account with the scenario's decisions about it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlanAccount {
    /// The facts.
    pub account: Account,
    /// The decisions.
    pub policy: AccountPolicy,
}

/// An entitlement with the scenario's decisions about it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlanEntitlement {
    /// The facts.
    pub entitlement: Entitlement,
    /// The decisions.
    pub policy: EntitlementPolicy,
}

/// One household under one scenario, flattened for the engine (§5.3).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The household it came from.
    pub household: HouseholdId,
    /// The scenario it came from.
    pub scenario: ScenarioId,
    /// The scenario's name.
    pub name: String,
    /// Demo data.
    pub sample: bool,
    /// Where the household lives at the start.
    pub jurisdiction: JurisRef,
    /// The currency.
    pub currency: CurrencyCode,
    /// The plan's first month: the household's `as_of`.
    pub start: YearMonth,
    /// The people.
    pub people: Vec<PlanPerson>,
    /// The dependants.
    pub dependants: Vec<Dependant>,
    /// The accounts.
    pub accounts: Vec<PlanAccount>,
    /// The debts.
    pub liabilities: Vec<Liability>,
    /// The property.
    pub properties: Vec<Property>,
    /// The entitlements.
    pub entitlements: Vec<PlanEntitlement>,
    /// The streams.
    pub streams: Vec<CashFlowStream>,
    /// Shared and scenario events, with overrides applied and switched-off events removed.
    pub events: Vec<Event>,
    /// The assumptions.
    pub assumptions: Assumptions,
    /// The drawdown policy.
    pub drawdown: DrawdownPolicy,
    /// Moves between regions.
    pub moves: Vec<RegionMove>,
    /// Annuity purchases.
    pub annuities: Vec<AnnuityEvent>,
    /// Conversion policies.
    pub conversions: Vec<ConversionPolicy>,
    /// The spending rule.
    pub spending_rule: SpendingRule,
    /// Stress tests that are switched on.
    pub stress: Vec<StressSequence>,
    /// The scenario's pack decisions.
    pub pack: PackData,
    /// Real or nominal display.
    pub display: DisplayPrefs,
}

impl Plan {
    /// The regions the plan is in: where the household lives and each region it moves to (§7.7).
    /// Empty for a pack with no regions. What [`FieldSpec::applies_in`](crate::schema::FieldSpec::applies_in) is asked.
    pub fn regions(&self) -> Vec<&str> {
        self.jurisdiction.region.iter().chain(self.moves.iter().map(|m| &m.region)).map(String::as_str).collect()
    }

    /// The risk tiers the plan's accounts are invested at; a fixed rate is none.
    pub fn tiers_used(&self) -> BTreeSet<Tier> {
        self.accounts.iter().filter_map(|a| a.account.allocation.tier()).collect()
    }

    /// The assumptions `run` uses (§11.8): [`Assumptions::resolve`] for the tiers the plan's accounts use. A back-test
    /// with no spending rule uses none of the scenario's returns, so it is given no tiers. Every run of a couple's plan
    /// also needs the survivor expense factor, named after the rest, since spending steps down at the first death
    /// (#431); a one-person plan never uses it.
    ///
    /// # Errors
    /// [`NotEntered`] naming the first assumption the run needs that is not entered.
    pub fn resolve_assumptions(&self, run: RunKind) -> Result<Resolved, NotEntered> {
        let tiers = match (run, &self.spending_rule) {
            (RunKind::Backtest, SpendingRule::None) => BTreeSet::new(),
            _ => self.tiers_used(),
        };
        let resolved = self.assumptions.resolve(&tiers, run)?;
        if self.people.len() > 1 && !self.assumptions.is_entered(Assumption::SurvivorExpenseFactor) {
            return Err(NotEntered { assumption: Assumption::SurvivorExpenseFactor, run });
        }
        Ok(resolved)
    }
}

/// The pack facts of every property a `BuyProperty` event in `plan` creates, each with its path in
/// the plan (`events[i].effects[j].property.pack`), so a pack checks them against its
/// `property_schema` as it checks the household's properties (#104).
pub fn bought_property_facts(plan: &Plan) -> Vec<(String, &PackData)> {
    let mut out = Vec::new();
    for (i, event) in plan.events.iter().enumerate() {
        for (j, effect) in event.effects.iter().enumerate() {
            if let crate::model::event::Effect::BuyProperty { property, .. } = effect {
                out.push((format!("events[{i}].effects[{j}].property.pack"), &property.pack));
            }
        }
    }
    out
}
