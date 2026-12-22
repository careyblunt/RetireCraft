//! The US pack (docs/07 §6, Appendix B): RetireCraft's rules for a household that plans under US
//! law. `docs/rules/us.md` ("us.md") is the cited source of truth for every rule and figure here
//! (P4, R21); each one names its section in a comment.
//!
//! The skeleton (#79) holds the kinds and schemas, the regions, filing status, the 2026 figures and
//! the scheduled changes, milestones and how later years are filled. Federal tax (#80, [`federal`])
//! the account rules (#81, [`accounts`], [`contributions`]) and Social Security (#82,
//! [`social_security`]), capital losses, the main-home exclusion and a stub year's year-to-date facts
//! (#109, [`rules`]) build on it. State tax (#83, [`state`], [`state_figures`]) is in two parts: part 1
//! holds the framework, the no-tax states, the user-entered rate, California, New York and
//! Washington's capital gains tax; part 2 holds Pennsylvania, Illinois, Georgia, North Carolina, New
//! Jersey and Virginia, whose tax a projection says it leaves out until it lands (rule 15; see
//! [`rules`]).
//!
//! The tax year is the calendar year (us.md §1.1). Every `PackData` reader rejects unknown fields
//! and reports each problem with a path (R2), through one reader driven by the schemas the pack
//! declares ([`schema`]).
#![warn(missing_docs)]

pub mod accounts;
pub mod contributions;
pub mod defaults;
pub mod federal;
pub mod figures;
pub mod kinds;
pub mod milestones;
pub mod rules;
pub mod schema;
pub mod social_security;
pub mod sources;
pub mod state;
pub mod state_figures;
pub mod warning_texts;

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::debt::{cleared_dates, debt_schedules};
use retirecraft_core::model::account::ContributionRule;
use retirecraft_core::model::event::{Effect, EventEnd};
use retirecraft_core::model::plan::{Plan, bought_property_facts};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::model::stream::{StreamBoundary, growth_factor};
use retirecraft_core::timeline::resolve_timeline;
use retirecraft_core::{
    ConversionSpec, EntitlementSpec, FieldSet, FiguresSource, FiguresTimeline, FiscalYear, Issue, Jurisdiction,
    KindSpec, Milestone, RegionSpec, Rules, TargetScope, TargetSpec,
};
use retirecraft_core::{EventId, LiabilityId, YearMonth};

