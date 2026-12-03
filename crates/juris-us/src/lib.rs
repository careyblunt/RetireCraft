//! The US pack (docs/07 §6, Appendix B): RetireCraft's rules for a household that plans under US
//! law. `docs/rules/us.md` ("us.md") is the cited source of truth for every rule and figure here
//! (P4, R21); each one names its section in a comment.
//!
//! The skeleton (#79) holds the kinds and schemas, the regions, filing status, the 2026 figures and
//! the scheduled changes, milestones and how later years are filled. Federal tax (#80, [`federal`])
//! builds on it. The account rules (#81), Social Security (#82) and state tax (#83) are still to
//! come; until they land, a projection says what it leaves out with a warning for each (rule 15;
//! see [`rules`]).
//!
//! The tax year is the calendar year (us.md §1.1). Every `PackData` reader rejects unknown fields
//! and reports each problem with a path (R2), through one reader driven by the schemas the pack
//! declares ([`schema`]).
#![warn(missing_docs)]

pub mod federal;
pub mod figures;
pub mod kinds;
pub mod milestones;
pub mod rules;
pub mod schema;
pub mod sources;

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::plan::{Plan, bought_property_facts};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::model::stream::StreamDirection;
use retirecraft_core::{
    Character, ConversionSpec, EntitlementSpec, FieldSet, FiguresSource, FiguresTimeline, FiscalYear, Issue,
    Jurisdiction, KindSpec, Milestone, RegionSpec, Rules, TargetSpec,
};

pub use crate::figures::{PACK_ID, UsFigures, YearFigures};
use crate::kinds::{
    CONTRIBUTION_BASIS, FILING_STATUS, MARRIED_FILING_JOINTLY, NO_INCOME_TAX_STATES, ROTH_KINDS, SOCIAL_SECURITY,
    TAXABLE,
};
pub use crate::rules::{FilingStatus, UsRules};
use crate::rules::{PersonFacts, RunNotes, UsState};
use crate::schema::{issue, read};

/// The US is planned on the calendar year (us.md §1.1).
const FISCAL_YEAR: FiscalYear = FiscalYear { start_month: 1 };

/// The longest a plan can run, in years from its start: a bound on the figures `prepare` resolves,
/// well past any life expectancy the core accepts.
const MAX_PLAN_YEARS: i32 = 130;

/// The US pack.
#[derive(Clone, Debug)]
pub struct UsPack {
    regions: Vec<RegionSpec>,
    kinds: Vec<KindSpec>,
    entitlement_kinds: Vec<EntitlementSpec>,
    person_fields: FieldSet,
    dependant_fields: FieldSet,
    scenario_fields: FieldSet,
    figures: UsFigures,
}

impl Default for UsPack {
    fn default() -> Self {
        Self::new()
    }
}

/// What `check` finds in a plan that `prepare` needs.
struct Checked {
    filing: FilingStatus,
    people: BTreeMap<String, PersonFacts>,
    initial: UsState,
    notes: RunNotes,
}

impl UsPack {
    /// The pack.
    pub fn new() -> Self {
        Self {
            regions: kinds::region_specs(),
            kinds: kinds::kind_specs(),
            entitlement_kinds: kinds::entitlement_specs(),
            person_fields: kinds::person_fields(),
            dependant_fields: FieldSet::default(),
            scenario_fields: kinds::scenario_fields(),
            figures: UsFigures::new(),
        }
    }

    fn known_region(&self, region: &str) -> bool {
        self.regions.iter().any(|r| r.id == region)
    }

