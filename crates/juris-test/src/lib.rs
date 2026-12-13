//! The flat test pack (docs/07 §6.5): a country-free implementation of [`Jurisdiction`] and
//! [`Rules`](retirecraft_core::Rules), so the core's tests and hand-computed micro cases have no
//! country in them. It is never shown to users.
//!
//! The law it stands for is a flat tax rate on each person's taxable income above a zero-rate band,
//! with no limits, no access ages and no milestones. A property may carry one fact, the share of a
//! gain on its sale that is not taxed (#104), so the property schema has a field to test. It has one account kind for each role, one
//! conversion pair (pre-tax pension to tax-free wrapper, taxed as ordinary income), one target (the
//! top of the zero-rate band) and one entitlement kind that pays a fixed amount. When someone dies,
//! every account they owned is retitled to the survivor.
//!
//! The scenario's `PackData` is `{ "rate": <fraction> }`; the figures of its one built-in year
//! hold `zero_rate_band`, cited as "test data, not law". Every `PackData` reader rejects unknown
//! fields and reports each problem with a path (R2).
//!
//! The fiscal year is set on the pack value, not on a scenario: [`Jurisdiction::fiscal_year`]
//! takes no plan, so a scenario field could not reach it. [`FlatPack::new`] starts in January and
//! [`FlatPack::with_fiscal_start_month`] gives an April year for the core's grid tests.
#![warn(missing_docs)]

pub mod data;
pub mod figures;
pub mod kinds;
pub mod rules;
pub mod warning_texts;

use std::collections::BTreeMap;

use retirecraft_core::model::plan::{Plan, bought_property_facts};
use retirecraft_core::model::price_level::PriceLevel;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use retirecraft_core::{
    Character, ConversionSpec, EntitlementSpec, FieldSet, FieldSpec, FiguresSource, FiguresTimeline, FiscalYear, Issue,
    Jurisdiction, KindSpec, Milestone, RegionSpec, Rules, TargetSpec,
};

use crate::data::{
    ClaimData, FIXED_AMOUNT_KIND, FigureData, FixedAmountData, PropertyData, ScenarioData, expect_empty,
};
pub use crate::figures::{FlatFigures, PACK_ID};
use crate::rules::FlatRules;

/// The flat test pack.
#[derive(Clone, Debug)]
pub struct FlatPack {
    fiscal_year: FiscalYear,
    regions: Vec<RegionSpec>,
    kinds: Vec<KindSpec>,
    entitlement_kinds: Vec<EntitlementSpec>,
    person_fields: FieldSet,
    dependant_fields: FieldSet,
    scenario_fields: FieldSet,
    figures: FlatFigures,
}

impl Default for FlatPack {
    fn default() -> Self {
        Self::new()
    }
}

impl FlatPack {
    /// The pack with a January fiscal year.
    pub fn new() -> Self {
        Self {
            fiscal_year: FiscalYear { start_month: 1 },
            regions: Vec::new(),
            kinds: kinds::kind_specs(),
            entitlement_kinds: kinds::entitlement_specs(),
            person_fields: FieldSet::default(),
            dependant_fields: FieldSet::default(),
            scenario_fields: kinds::scenario_fields(),
            figures: FlatFigures::new(),
        }
    }

    /// The pack with a fiscal year that starts in `month` (1 to 12), for the core's grid tests;
    /// `None` for any other number.
    pub fn with_fiscal_start_month(month: u8) -> Option<Self> {
        (1..=12).contains(&month).then(|| Self { fiscal_year: FiscalYear { start_month: month }, ..Self::new() })
    }

    /// The pack with an April fiscal year.
    pub fn april() -> Self {
        Self { fiscal_year: FiscalYear { start_month: 4 }, ..Self::new() }
    }

