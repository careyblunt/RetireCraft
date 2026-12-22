//! The UK country pack (docs/07 §6, Appendix C), from the cited rule specification
//! `docs/rules/uk.md`, which is its source of truth (P4, R21).
//!
//! The skeleton (#74) gives the regions, account and entitlement kinds with their schemas, the
//! built-in figures for 2026/27 and the scheduled changes already in law, the milestones, and the
//! access ages that go with them. Income tax (#75) is in [`income_tax`], pensions (#76) in
//! [`pensions`]; the State Pension and defined benefit schemes (#77) in [`entitlements`], ISAs in
//! [`isas`], the fill targets in [`targets`], and death in [`rules`]. Capital gains tax, the cost
//! basis of a general investment account and property sales (uk.md §14, the rest of #77) are in
//! [`income_tax`] and [`rules`]; annuity purchase (#112) is in [`pensions`].
#![warn(missing_docs)]

pub mod book;
pub mod data;
pub mod defaults;
pub mod entitlements;
pub mod figures;
pub mod income_tax;
pub mod isas;
pub mod kinds;
pub mod milestones;
pub mod pensions;
pub mod rules;
pub mod targets;
pub mod warning_texts;

use retirecraft_core::model::drawdown::{DrawdownPolicy, PhaseRule};
use retirecraft_core::model::event::Effect;
use retirecraft_core::model::plan::{Plan, PlanAccount};
use retirecraft_core::model::policy::{ConversionRule, Escalation};
use retirecraft_core::model::price_level::{PriceCurve, PriceLevel};
use retirecraft_core::model::stream::{StreamBoundary, Who};
use retirecraft_core::{Character, PropertyUse, YearMonth};
use retirecraft_core::{
    ConversionSpec, EntitlementSpec, FieldSet, FiguresSource, FiguresTimeline, FiscalYear, Issue, Jurisdiction,
    KindSpec, Milestone, PackData, RegionSpec, Rules, TargetSpec, Warning,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::data::{check, issue};
use crate::figures::BUILT_IN_YEAR;
pub use crate::figures::{PACK_ID, UkFigures};
use crate::kinds::{
    ACCESS_METHOD, ANNUITY_FALL, DC_WORKPLACE, DEFINED_BENEFIT, DIVIDEND_YIELD, GIA, INTEREST_YIELD,
    LIFETIME_ALLOWANCE_USED, LIFETIME_ISA, MARRIAGE_ALLOWANCE_FROM, RELIEF, SCOTLAND, SIPP,
};
use crate::milestones::{FISCAL, MIN_PENSION_AGE};
use crate::pensions::Method;
use crate::rules::{GiaYields, PensionAccount, People, UkRules};
use std::collections::BTreeMap;

/// The UK pack.
#[derive(Clone, Debug)]
pub struct UkPack {
    regions: Vec<RegionSpec>,
    kinds: Vec<KindSpec>,
    entitlement_kinds: Vec<EntitlementSpec>,
    person_fields: FieldSet,
    dependant_fields: FieldSet,
    scenario_fields: FieldSet,
    figures: UkFigures,
}

impl Default for UkPack {
    fn default() -> Self {
        Self::new()
    }
}

/// The last tax year a plan's figures may be needed for: the year of the latest 121st birthday.
fn horizon(plan: &Plan) -> i32 {
    plan.people.iter().map(|p| p.person.birth.year.saturating_add(121)).max().unwrap_or(plan.start.year)
}

/// Whether the scenario holds frozen thresholds after the freeze in law ends (uk.md §2.12).
fn held_after_freeze(plan: &Plan) -> bool {
    plan.pack.0.get("after_freeze").and_then(Value::as_str) == Some("held")
}

/// The scenario's Marriage Allowance election, if any: the giver's id as entered (uk.md §16.3).
fn marriage_giver(plan: &Plan) -> Option<&str> {
    plan.pack.0.get(MARRIAGE_ALLOWANCE_FROM).and_then(Value::as_str)
}

/// The election as (giver, receiver): the receiver is the other person of a couple.
fn marriage(plan: &Plan) -> Option<(String, String)> {
    let giver = marriage_giver(plan)?;
    let [a, b] = plan.people.as_slice() else { return None };
    let (a, b) = (&a.person.id, &b.person.id);
    if a == giver {
        Some((a.clone(), b.clone()))
    } else if b == giver {
        Some((b.clone(), a.clone()))
    } else {
        None
    }
}

/// The first tax year in which property income is its own class: the year of the scheduled change
/// that sets the property basic rate (uk.md §2.4, §2.12).
fn property_class_from(figs: &FiguresTimeline) -> Option<i32> {
    figs.scheduled.iter().filter(|c| c.figure == "property_basic_rate").map(|c| c.from_tax_year).min()
}

/// Whether the household may live in Scotland in tax year `year` or later (uk.md §2.7, §9 Q3).
/// Dated moves are followed; a move to Scotland on any other boundary counts, since its month is
/// not known before the run.
fn scottish_in_or_after(plan: &Plan, year: i32) -> bool {
    if horizon(plan) < year {
        return false;
    }
    let from = FISCAL.start_of(year);
    let mut dated: Vec<(YearMonth, &str)> = Vec::new();
    for m in &plan.moves {
        match m.from {
            StreamBoundary::Date(when) => dated.push((when, m.region.as_str())),
            StreamBoundary::PlanStart => dated.push((plan.start, m.region.as_str())),
            _ if m.region == SCOTLAND => return true,
            _ => {}
        }
    }
    dated.sort_by_key(|(when, _)| *when);
    let mut region = plan.jurisdiction.region.as_deref();
    for (when, to) in dated {
        // The region held until `when`: Scottish after `from` if it was Scotland and lasted past it.
        if region == Some(SCOTLAND) && when > from {
            return true;
        }
        region = Some(to);
    }
    region == Some(SCOTLAND)
}

/// Whether the plan holds or buys a property that is not the main home: a sale of it is taxed on
/// a gain (uk.md §14.3).
fn has_taxable_property(plan: &Plan) -> bool {
    plan.properties.iter().any(|p| p.usage != PropertyUse::MainHome)
        || plan.events.iter().flat_map(|e| &e.effects).any(
            |effect| matches!(effect, Effect::BuyProperty { property, .. } if property.usage != PropertyUse::MainHome),
        )
}

/// Whether anyone in the plan has pay in the run: an earnings stream of income, or an event's earnings flow or lump sum
/// of income, with something to pay that does not end before the plan starts (#608). Pay that ends at a retirement
/// before the plan starts, or on a date before it, is not pay in the run. Only those two kinds of end are treated as
/// past; any other end counts as still running, which errs towards warning. An expense is never pay, whatever
/// character it is stored with.
fn has_pay(plan: &Plan) -> bool {
    use retirecraft_core::model::event::Effect;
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

/// Whether any income in the plan is rent: a stream, or an event's flow or lump sum (uk.md §2.4).
fn has_rental(plan: &Plan) -> bool {
    plan.streams.iter().any(|s| s.character == Character::Rental)
        || plan.events.iter().flat_map(|e| &e.effects).any(|effect| match effect {
            Effect::Flow { character, .. } | Effect::LumpSum { character, .. } => *character == Character::Rental,
            _ => false,
        })
}

/// The standard lifetime allowance immediately before 6 April 2024, at which a share of it used is
/// turned into an amount (uk.md §3.3; FA 2024 Sch 9 para 129(4A); FA 2004 s.219(4)-(5)). Fixed by
/// that date, so not a yearly figure a user can override.
const STANDARD_LIFETIME_ALLOWANCE: f64 = 1_073_100.0;

/// A number from pack data, if present and finite.
fn number(data: &PackData, field: &str) -> Option<f64> {
    data.0.get(field).and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// Each workplace pension and SIPP: how money comes out (uk.md §3.5) and the share of the latest observed balance already in drawdown (§3.2; seam
/// walk-through S4).
fn pension_accounts(plan: &Plan) -> BTreeMap<String, PensionAccount> {
    plan.accounts
        .iter()
        .filter(|a| matches!(a.account.kind.as_str(), DC_WORKPLACE | SIPP))
        .map(|a| {
            // Not entered, drawdown: the stated default (§23.2), which `run_warnings` names.
            let method = match a.policy.pack.0.get(ACCESS_METHOD).and_then(Value::as_str) {
                Some("ufpls") => Method::Ufpls,
                _ => Method::Drawdown,
            };
            let balance = a.account.observations.iter().max_by_key(|o| o.as_of).map_or(0.0, |o| o.balance);
            let crystallised = number(&a.account.pack, "crystallised").unwrap_or(0.0).max(0.0);
            let drawdown_share =
                if balance > 0.0 && balance.is_finite() { (crystallised / balance).clamp(0.0, 1.0) } else { 0.0 };
            (a.account.id.clone(), PensionAccount { method, drawdown_share, annuity_fall: annuity_fall(a) })
        })
        .collect()
}

/// How far a price-linked annuity bought from the pension can fall, where entered (uk.md §3.6).
fn annuity_fall(a: &PlanAccount) -> Option<pensions::PriceFall> {
    a.policy.pack.0.get(ANNUITY_FALL).and_then(Value::as_str).and_then(pensions::PriceFall::from_code)
}

/// What each general investment account pays out, from the scenario's yields; one not entered is
/// nil (uk.md §14.2).
fn gia_yields(plan: &Plan) -> BTreeMap<String, GiaYields> {
    plan.accounts
        .iter()
        .filter(|a| a.account.kind == GIA)
        .map(|a| {
            let read = |field| number(&a.policy.pack, field).unwrap_or(0.0).clamp(0.0, 1.0);
            (a.account.id.clone(), GiaYields { dividend: read(DIVIDEND_YIELD), interest: read(INTEREST_YIELD) })
        })
        .collect()
}

/// When a Lifetime ISA that holds nothing at the plan's start first takes a payment, against its
/// holder's 40th birthday month (uk.md §13.3 [S92]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LisaFirstPayment {
    /// Not a Lifetime ISA, not empty, no payments, or a payment before 40.
    Allowed,
    /// Every planned payment is on or after the 40th birthday month.
    AtOrAfter40,
    /// None is known to be before 40, and some payment's month rests on the timeline: an
    /// employer's contributions, a boundary such as retirement or a milestone, or regular
    /// contributions an event scales, which a pause could move to 40 or later.
    Unknown,
}

fn lisa_first_payment(plan: &Plan, a: &PlanAccount) -> LisaFirstPayment {
    if a.account.kind != LIFETIME_ISA {
        return LisaFirstPayment::Allowed;
    }
    let Some(person) = plan.people.iter().find(|p| p.person.id == a.account.owner) else {
        return LisaFirstPayment::Allowed;
    };
    let balance = a.account.observations.iter().filter(|o| o.as_of <= plan.start).max_by_key(|o| o.as_of);
    let Some(forty) = person.person.birth.month_reaching_age(40) else { return LisaFirstPayment::Allowed };
    if balance.is_some_and(|o| o.balance > 0.0) {
        return LisaFirstPayment::Allowed;
    }
    let month_of = |b: &StreamBoundary| match b {
        StreamBoundary::PlanStart => Some(plan.start),
        StreamBoundary::Date(m) => Some((*m).max(plan.start)),
        StreamBoundary::AtAge(Who::Person(who), age) if *who == a.account.owner => {
            person.person.birth.month_reaching_age(*age).map(|m| m.max(plan.start))
        }
        _ => None,
    };
    // An event that scales this account's contributions may pause them, so their first payment
    // is known only on the timeline.
    let scaled = plan
        .events
        .iter()
        .flat_map(|e| &e.effects)
        .any(|f| matches!(f, Effect::ScaleContribution { account, .. } if *account == a.account.id));
    let starts: Vec<Option<YearMonth>> = a
        .policy
        .contributions
        .iter()
        .map(|c| if scaled { None } else { month_of(&c.start) })
        .chain(a.policy.one_time.iter().map(|o| month_of(&o.date)))
        .chain(a.policy.employer.iter().map(|_| None))
        .collect();
    if starts.is_empty() || starts.iter().flatten().any(|m| *m < forty) {
        LisaFirstPayment::Allowed
    } else if starts.iter().any(Option::is_none) {
        LisaFirstPayment::Unknown
    } else {
        LisaFirstPayment::AtOrAfter40
    }
}

/// Whether the plan is ever in Scotland (uk.md §2.7).
fn ever_scottish(plan: &Plan) -> bool {
    plan.jurisdiction.region.as_deref() == Some(SCOTLAND) || plan.moves.iter().any(|m| m.region == SCOTLAND)
}

impl UkPack {
    /// The pack.
    pub fn new() -> Self {
        Self {
            regions: kinds::regions(),
            kinds: kinds::kind_specs(),
            entitlement_kinds: kinds::entitlement_specs(),
            person_fields: kinds::person_fields(),
            dependant_fields: FieldSet::default(),
            scenario_fields: kinds::scenario_fields(),
            figures: UkFigures::new(),
        }
    }

    fn region_issue(&self, region: Option<&str>, path: &str) -> Option<Issue> {
        match region {
            None => Some(issue(
                "region_missing",
                path,
                "Choose where the household lives: England, Wales, Northern Ireland or Scotland".to_owned(),
            )),
            Some(r) if !self.regions.iter().any(|spec| spec.id == r) => {
                Some(issue("unknown_region", path, format!("`{r}` is not a UK region: use eng, wls, nir or sct")))
            }
            Some(_) => None,
        }
    }

    /// Every problem with the plan's pack data and figures (R2).
    fn problems(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
        let mut issues = Vec::new();
        if plan.jurisdiction.pack != PACK_ID {
            issues.push(issue("wrong_pack", "jurisdiction.pack", "This plan is for another pack".to_owned()));
        }
        // uk.md §2.2, §2.7: the region decides whether Scottish rates apply.
        issues.extend(self.region_issue(plan.jurisdiction.region.as_deref(), "jurisdiction.region"));
        for (i, m) in plan.moves.iter().enumerate() {
            issues.extend(self.region_issue(Some(&m.region), &format!("moves[{i}].region")));
        }
        issues.extend(check(&plan.pack, &self.scenario_fields, "pack"));
        // uk.md §16.3: Marriage Allowance passes between the two people of a couple.
        if let Some(giver) = marriage_giver(plan) {
            let path = format!("pack.{MARRIAGE_ALLOWANCE_FROM}");
            if plan.people.len() != 2 {
                let message = "Marriage Allowance needs a couple: the household must have two people".to_owned();
                issues.push(issue("marriage_allowance_needs_a_couple", &path, message));
            } else if !plan.people.iter().any(|p| p.person.id == giver) {
                let message = format!("`{giver}` is not a person in the household");
                issues.push(issue("marriage_allowance_unknown_person", &path, message));
            }
        }
        for (i, p) in plan.people.iter().enumerate() {
            issues.extend(check(&p.person.pack, &self.person_fields, &format!("people[{i}].person.pack")));
        }
        for (i, d) in plan.dependants.iter().enumerate() {
            issues.extend(check(&d.pack, &self.dependant_fields, &format!("dependants[{i}].pack")));
        }
        let property_fields = FieldSet { fields: self.property_schema() };
        for (i, p) in plan.properties.iter().enumerate() {
            issues.extend(check(&p.pack, &property_fields, &format!("properties[{i}].pack")));
        }
        for (at, pack) in retirecraft_core::model::plan::bought_property_facts(plan) {
            issues.extend(check(pack, &property_fields, &at));
        }
        for (i, a) in plan.accounts.iter().enumerate() {
            let at = format!("accounts[{i}]");
            match self.kinds.iter().find(|k| k.id == a.account.kind) {
                None => {
                    issues.push(issue("unknown_kind", &format!("{at}.account.kind"), "Unknown account kind".to_owned()))
                }
                Some(kind) => {
                    if kind.role != a.account.role {
                        let message = "The role does not match the account kind".to_owned();
                        issues.push(issue("wrong_role", &format!("{at}.account.role"), message));
                    }
                    issues.extend(check(&a.account.pack, &kind.fields, &format!("{at}.account.pack")));
                    issues.extend(check(&a.policy.pack, &kind.policy_fields, &format!("{at}.policy.pack")));
                }
            }
        }
        for (i, e) in plan.entitlements.iter().enumerate() {
            let at = format!("entitlements[{i}]");
            match self.entitlement_kinds.iter().find(|k| k.id == e.entitlement.kind) {
                None => issues.push(issue(
                    "unknown_entitlement_kind",
                    &format!("{at}.entitlement.kind"),
                    "Unknown entitlement kind".to_owned(),
                )),
                Some(kind) => {
                    issues.extend(check(&e.entitlement.pack, &kind.fields, &format!("{at}.entitlement.pack")));
                    issues.extend(check(&e.policy.pack, &kind.policy_fields, &format!("{at}.policy.pack")));
                }
            }
        }
        match Book::new(figs, |_| 1.0, false, plan.start.year) {
            Err(found) => issues.extend(found),
            // uk.md §11.3, §12.4, §12.5: what the law refuses in the entitlements.
            Ok(_) => issues.extend(entitlements::problems(plan, &Self::age_book(plan, figs))),
        }
        issues.extend(Self::lisa_problems(plan));
        issues.extend(Self::tax_free_only_problems(plan));
        issues.extend(Self::scottish_target_problems(plan));
        issues
    }

    /// A Lifetime ISA that holds nothing at the plan's start and whose first planned payment is on
    /// or after its holder's 40th birthday month: the first payment must be made before 40
    /// (uk.md §13.3 [S92]), so it can't be opened. Where the first payment can't be placed
    /// without the timeline, `run_warnings` says so instead.
    fn lisa_problems(plan: &Plan) -> Vec<Issue> {
        let mut issues = Vec::new();
        for (i, a) in plan.accounts.iter().enumerate() {
            if lisa_first_payment(plan, a) == LisaFirstPayment::AtOrAfter40 {
                issues.push(issue(
                    "lifetime_isa_opened_after_40",
                    &format!("accounts[{i}].account"),
                    "A Lifetime ISA needs its first payment before its holder is 40".to_owned(),
                ));
            }
        }
        issues
    }

    /// uk.md §19: a Scottish target needs a Scottish taxpayer in some period of the plan.
    fn scottish_target_problems(plan: &Plan) -> Vec<Issue> {
        if ever_scottish(plan) {
            return Vec::new();
        }
        let mut rules = Vec::new();
        if let DrawdownPolicy::Phased(phases) = &plan.drawdown {
            for (i, phase) in phases.iter().enumerate() {
                if let PhaseRule::FillTarget { target, .. } = &phase.rule {
                    rules.push((format!("drawdown.phases[{i}].rule"), target));
                }
            }
        }
        for (i, c) in plan.conversions.iter().enumerate() {
            if let ConversionRule::FillTarget { target, .. } = &c.rule {
                rules.push((format!("conversions[{i}].rule"), target));
            }
        }
        rules
            .into_iter()
            .filter(|(_, target)| targets::is_scottish(target))
            .map(|(path, target)| {
                let message = format!("`{target}` applies only to a Scottish taxpayer, and no one in this plan is one");
                issue("scottish_target_not_scottish_taxpayer", &path, message)
            })
            .collect()
    }

    /// A phase that fills `uk.tax_free_only` from a pension taken as uncrystallised funds pension
    /// lump sums: a quarter of each is tax-free and the rest taxable, so no withdrawal is tax-free
    /// only (uk.md §3.5, §19; seam walk-through S7).
    fn tax_free_only_problems(plan: &Plan) -> Vec<Issue> {
        let DrawdownPolicy::Phased(phases) = &plan.drawdown else { return Vec::new() };
        let mut issues = Vec::new();
        for (i, phase) in phases.iter().enumerate() {
            let PhaseRule::FillTarget { target, person } = &phase.rule else { continue };
            if target != targets::TAX_FREE_ONLY {
                continue;
            }
            for a in plan.accounts.iter().filter(|a| matches!(a.account.kind.as_str(), DC_WORKPLACE | SIPP)) {
                let ufpls = a.policy.pack.0.get(ACCESS_METHOD).and_then(Value::as_str) == Some("ufpls");
                if ufpls && person.as_ref().is_none_or(|p| *p == a.account.owner) {
                    issues.push(issue(
                        "tax_free_only_with_ufpls",
                        &format!("drawdown.phases[{i}].rule"),
                        format!(
                            "`{}` pays uncrystallised funds pension lump sums, which are never tax-free only",
                            a.account.id
                        ),
                    ));
                }
            }
        }
        issues
    }

    /// The figures of each tax year with no price growth: enough for the ages, which are never
    /// indexed.
    fn age_book(plan: &Plan, figs: &FiguresTimeline) -> Book {
        Book::new(figs, |_| 1.0, true, horizon(plan)).unwrap_or_default()
    }

    /// What the skeleton does not compute, said once for the run (AGENTS.md rule 15).
    fn run_warnings(plan: &Plan, figs: &FiguresTimeline, milestones: &[Milestone]) -> Vec<Warning> {
        let warning = |code, person, data| Warning { code, period: None, person, account: None, data };
        // The data holds codes, not English, so a catalogue can name each part (R14).
        let mut out = Vec::new();
        // A general investment account's interest and dividends while invested are taxed from the
        // yields the scenario enters; a yield not entered is nil, and each account says which
        // (uk.md §14.2).
        for a in plan.accounts.iter().filter(|a| a.account.kind == GIA) {
            let missing: Vec<&str> = [DIVIDEND_YIELD, INTEREST_YIELD]
                .into_iter()
                .filter(|field| number(&a.policy.pack, field).is_none())
                .collect();
            if !missing.is_empty() {
                out.push(Warning {
                    account: Some(a.account.id.clone()),
                    ..warning("uk.gia_yield_not_entered", None, json!({ "not_entered": missing }))
                });
            }
        }
        // uk.md §14.2, §8 S12: after a death the survivor's inherited share of a property that is
        // not the main home is at market value and their own share at cost, but the plan holds
        // one cost basis for the whole property, so a later sale's gain is overstated.
        if plan.people.len() > 1 && has_taxable_property(plan) {
            out.push(warning("uk.property_basis_at_death_not_split", None, json!({})));
        }
        // #608: National Insurance on pay is not modelled; modelling it is #609.
        if has_pay(plan) {
            out.push(warning("uk.pay_tax_not_modelled", None, json!({ "not_computed": ["national_insurance"] })));
        }
        // docs/07 §7.7: a first period shorter than a tax year gets the bands, allowances and
        // limits scaled by its share of the year; year-to-date facts are not read yet.
        if plan.start.month != FISCAL.start_month {
            out.push(warning("uk.stub_year_prorated", None, json!({ "start": plan.start })));
        }
        if ever_scottish(plan) && horizon(plan) > BUILT_IN_YEAR {
            // uk.md §2.7, §9 Q4: later Scottish bands are not published; the pack holds some and
            // indexes the rest.
            out.push(warning(
                "uk.scottish_bands_not_published",
                None,
                json!({ "from_tax_year": BUILT_IN_YEAR.saturating_add(1) }),
            ));
        }
        // §9 Q3: a Scottish taxpayer's rental income stays at Scottish rates once property income
        // is its own class, which commencement regulations may change.
        if let Some(from) = property_class_from(figs)
            && scottish_in_or_after(plan, from)
            && has_rental(plan)
        {
            out.push(warning("uk.scottish_property_rates_unsettled", None, json!({ "from_tax_year": from })));
        }
        // uk.md §3.6: a price-linked annuity whose fall isn't entered is taken to trigger the MPAA
        // (AGENTS.md rule 15), and the pack says so.
        for a in plan.accounts.iter().filter(|a| matches!(a.account.kind.as_str(), DC_WORKPLACE | SIPP)) {
            let fall = annuity_fall(a);
            let price_linked =
                plan.annuities.iter().any(|e| e.from == a.account.id && e.escalation == Escalation::Inflation);
            if fall.is_none() && price_linked {
                out.push(Warning {
                    account: Some(a.account.id.clone()),
                    ..warning("uk.annuity_fall_not_entered", Some(a.account.owner.clone()), json!({}))
                });
            }
        }
        // uk.md §23.1, §23.2: a pension whose access method or relief method isn't entered takes the
        // stated default, drawdown or relief at source, and the pack says so (AGENTS.md rule 15). A
        // SIPP always takes relief at source, so only a workplace pension has a relief method, and it
        // is said only where the member pays in: the method gives relief on the member's own
        // contributions, and no event adds any. Whether the run will take money from a pot is for
        // the solver to find later, so the access method is said wherever it isn't entered.
        for a in plan.accounts.iter().filter(|a| matches!(a.account.kind.as_str(), DC_WORKPLACE | SIPP)) {
            let not_entered = |data: &PackData, field| data.0.get(field).and_then(Value::as_str).is_none();
            let owner = Some(a.account.owner.clone());
            if not_entered(&a.policy.pack, ACCESS_METHOD) {
                out.push(Warning {
                    account: Some(a.account.id.clone()),
                    ..warning("uk.access_method_not_entered", owner.clone(), json!({}))
                });
            }
            let pays_in = !a.policy.contributions.is_empty() || !a.policy.one_time.is_empty();
            if a.account.kind == DC_WORKPLACE && pays_in && not_entered(&a.account.pack, RELIEF) {
                out.push(Warning {
                    account: Some(a.account.id.clone()),
                    ..warning("uk.relief_not_entered", owner, json!({}))
                });
            }
        }
        // R18: the scenario assumes frozen thresholds stay frozen after the freeze in law ends
        // (uk.md §2.12).
        if held_after_freeze(plan) {
            out.push(warning("uk.thresholds_held_after_freeze", None, json!({})));
        }
        // uk.md §13.3 [S92]: an empty Lifetime ISA whose first payment the pack can't place
        // without the timeline, so can't tell whether it comes before its holder is 40.
        for a in plan.accounts.iter().filter(|a| lisa_first_payment(plan, a) == LisaFirstPayment::Unknown) {
            out.push(Warning {
                account: Some(a.account.id.clone()),
                ..warning("uk.lifetime_isa_first_payment_unknown", Some(a.account.owner.clone()), json!({}))
            });
        }
        // uk.md §3.1, §9 Q7: someone aged 55 or 56 on 6 April 2028.
        for m in milestones.iter().filter(|m| m.code == MIN_PENSION_AGE && !m.changes.is_empty()) {
            out.push(warning(
                "uk.nmpa_transition_unsettled",
                Some(m.who.clone()),
                json!({ "closes": m.changes.first().map(|c| c.when.to_string()) }),
            ));
        }
        out
    }
}

impl Jurisdiction for UkPack {
    fn id(&self) -> &'static str {
        PACK_ID
    }

    fn warning_texts(&self) -> &'static [retirecraft_core::WarningText] {
        warning_texts::WARNING_TEXTS
    }

    fn role_names(&self) -> &'static [(retirecraft_core::model::account::Role, &'static str)] {
        kinds::ROLE_NAMES
    }

    /// The tax-free share of a pension can be taken first, which `annuity_purchase` is told by `tax_free_first`.
    fn annuity_tax_free_share(&self) -> bool {
        true
    }

    fn regions(&self) -> &[RegionSpec] {
        &self.regions
    }

    /// Pounds sterling.
    fn currency(&self) -> &'static str {
        "GBP"
    }

    /// 6 April to 5 April, modelled as April to March (uk.md §1).
    fn fiscal_year(&self) -> FiscalYear {
        FISCAL
    }

    /// "2026/27" (uk.md §1; docs/07 §5.1).
    fn tax_year_label(&self, start_year: i32) -> String {
        format!("{start_year}/{:02}", start_year.saturating_add(1).rem_euclid(100))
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

    /// Empty at 1.0 (docs/07 §5.8).
    fn dependant_fields(&self) -> &FieldSet {
        &self.dependant_fields
    }

    /// What `Rules::targets` gives, from the same function (#106; uk.md §19).
    fn targets(&self, _tax_year: i32) -> Vec<TargetSpec> {
        targets::specs()
    }

    /// The pairs `Rules::conversions` gives, from the same function (#106).
    fn conversion_pairs(&self, _tax_year: i32) -> Vec<ConversionSpec> {
        rules::conversion_pairs()
    }

    fn milestones(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Milestone> {
        milestones::milestones(plan, &Self::age_book(plan, figs))
    }

    fn scenario_fields(&self) -> &FieldSet {
        &self.scenario_fields
    }

    fn figures(&self) -> &dyn FiguresSource {
        &self.figures
    }

    fn validate(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
        self.problems(plan, figs)
    }

    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>> {
        let issues = self.problems(plan, figs);
        if !issues.is_empty() {
            return Err(issues);
        }
        let curve = PriceCurve::new(prices, FISCAL);
        let book = Book::new(
            figs,
            |year| curve.over_fiscal_years(year.saturating_sub(1), year),
            held_after_freeze(plan),
            horizon(plan),
        )?;
        let used = |field: &str| -> BTreeMap<String, f64> {
            plan.people.iter().filter_map(|p| Some((p.person.id.clone(), number(&p.person.pack, field)?))).collect()
        };
        // uk.md §3.3 [S42, S43, S127]: the standard transitional rule (FA 2024 Sch 9 para 125,
        // para 128(3)(b), (5)(b)) counts 25% of the lifetime allowance used before 6 April 2024 as
        // already used of each allowance; what is left is never below nil (`UkRules::left`). The form
        // takes the share of the lifetime allowance used, turned into an amount at the standard
        // lifetime allowance immediately before 6 April 2024 (para 129(4A); FA 2004 s.219(4)-(5)
        // [S128]; PTM174200, "Justin" [S43]). For the LSDBA the share is 100% instead once the
        // amount used is at least the lifetime allowance (para 128(6)(a)(zi)).
        let pre_2024 = used(LIFETIME_ALLOWANCE_USED);
        let seed = |field: &str, lsdba: bool| -> BTreeMap<String, f64> {
            let mut out = used(field);
            for (person, share) in &pre_2024 {
                let share = share.max(0.0);
                let rate = if lsdba && share >= 1.0 { 1.0 } else { 0.25 };
                *out.entry(person.clone()).or_insert(0.0) += rate * share * STANDARD_LIFETIME_ALLOWANCE;
            }
            out
        };
        let people = People {
            retirements: plan.people.iter().map(|p| (p.person.id.clone(), p.policy.retirement)).collect(),
            lsa_used: seed("lump_sum_allowance_used", false),
            lsdba_used: seed("lump_sum_and_death_benefit_allowance_used", true),
            mpaa_triggered: plan
                .people
                .iter()
                .filter_map(|p| {
                    let month = p.person.pack.0.get("mpaa_triggered")?;
                    Some((p.person.id.clone(), serde_json::from_value::<YearMonth>(month.clone()).ok()?))
                })
                .collect(),
            db_members: plan
                .entitlements
                .iter()
                .filter(|e| e.entitlement.kind == DEFINED_BENEFIT)
                .map(|e| e.entitlement.owner.clone())
                .collect(),
            births: plan.people.iter().map(|p| (p.person.id.clone(), p.person.birth)).collect(),
            deaths: plan
                .people
                .iter()
                .filter_map(|p| {
                    Some((p.person.id.clone(), p.person.birth.month_reaching_age(p.policy.life_expectancy_age)?))
                })
                .collect(),
            marriage: marriage(plan),
        };
        // uk.md §11, §12: the entitlements as streams and lump sums, after the run's warnings.
        let mut entitlements = entitlements::build(plan, &book, &curve);
        let mut warnings = Self::run_warnings(plan, figs, &milestones::milestones(plan, &book));
        warnings.append(&mut entitlements.warnings);
        entitlements.warnings = warnings;
        Ok(Box::new(UkRules::new(
            book,
            people,
            pension_accounts(plan),
            gia_yields(plan),
            entitlements,
            targets::scottish_fills(plan),
        )))
    }
}