    /// The rules for `plan`, as `prepare` gives them, with the figures of every tax year of the
    /// plan resolved (docs/07 §6.4): from the plan's first tax year to the year after the last life
    /// expectancy.
    ///
    /// # Errors
    /// Every problem with the plan or the figures.
    pub fn rules(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<UsRules, Vec<Issue>> {
        let checked = self.check(plan, figs)?;
        let curve = PriceCurve::new(prices, FISCAL_YEAR);
        let first = FISCAL_YEAR.tax_year_of(plan.start);
        let last = plan
            .people
            .iter()
            .map(|p| p.person.birth.year.saturating_add(i32::from(p.policy.life_expectancy_age)).saturating_add(1))
            .max()
            .unwrap_or(first)
            .clamp(first, first.saturating_add(MAX_PLAN_YEARS));
        let mut by_year = BTreeMap::new();
        for year in first..=last {
            by_year.insert(year, YearFigures::for_year(figs, year, &curve)?);
        }
        Ok(UsRules::new(checked.filing, checked.people, by_year, checked.initial, checked.notes))
    }

    /// Everything the plan and figures say that the rules need, or every problem with them.
    fn check(&self, plan: &Plan, figs: &FiguresTimeline) -> Result<Checked, Vec<Issue>> {
        let mut issues = Vec::new();
        let mut collect = |found: Result<schema::Fields, Vec<Issue>>| match found {
            Ok(fields) => Some(fields),
            Err(found) => {
                issues.extend(found);
                None
            }
        };

        // Which pack, and where (us.md §17.2): a state of the verified set or `other`.
        let mut problems = Vec::new();
        if plan.jurisdiction.pack != PACK_ID {
            problems.push(issue("wrong_pack", "jurisdiction.pack", "This plan is for another pack".to_owned()));
        }
        match plan.jurisdiction.region.as_deref() {
            None => problems.push(issue(
                "region_missing",
                "jurisdiction.region",
                "Choose the state the household lives in, or `other` for a state not listed".to_owned(),
            )),
            Some(region) if !self.known_region(region) => problems.push(issue(
                "unknown_region",
                "jurisdiction.region",
                format!("`{region}` is not a state the pack lists"),
            )),
            Some(_) => {}
        }
        for (i, m) in plan.moves.iter().enumerate() {
            if !self.known_region(&m.region) {
                let path = format!("moves[{i}].region");
                problems.push(issue("unknown_region", &path, format!("`{}` is not a state the pack lists", m.region)));
            }
        }

        // The filing status (us.md §2.1): joint needs two people.
        let scenario = collect(read(&self.scenario_fields, &plan.pack, "pack"));
        let filing = match scenario.as_ref().and_then(|s| s.choice(FILING_STATUS)) {
            Some(MARRIED_FILING_JOINTLY) => {
                if plan.people.len() != 2 {
                    problems.push(issue(
                        "joint_needs_two",
                        "pack.filing_status",
                        "Married filing jointly needs two people in the household".to_owned(),
                    ));
                }
                FilingStatus::MarriedFilingJointly
            }
            _ => FilingStatus::Single,
        };

        let mut people = BTreeMap::new();
        for (i, p) in plan.people.iter().enumerate() {
            collect(read(&self.person_fields, &p.person.pack, &format!("people[{i}].person.pack")));
            let birth = p.person.birth;
            people.insert(
                p.person.id.clone(),
                PersonFacts {
                    birth,
                    retirement: p.policy.retirement,
                    age_59_half: milestones::age_59_half(birth),
                    death: birth.month_reaching_age(p.policy.life_expectancy_age),
                },
            );
        }
        for (i, d) in plan.dependants.iter().enumerate() {
            collect(read(&self.dependant_fields, &d.pack, &format!("dependants[{i}].pack")));
        }
        let property_fields = FieldSet { fields: self.property_schema() };
        for (i, p) in plan.properties.iter().enumerate() {
            collect(read(&property_fields, &p.pack, &format!("properties[{i}].pack")));
        }
        for (at, pack) in bought_property_facts(plan) {
            collect(read(&property_fields, pack, &at));
        }

        let mut initial = UsState::default();
        for (i, a) in plan.accounts.iter().enumerate() {
            let account = &a.account;
            match self.kinds.iter().find(|k| k.id == account.kind) {
                None => problems.push(issue(
                    "unknown_kind",
                    &format!("accounts[{i}].account.kind"),
                    format!("`{}` is not an account kind of the US pack", account.kind),
                )),
                Some(kind) => {
                    if kind.role != account.role {
                        problems.push(issue(
                            "wrong_role",
                            &format!("accounts[{i}].account.role"),
                            "The role does not match the account kind".to_owned(),
                        ));
                    }
                    let facts = collect(read(&kind.fields, &account.pack, &format!("accounts[{i}].account.pack")));
                    collect(read(&kind.policy_fields, &a.policy.pack, &format!("accounts[{i}].policy.pack")));
                    // us.md §4.4: the Roth basis is a fact, then pack state.
                    if ROTH_KINDS.contains(&account.kind.as_str()) {
                        match facts.and_then(|f| f.number(CONTRIBUTION_BASIS)) {
                            Some(basis) => {
                                initial.roth_basis.insert(account.id.clone(), basis);
                            }
                            None => {
                                initial.roth_basis.insert(account.id.clone(), 0.0);
                                initial.basis_unknown.insert(account.id.clone());
                            }
                        }
                    }
                }
            }
        }

        let mut has_social_security = false;
        let mut claimed: BTreeSet<&str> = BTreeSet::new();
        for (i, e) in plan.entitlements.iter().enumerate() {
            let ent = &e.entitlement;
            match self.entitlement_kinds.iter().find(|k| k.id == ent.kind) {
                None => problems.push(issue(
                    "unknown_entitlement_kind",
                    &format!("entitlements[{i}].entitlement.kind"),
                    format!("`{}` is not an entitlement kind of the US pack", ent.kind),
                )),
                Some(kind) => {
                    has_social_security |= kind.id == SOCIAL_SECURITY;
                    if kind.id == SOCIAL_SECURITY && !claimed.insert(ent.owner.as_str()) {
                        problems.push(issue(
                            "social_security_twice",
                            &format!("entitlements[{i}].entitlement.owner"),
                            "A person has one Social Security benefit of their own".to_owned(),
                        ));
                    }
                    collect(read(&kind.fields, &ent.pack, &format!("entitlements[{i}].entitlement.pack")));
                    collect(read(&kind.policy_fields, &e.policy.pack, &format!("entitlements[{i}].policy.pack")));
                }
            }
        }

        if figs.known.is_empty() {
            problems.push(issue(
                "no_figures",
                "figures",
                "The US pack needs figures for at least one tax year".to_owned(),
            ));
        }
        for (year, f) in &figs.known {
            if let Err(found) = YearFigures::parse(&f.data, &format!("figures.{year}")) {
                problems.extend(found);
            }
        }

        // What the run's warnings speak of (rule 15): income entered as Social Security, which is
        // not taxed yet (us.md §12.7, #82), and a first tax year shorter than a year (§3.8).
        let notes = RunNotes {
            social_security: has_social_security,
            social_security_income: plan
                .streams
                .iter()
                .any(|s| s.direction == StreamDirection::Income && s.character == Character::StatePension),
            // A calendar year: a plan starting in month m covers (13 − m) / 12 of its first year.
            stub_fraction: (plan.start.month != FISCAL_YEAR.start_month)
                .then(|| f64::from(13_u8.saturating_sub(plan.start.month)) / 12.0),
            state_tax: plan
                .jurisdiction
                .region
                .iter()
                .chain(plan.moves.iter().map(|m| &m.region))
                .any(|r| !NO_INCOME_TAX_STATES.contains(&r.as_str())),
            taxable_account: plan.accounts.iter().any(|a| a.account.kind == TAXABLE),
        };

        issues.extend(problems);
        if issues.is_empty() { Ok(Checked { filing, people, initial, notes }) } else { Err(issues) }
    }
}

impl Jurisdiction for UsPack {
    fn id(&self) -> &'static str {
        PACK_ID
    }

    fn regions(&self) -> &[RegionSpec] {
        &self.regions
    }

    fn fiscal_year(&self) -> FiscalYear {
        FISCAL_YEAR
    }

    /// "2026" for 2026 (us.md §1.1).
    fn tax_year_label(&self, start_year: i32) -> String {
        start_year.to_string()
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

    /// What `Rules::targets` gives, from the same function (#106).
    fn targets(&self, _tax_year: i32) -> Vec<TargetSpec> {
        rules::target_specs()
    }

    /// What `Rules::conversions` gives, from the same function (#106).
    fn conversion_pairs(&self, _tax_year: i32) -> Vec<ConversionSpec> {
        rules::conversion_pairs()
    }

    /// us.md §18. They read the dates of birth and the plan's states only.
    fn milestones(&self, plan: &Plan, _figs: &FiguresTimeline) -> Vec<Milestone> {
        milestones::milestones(plan)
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

    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>> {
        self.rules(plan, figs, prices).map(|rules| Box::new(rules) as Box<dyn Rules>)
    }
}