    /// Everything the plan and figures say that the rules need, or every problem with them.
    fn check(&self, plan: &Plan, figs: &FiguresTimeline) -> Result<FlatRules, Vec<Issue>> {
        let mut issues = Vec::new();
        let problem = |code: &str, path: &str, message: &str| Issue {
            code: format!("flat.{code}"),
            path: path.to_owned(),
            message: message.to_owned(),
            citation: None,
        };

        if plan.jurisdiction.pack != PACK_ID {
            issues.push(problem("wrong_pack", "jurisdiction.pack", "This plan is for another pack"));
        }
        if plan.jurisdiction.region.is_some() {
            issues.push(problem("no_regions", "jurisdiction.region", "The flat pack has no regions"));
        }

        let rate = match ScenarioData::parse(&plan.pack, "pack") {
            Ok(scenario) => scenario.rate,
            Err(found) => {
                issues.extend(found);
                0.0
            }
        };

        for (i, p) in plan.people.iter().enumerate() {
            issues.extend(expect_empty(&p.person.pack, &format!("people[{i}].person.pack")));
        }
        for (i, d) in plan.dependants.iter().enumerate() {
            issues.extend(expect_empty(&d.pack, &format!("dependants[{i}].pack")));
        }
        for (i, p) in plan.properties.iter().enumerate() {
            issues.extend(PropertyData::parse(&p.pack, &format!("properties[{i}].pack")).err().into_iter().flatten());
        }
        for (at, pack) in bought_property_facts(plan) {
            issues.extend(PropertyData::parse(pack, &at).err().into_iter().flatten());
        }
        for (i, a) in plan.accounts.iter().enumerate() {
            match self.kinds.iter().find(|k| k.id == a.account.kind) {
                None => {
                    issues.push(problem("unknown_kind", &format!("accounts[{i}].account.kind"), "Unknown account kind"))
                }
                Some(kind) if kind.role != a.account.role => issues.push(problem(
                    "wrong_role",
                    &format!("accounts[{i}].account.role"),
                    "The role does not match the account kind",
                )),
                Some(_) => {}
            }
            issues.extend(expect_empty(&a.account.pack, &format!("accounts[{i}].account.pack")));
            let policy = format!("accounts[{i}].policy.pack");
            // The test-only pension with a required decision (`kinds::DECIDED_PENSION`) is built with `test-kinds`.
            #[cfg(feature = "test-kinds")]
            let decided = a.account.kind == kinds::DECIDED_PENSION;
            #[cfg(not(feature = "test-kinds"))]
            let decided = false;
            if decided {
                issues.extend(data::decided_policy(&a.policy.pack, &policy));
            } else {
                issues.extend(expect_empty(&a.policy.pack, &policy));
            }
        }

        let mut streams = Vec::new();
        for (i, e) in plan.entitlements.iter().enumerate() {
            let ent = &e.entitlement;
            if ent.kind != FIXED_AMOUNT_KIND {
                let path = format!("entitlements[{i}].entitlement.kind");
                issues.push(problem("unknown_entitlement_kind", &path, "Unknown entitlement kind"));
                continue;
            }
            let facts = FixedAmountData::parse(&ent.pack, &format!("entitlements[{i}].entitlement.pack"));
            let claim = ClaimData::parse(&e.policy.pack, &format!("entitlements[{i}].policy.pack"));
            match (facts, claim) {
                (Ok(facts), Ok(claim)) => streams.push(CashFlowStream {
                    id: ent.id.clone(),
                    name: ent.name.clone(),
                    owner: Some(ent.owner.clone()),
                    direction: StreamDirection::Income,
                    annual_amount: facts.annual_amount,
                    start: claim.claim_age.map_or(StreamBoundary::PlanStart, |age| {
                        StreamBoundary::AtAge(Who::Person(ent.owner.clone()), age)
                    }),
                    end: StreamBoundary::AtDeath(ent.owner.clone()),
                    growth: GrowthRule::None,
                    survivor_percentage: None,
                    kind: StreamKind::General,
                    character: Character::StatePension,
                    class: SpendingClass::Essential,
                }),
                (facts, claim) => {
                    issues.extend(facts.err().into_iter().flatten());
                    issues.extend(claim.err().into_iter().flatten());
                }
            }
        }

        let mut bands = BTreeMap::new();
        if figs.known.is_empty() {
            issues.push(problem("no_figures", "figures", "The flat pack needs figures for at least one tax year"));
        }
        for (year, f) in &figs.known {
            match FigureData::parse(&f.data, &format!("figures.{year}")) {
                Ok(figure) => {
                    bands.insert(*year, figure.zero_rate_band);
                }
                Err(found) => issues.extend(found),
            }
        }

        if issues.is_empty() {
            Ok(FlatRules::new(rate, bands, streams, kinds::conversion_specs(), rules::target_specs()))
        } else {
            Err(issues)
        }
    }
}

impl Jurisdiction for FlatPack {
    fn id(&self) -> &'static str {
        PACK_ID
    }

    fn warning_texts(&self) -> &'static [retirecraft_core::WarningText] {
        warning_texts::WARNING_TEXTS
    }

    fn regions(&self) -> &[RegionSpec] {
        &self.regions
    }

    /// The currency its sample household and fixtures use; the pack itself names no country.
    fn currency(&self) -> &'static str {
        "USD"
    }

    fn fiscal_year(&self) -> FiscalYear {
        self.fiscal_year
    }

    fn tax_year_label(&self, start_year: i32) -> String {
        if self.fiscal_year.start_month == 1 {
            start_year.to_string()
        } else {
            format!("{start_year}-{:02}", (start_year + 1).rem_euclid(100))
        }
    }

    fn kinds(&self) -> &[KindSpec] {
        &self.kinds
    }

    fn entitlement_kinds(&self) -> &[EntitlementSpec] {
        &self.entitlement_kinds
    }

    fn person_fields(&self) -> &FieldSet {
        &self.person_fields
    }

    fn dependant_fields(&self) -> &FieldSet {
        &self.dependant_fields
    }

    fn property_schema(&self) -> Vec<FieldSpec> {
        kinds::property_schema()
    }

    /// The same every year: the pack's figures change only the band, not the target.
    fn targets(&self, _tax_year: i32) -> Vec<TargetSpec> {
        rules::target_specs()
    }

    fn conversion_pairs(&self, _tax_year: i32) -> Vec<ConversionSpec> {
        kinds::conversion_specs()
    }

    fn milestones(&self, _plan: &Plan, _figs: &FiguresTimeline) -> Vec<Milestone> {
        Vec::new()
    }

    fn scenario_fields(&self) -> &FieldSet {
        &self.scenario_fields
    }

    fn figures(&self) -> &dyn FiguresSource {
        &self.figures
    }

    fn validate(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
        self.check(plan, figs).err().unwrap_or_default()
    }

    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, _prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>> {
        self.check(plan, figs).map(|rules| Box::new(rules) as Box<dyn Rules>)
    }
}