pub use crate::figures::{PACK_ID, UsFigures, YearFigures};
use crate::kinds::{
    ACTIVE_PARTICIPANT, CONTRIBUTION_BASIS, COVERAGE, DIVIDEND_YIELD, FAMILY, FILING_STATUS, HDHP_COVERAGE,
    HIGHER_LIMIT, HSA, IRA_RMD_KINDS, IS_403B, MARRIED_FILING_JOINTLY, PRIOR_WAGES_OVER_THRESHOLD,
    PRIOR_YEAR_END_BALANCE, RMD_KINDS, ROTH_KINDS, SIMPLE_IRA, SOCIAL_SECURITY, TAXABLE, TRAD_401K, YEAR_TO_DATE,
};
use crate::rules::{
    AccountFacts, Coverage, Ledger, PersonFacts, PlanFacts, Planned, PlannedAmount, RunNotes, UsState, YearToDate,
};
pub use crate::rules::{FilingStatus, UsRules};
use crate::schema::{Read, issue, read};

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
    facts: PlanFacts,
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
        let mut facts = checked.facts;
        facts.planned = planned(plan, &curve, first, last);
        let mut initial = checked.initial;
        // us.md §11.8: contributions already made in a stub first year use up its limits.
        if let (Some(ytd), Some(year)) = (&facts.year_to_date, by_year.get(&first)) {
            for (id, y) in ytd {
                initial.ledger.insert((id.clone(), first), seed_ledger(y, year, &facts, id));
            }
        }
        Ok(UsRules::new(checked.filing, checked.people, by_year, initial, checked.notes, facts))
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

        // A field the household is out of region for is not read: its stored value stays, ignored (docs/07 §5.6).
        let regions = plan.regions();
        let read_in = |set: &FieldSet, data: &retirecraft_core::PackData, path: &str| {
            read(set, &set.data_in_regions(data, &regions), path)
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
        let scenario = collect(read_in(&self.scenario_fields, &plan.pack, "pack"));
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

        let first_tax_year = FISCAL_YEAR.tax_year_of(plan.start);
        let mut facts = PlanFacts { first_tax_year, ..PlanFacts::default() };
        let mut people = BTreeMap::new();
        let mut notes_ignored: Vec<String> = Vec::new();
        let mut carry_in: Vec<(String, f64)> = Vec::new();
        let stub = plan.start.month != FISCAL_YEAR.start_month;
        let mut year_to_date: BTreeMap<String, YearToDate> = BTreeMap::new();
        for (i, p) in plan.people.iter().enumerate() {
            let person = collect(read_in(&self.person_fields, &p.person.pack, &format!("people[{i}].person.pack")));
            // us.md §11.1: the Roth catch-up test for the plan's first year.
            if person.as_ref().and_then(|f| f.flag(PRIOR_WAGES_OVER_THRESHOLD)) == Some(true) {
                facts.prior_wages_over.insert(p.person.id.clone());
            }
            // us.md §11.4: an active participant for the IRA deduction, where the person says.
            if let Some(active) = person.as_ref().and_then(|f| f.flag(ACTIVE_PARTICIPANT)) {
                facts.active_participant.insert(p.person.id.clone(), active);
            }
            // us.md §13.1: a loss carried in from before the plan.
            if let Some(carry) =
                person.as_ref().and_then(|f| f.number(kinds::CAPITAL_LOSS_CARRYFORWARD)).filter(|c| *c > 0.0)
            {
                carry_in.push((p.person.id.clone(), carry));
            }
            // docs/07 §7.7, us.md §3.8: what the first year has already brought.
            if let Some(Read::Group(g)) = person.as_ref().and_then(|f| f.0.get(YEAR_TO_DATE)) {
                if stub {
                    year_to_date.insert(p.person.id.clone(), year_to_date_of(g));
                } else {
                    notes_ignored.push(p.person.id.clone());
                }
            }
            let birth = p.person.birth;
            let government_pension = person.as_ref().and_then(|f| f.flag(kinds::GOVERNMENT_PENSION)) == Some(true);
            let bailey_vested = person.as_ref().and_then(|f| f.flag(kinds::BAILEY_VESTED)) == Some(true);
            // us.md §17.11, §9 Q46(a): the Bailey deduction covers a government pension, so the fact
            // needs the person to receive one.
            if bailey_vested && !government_pension {
                problems.push(issue(
                    "bailey_needs_government_pension",
                    &format!("people[{i}].person.pack.{}", kinds::BAILEY_VESTED),
                    "A Bailey-vested pension is a government pension: say the person receives a government \
                     pension too"
                        .to_owned(),
                ));
            }
            people.insert(
                p.person.id.clone(),
                PersonFacts {
                    birth,
                    retirement: p.policy.retirement,
                    age_59_half: milestones::age_59_half(birth),
                    death: birth.month_reaching_age(p.policy.life_expectancy_age),
                    government_pension,
                    bailey_vested,
                },
            );
        }
        for (i, d) in plan.dependants.iter().enumerate() {
            collect(read_in(&self.dependant_fields, &d.pack, &format!("dependants[{i}].pack")));
        }
        let property_fields = FieldSet { fields: self.property_schema() };
        for (i, p) in plan.properties.iter().enumerate() {
            collect(read_in(&property_fields, &p.pack, &format!("properties[{i}].pack")));
        }
        facts.properties = plan.properties.iter().map(|p| (p.id.clone(), p.owners.clone())).collect();
        facts.properties.extend(plan.events.iter().flat_map(|e| &e.effects).filter_map(|effect| match effect {
            Effect::BuyProperty { property, .. } => Some((property.id.clone(), property.owners.clone())),
            _ => None,
        }));
        for (at, pack) in bought_property_facts(plan) {
            collect(read_in(&property_fields, pack, &at));
        }

        let mut initial = UsState::default();
        // us.md §13.1: a joint return's carry-forward is kept half for each of the two, so the
        // couple's amount is entered once and split.
        if filing == FilingStatus::MarriedFilingJointly {
            if let Some((second, _)) = carry_in.get(1) {
                let at = plan.people.iter().position(|p| p.person.id == *second).unwrap_or(0);
                problems.push(issue(
                    "capital_loss_carryforward_entered_twice",
                    &format!("people[{at}].person.pack.capital_loss_carryforward"),
                    "On a joint return the capital loss carried forward is the couple's: enter it once, for either \
                    person"
                        .to_owned(),
                ));
            }
            let total: f64 = carry_in.iter().map(|(_, c)| c.max(0.0)).sum();
            let each = total / plan.people.len().max(1) as f64;
            if each > 0.0 {
                initial.loss_carry.extend(plan.people.iter().map(|p| (p.person.id.clone(), each)));
            }
        } else {
            initial.loss_carry.extend(carry_in.into_iter().filter(|(_, c)| *c > 0.0));
        }
        let mut notes =
            RunNotes { year_to_date_ignored: notes_ignored, pays_wages: has_pay(plan), ..RunNotes::default() };
        let mut rmd_due_first_year = false;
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
                    let found = collect(read_in(&kind.fields, &account.pack, &format!("accounts[{i}].account.pack")));
                    let policy =
                        collect(read_in(&kind.policy_fields, &a.policy.pack, &format!("accounts[{i}].policy.pack")));
                    let contributes = !a.policy.contributions.is_empty()
                        || !a.policy.one_time.is_empty()
                        || a.policy.employer.is_some();
                    // us.md §4.4: the Roth basis is a fact, then pack state.
                    if ROTH_KINDS.contains(&account.kind.as_str()) {
                        notes.roth = true;
                        match found.as_ref().and_then(|f| f.number(CONTRIBUTION_BASIS)) {
                            Some(basis) => {
                                initial.roth_basis.insert(account.id.clone(), basis);
                            }
                            None => {
                                initial.roth_basis.insert(account.id.clone(), 0.0);
                                initial.basis_unknown.insert(account.id.clone());
                            }
                        }
                    }
                    // us.md §5.3: the first year's RMD base is the 31 December balance entered, or
                    // the balance observed, with a warning if the first year is an RMD year.
                    if RMD_KINDS.contains(&account.kind.as_str()) {
                        let observed = account
                            .observations
                            .iter()
                            .filter(|o| o.as_of <= plan.start)
                            .max_by_key(|o| o.as_of)
                            .or_else(|| account.observations.first())
                            .map_or(0.0, |o| o.balance);
                        let entered = found.as_ref().and_then(|f| f.number(PRIOR_YEAR_END_BALANCE));
                        initial.prior_year_end.insert(account.id.clone(), entered.unwrap_or(observed));
                        let owner = plan.people.iter().find(|p| p.person.id == account.owner);
                        // A plan account's RMD waits for retirement (us.md §5.1, §9 Q13).
                        let plan_kind = !IRA_RMD_KINDS.contains(&account.kind.as_str());
                        let due = owner.is_some_and(|p| {
                            milestones::rmd_first_year(p.person.birth).is_some_and(|y| {
                                y <= first_tax_year && (!plan_kind || p.policy.retirement.year <= first_tax_year)
                            })
                        });
                        rmd_due_first_year |= due;
                        if entered.is_none() && due {
                            notes.rmd_estimated.push(account.id.clone());
                        }
                    }
                    // us.md §11.6: an HSA that takes money needs its coverage (the issue that makes
                    // these fields count, #81).
                    if account.kind == HSA {
                        notes.hsa = true;
                        let given = found.as_ref();
                        if contributes {
                            for field in [COVERAGE, HDHP_COVERAGE] {
                                if given.is_none_or(|f| !f.0.contains_key(field)) {
                                    problems.push(issue(
                                        "hsa_coverage_missing",
                                        &format!("accounts[{i}].account.pack.{field}"),
                                        "An HSA that is paid into needs its health plan coverage".to_owned(),
                                    ));
                                }
                            }
                        }
                    }
                    if account.kind == SIMPLE_IRA {
                        notes.simple = true;
                        // us.md §11.3, §9 Q37(d): the statute's 3% match or 2% non-elective
                        // contribution.
                        if let Some(rule) = &a.policy.employer
                            && (rule.fixed_percent > 0.02 + 1e-12
                                || accounts::matched(&rule.tiers, f64::INFINITY) > 0.03 + 1e-12)
                        {
                            notes.simple_employer_above.push(account.id.clone());
                        }
                    }
                    let dividend_yield = policy.as_ref().and_then(|f| f.number(DIVIDEND_YIELD));
                    if account.kind == TAXABLE && dividend_yield.is_none() {
                        notes.no_dividend_yield.push(account.id.clone());
                    }
                    let coverage = found
                        .as_ref()
                        .and_then(|f| f.choice(COVERAGE))
                        .map(|c| if c == FAMILY { Coverage::Family } else { Coverage::SelfOnly });
                    facts.accounts.insert(
                        account.id.clone(),
                        AccountFacts {
                            owner: account.owner.clone(),
                            kind: account.kind.clone(),
                            employer: a.policy.employer.clone(),
                            higher_limit: found.as_ref().and_then(|f| f.flag(HIGHER_LIMIT)).unwrap_or(false),
                            is_403b: found.as_ref().and_then(|f| f.flag(IS_403B)).unwrap_or(false),
                            coverage,
                            hdhp: found.as_ref().and_then(|f| f.flag(HDHP_COVERAGE)).unwrap_or(false),
                            dividend_yield,
                            contributions: contributes,
                        },
                    );
                }
            }
        }

        // us.md §5.2, §9 Q7: an RMD owner whose spouse is more than 10 years younger.
        if filing == FilingStatus::MarriedFilingJointly {
            for p in &plan.people {
                let has_rmd = plan
                    .accounts
                    .iter()
                    .any(|a| a.account.owner == p.person.id && RMD_KINDS.contains(&a.account.kind.as_str()));
                let younger = plan.people.iter().any(|q| {
                    q.person.id != p.person.id
                        && q.person.birth.year_month().months_until(p.person.birth.year_month()) < -120
                });
                if has_rmd && younger {
                    notes.joint_table.push(p.person.id.clone());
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
                    collect(read_in(&kind.fields, &ent.pack, &format!("entitlements[{i}].entitlement.pack")));
                    collect(read_in(&kind.policy_fields, &e.policy.pack, &format!("entitlements[{i}].policy.pack")));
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

        // Social Security's streams (us.md §12), or the claim months it refuses.
        if has_social_security {
            match social_security::read_plan(plan, filing) {
                Ok(found) => facts.social_security = found,
                Err(found) => problems.extend(found),
            }
        }

        // What the run's warnings speak of (rule 15): a first tax year shorter than a year (§3.8),
        // and a state whose tax is not computed yet (#83).
        // A calendar year: a plan starting in month m covers (13 − m) / 12 of its first year.
        notes.stub_fraction = (plan.start.month != FISCAL_YEAR.start_month)
            .then(|| f64::from(13_u8.saturating_sub(plan.start.month)) / 12.0);
        // docs/07 §7.7, us.md §3.8: year-to-date facts count only when everyone gave them.
        if year_to_date.len() == plan.people.len() {
            facts.year_to_date = (stub && !year_to_date.is_empty()).then_some(year_to_date);
        } else {
            notes.year_to_date_missing =
                plan.people.iter().map(|p| p.person.id.clone()).filter(|id| !year_to_date.contains_key(id)).collect();
            if year_to_date.is_empty() {
                notes.year_to_date_missing.clear();
            }
        }
        // us.md §5.3, §9 Q12: a stub year's RMD is the whole year's, less the distributions the
        // year-to-date facts record.
        notes.stub_rmd_due = notes.stub_fraction.is_some() && rmd_due_first_year && facts.year_to_date.is_none();
        // us.md §17.2: every state the household lives in, at the start and after each move.
        let regions: Vec<&str> =
            plan.jurisdiction.region.iter().chain(plan.moves.iter().map(|m| &m.region)).map(String::as_str).collect();
        let named = |wanted: &[&str]| {
            let mut found: Vec<String> = Vec::new();
            for region in &regions {
                if wanted.contains(region) && !found.iter().any(|f| f == region) {
                    found.push((*region).to_owned());
                }
            }
            found
        };
        notes.state_not_computed = named(
            &regions
                .iter()
                .copied()
                .filter(|r| state::Treatment::of(r) == state::Treatment::Unlisted)
                .collect::<Vec<_>>(),
        );
        notes.user_rate_states = named(state::USER_RATE_STATES);
        notes.regions = regions.iter().map(|r| (*r).to_owned()).collect();
        notes.state_rate = scenario.as_ref().and_then(|s| s.number(kinds::STATE_INCOME_TAX_RATE));

        issues.extend(problems);
        if issues.is_empty() { Ok(Checked { filing, people, initial, notes, facts }) } else { Err(issues) }
    }
}

impl Jurisdiction for UsPack {
    fn id(&self) -> &'static str {
        PACK_ID
    }

    fn warning_texts(&self) -> &'static [retirecraft_core::WarningText] {
        warning_texts::WARNING_TEXTS
    }

    fn role_names(&self) -> &'static [(retirecraft_core::model::account::Role, &'static str)] {
        kinds::ROLE_NAMES
    }

    fn regions(&self) -> &[RegionSpec] {
        &self.regions
    }

    /// US dollars.
    fn currency(&self) -> &'static str {
        "USD"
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

    /// What the main-home exclusion and the loss rule need (us.md §13.2, §13.3).
    fn property_schema(&self) -> Vec<retirecraft_core::FieldSpec> {
        kinds::property_fields()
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

    /// What `Rules::targets` gives, from the same function (#106), with the per-person scope: a
    /// plan whose couple files jointly makes each target the household's (us.md §15.1).
    fn targets(&self, _tax_year: i32) -> Vec<TargetSpec> {
        rules::target_specs(TargetScope::Person)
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

/// Whether anyone in the plan has pay in the run: an earnings stream of income, or an event's earnings flow or lump sum
/// of income, with something to pay that does not end before the plan starts (#608). Pay that ends at a retirement
/// before the plan starts, or on a date before it, is not pay in the run. Only those two kinds of end are treated as
/// past; any other end counts as still running, which errs towards warning. An expense is never pay, whatever
/// character it is stored with.
fn has_pay(plan: &Plan) -> bool {
    use retirecraft_core::model::stream::{StreamBoundary, StreamDirection};
    let streams = plan.streams.iter().any(|s| {
        let ended = match &s.end {
            StreamBoundary::Date(d) => *d <= plan.start,
            StreamBoundary::AtRetirement(who) => {
                plan.people.iter().any(|p| p.person.id == *who && p.policy.retirement <= plan.start)
            }
            _ => false,
        };
        s.direction == StreamDirection::Income
            && s.character == retirecraft_core::Character::Earnings
            && s.annual_amount > 0.0
            && !ended
    });
    streams
        || plan.events.iter().flat_map(|e| &e.effects).any(|effect| match effect {
            Effect::Flow { direction, annual_amount, character, .. } => {
                *direction == StreamDirection::Income
                    && *character == retirecraft_core::Character::Earnings
                    && *annual_amount > 0.0
            }
            Effect::LumpSum { direction, amount, character, .. } => {
                *direction == StreamDirection::Income
                    && *character == retirecraft_core::Character::Earnings
                    && *amount > 0.0
            }
            _ => false,
        })
}

/// What a person's year-to-date contributions have used of the year's limits (us.md §11.8, §11.7):
/// deferrals up to the base limit, the rest as catch-up; the IRA and HSA amounts; and what comes off
/// income.
fn seed_ledger(y: &YearToDate, year: &YearFigures, facts: &PlanFacts, person: &str) -> Ledger {
    let deferred = y.pre_tax_deferrals.max(0.0) + y.roth_deferrals.max(0.0);
    let base = deferred.min(year.get("elective_deferral_limit"));
    let family =
        facts.accounts.values().any(|a| a.owner == person && a.kind == HSA && a.coverage == Some(Coverage::Family));
    let hsa = y.hsa.max(0.0);
    // us.md §17.13: the year to date's deferrals come off New Jersey wages unless the person has a
    // 403(b), whose deferrals stay in; which plan they went to is not entered.
    let has_403b = facts.accounts.values().any(|a| a.owner == person && a.kind == TRAD_401K && a.is_403b);
    Ledger {
        deferrals: base,
        catch_up: deferred - base,
        additions: base,
        ira: y.ira_deducted.max(0.0) + y.ira_roth.max(0.0),
        ira_roth: y.ira_roth.max(0.0),
        ira_deducted: y.ira_deducted.max(0.0),
        hsa_self: if family { 0.0 } else { hsa },
        hsa_family: if family { hsa } else { 0.0 },
        pre_tax: y.pre_tax_deferrals.max(0.0) + y.ira_deducted.max(0.0) + hsa,
        plan_active: deferred > 0.0,
        // The fact is a 401(k) or 403(b)'s pre-tax deferrals (us.md §17.10, §17.13).
        deferred_wages: y.pre_tax_deferrals.max(0.0),
        deferred_401k: if has_403b { 0.0 } else { y.pre_tax_deferrals.max(0.0) },
        ..Ledger::default()
    }
}

/// The scenario's recurring contributions as the pack reads them (us.md §11.8; [`Planned`]): each
/// one's months resolved on the plan's timeline as the core resolves them, and a flat amount grown
/// to each tax year from `first` to `last` as the core grows it (docs/07 §5.3).
///
/// A `DebtCleared` boundary needs each debt's cleared month. The pack schedules the debts as the
/// plan enters them, which gives the core's month for a debt no event changes. A debt an event
/// overpays, a sale clears or a purchase takes out has a month only the core's run settles, so
/// only the contributions whose dates depend on it are left unresolved, with the reason
/// `debt_cleared_date_unknown`; every other window is kept.
fn planned(plan: &Plan, curve: &PriceCurve, first: i32, last: i32) -> Vec<Planned> {
    let horizon = YearMonth { year: last, month: FISCAL_YEAR.start_month };
    let (schedules, _) = debt_schedules(&plan.liabilities, &BTreeMap::new(), horizon);
    let scheduled = cleared_dates(&schedules);
    let mut unknown: BTreeSet<LiabilityId> = BTreeSet::new();
    for effect in plan.events.iter().flat_map(|e| &e.effects) {
        match effect {
            Effect::Overpay { liability, .. } => {
                unknown.insert(liability.clone());
            }
            Effect::SellProperty { property, .. } => unknown.extend(
                plan.liabilities.iter().filter(|l| l.secured_on.as_ref() == Some(property)).map(|l| l.id.clone()),
            ),
            Effect::BuyProperty { loan: Some(loan), .. } => {
                unknown.insert(loan.id.clone());
            }
            _ => {}
        }
    }
    unknown.extend(plan.liabilities.iter().filter(|l| !scheduled.contains_key(&l.id)).map(|l| l.id.clone()));
    // Every debt gets a month so the timeline resolves; an unknown one's is provisional, as the
    // core seeds it, and nothing the pack keeps depends on it.
    let mut cleared = scheduled;
    for id in &unknown {
        cleared.entry(id.clone()).or_insert(horizon);
    }
    let timeline = resolve_timeline(plan, &milestones::milestones(plan), &cleared).ok();
    let mut out = Vec::new();
    for a in &plan.accounts {
        let id = &a.account.id;
        let scaled = plan
            .events
            .iter()
            .any(|e| e.effects.iter().any(|f| matches!(f, Effect::ScaleContribution { account, .. } if account == id)));
        for c in &a.policy.contributions {
            let window = if on_unknown_debt(plan, &c.start, &unknown, &mut Vec::new())
                || on_unknown_debt(plan, &c.end, &unknown, &mut Vec::new())
            {
                Err("debt_cleared_date_unknown")
            } else {
                timeline
                    .as_ref()
                    .and_then(|t| Some((t.resolve(plan, &c.start).ok()?, t.resolve(plan, &c.end).ok()?)))
                    .ok_or("dates_unresolved")
            };
            let amount = match &c.rule {
                ContributionRule::FlatAmount { amount, growth } => PlannedAmount::Flat(
                    (first..=last)
                        .map(|year| {
                            let start = YearMonth { year, month: FISCAL_YEAR.start_month }.max(plan.start);
                            let elapsed = plan.start.months_until(start) as f64 / 12.0;
                            (year, amount.max(0.0) * growth_factor(*growth, curve, 0.0, elapsed))
                        })
                        .collect(),
                ),
                ContributionRule::PercentOfEarnings { percent, step_up } => PlannedAmount::Percent {
                    percent: *percent,
                    step_up: *step_up,
                    from: window.map_or(plan.start, |w| w.0),
                },
                ContributionRule::PackMaximum => PlannedAmount::Maximum,
            };
            out.push(Planned { account: id.clone(), window, amount, scaled });
        }
    }
    out
}

/// Whether a boundary falls on the cleared month of a debt in `unknown`, directly or through the
/// events it is anchored on.
fn on_unknown_debt(
    plan: &Plan,
    boundary: &StreamBoundary,
    unknown: &BTreeSet<LiabilityId>,
    seen: &mut Vec<EventId>,
) -> bool {
    match boundary {
        StreamBoundary::DebtCleared(id) => unknown.contains(id),
        StreamBoundary::Event { id, .. } => {
            if seen.contains(id) {
                return false;
            }
            seen.push(id.clone());
            plan.events.iter().filter(|e| e.id == *id).any(|e| {
                on_unknown_debt(plan, &e.start, unknown, seen)
                    || match &e.end {
                        Some(EventEnd::Until(end)) => on_unknown_debt(plan, end, unknown, seen),
                        _ => false,
                    }
            })
        }
        _ => false,
    }
}

/// The `year_to_date` person fact, each missing field as nil.
fn year_to_date_of(g: &schema::Fields) -> YearToDate {
    let n = |name: &str| g.number(name).unwrap_or(0.0);
    YearToDate {
        earnings: n(kinds::YTD_EARNINGS),
        interest: n(kinds::YTD_INTEREST),
        dividends: n(kinds::YTD_DIVIDENDS),
        gains: n(kinds::YTD_GAINS),
        rental: n(kinds::YTD_RENTAL),
        pensions: n(kinds::YTD_PENSIONS),
        benefits: n(kinds::YTD_SOCIAL_SECURITY),
        other: n(kinds::YTD_OTHER),
        tax_paid: n(kinds::YTD_TAX_PAID),
        ira_distributions: n(kinds::YTD_IRA_DISTRIBUTIONS),
        plan_distributions: n(kinds::YTD_PLAN_DISTRIBUTIONS),
        pre_tax_deferrals: n(kinds::YTD_PRE_TAX_DEFERRALS),
        roth_deferrals: n(kinds::YTD_ROTH_DEFERRALS),
        ira_deducted: n(kinds::YTD_IRA_DEDUCTIBLE),
        ira_roth: n(kinds::YTD_ROTH_IRA),
        hsa: n(kinds::YTD_HSA),
    }
}
