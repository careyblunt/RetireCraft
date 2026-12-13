//! The State Pension (uk.md §11) and defined benefit schemes (§12) turned into streams and
//! one-time lump sums, once for the run (docs/07 §6.1 `entitlement_streams`). The arithmetic the
//! law sets is in small pure functions here so tests can check each against its source; the
//! streams then carry it into the core's run.

use retirecraft_core::model::plan::{Plan, PlanEntitlement};
use retirecraft_core::model::price_level::PriceCurve;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, growth_factor,
};
use retirecraft_core::time::days_in_month;
use retirecraft_core::{
    Character, Date, EntitlementLump, EntitlementOutput, Issue, PackData, PersonId, Warning, YearMonth,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::data::issue;
use crate::kinds::{DEFINED_BENEFIT, STATE_PENSION};
use crate::milestones::{FISCAL, STATE_PENSION_AGE, pension_open, state_pension_age};

/// The tag of a defined benefit commutation lump sum (uk.md §12.4), for
/// `characterise_entitlement_lump`.
pub const DB_LUMP_SUM: &str = "uk.db_commutation";

/// Weeks in the model's year: the State Pension is paid weekly, and the model takes a year as 52
/// weeks (uk.md §11.1: gov.uk's 52 weeks of arrears are £241.30 × 52 [S80]).
pub const WEEKS_A_YEAR: f64 = 52.0;

/// The valuation factor in the applicable amount for a DB arrangement (uk.md §12.4; FA 2004
/// Sch.29 para 2C [S49]): (A + 20 × C − D) / 4.
const VALUATION_FACTOR: f64 = 20.0;

/// The new State Pension a week for `years` qualifying years, all from 6 April 2016, at the full
/// rate `full` (uk.md §11.1; Pensions Act 2014 s.2(3), s.3(2), s.4(2) [S76], reg 13 [S79]): nil
/// for fewer than 10, (N / 35) of the full rate from 10 to 34, the full rate from 35.
pub fn new_state_pension_weekly(years: u32, full: f64) -> f64 {
    match years {
        0..10 => 0.0,
        10..35 => f64::from(years) / 35.0 * full,
        _ => full,
    }
}

/// Whole days from `from` to the first day of `to`, counted with the core's calendar; negative
/// when the first of `to` is before `from`.
fn days_to_first_of(from: Date, to: YearMonth) -> i64 {
    let start = from.year_month();
    if to <= start {
        // The first of `to` is on or before `from`: count backwards.
        let mut days = -(i64::from(from.day) - 1);
        let mut month = start;
        while month > to {
            month = month.add_months(-1);
            days -= i64::from(days_in_month(month.year, month.month).unwrap_or(30));
        }
        return days;
    }
    let mut days = i64::from(days_in_month(start.year, start.month).unwrap_or(30)) - i64::from(from.day) + 1;
    let mut month = start.add_months(1);
    while month < to {
        days += i64::from(days_in_month(month.year, month.month).unwrap_or(30));
        month = month.add_months(1);
    }
    days
}

/// Whole weeks of deferral from State Pension age on `spa` to a claim in `claim` (uk.md §11.3, §9
/// Q22: whole weeks from the State Pension age date to the first day of the claim month). Never
/// negative.
pub fn deferral_weeks(spa: Date, claim: YearMonth) -> u32 {
    u32::try_from(days_to_first_of(spa, claim).max(0) / 7).unwrap_or(u32::MAX)
}

/// The increment for `weeks` whole weeks of deferral, as a share of the weekly rate (uk.md §11.3):
/// 1/9 of 1% a week [S79 reg 10; S78 s.17(3)-(5)], so `weeks` / 900. Nothing when it would be less
/// than 1% of the weekly rate [S78 s.17(2)], which is fewer than 9 weeks.
pub fn deferral_increment(weeks: u32) -> f64 {
    if weeks < 9 { 0.0 } else { f64::from(weeks) / 900.0 }
}

/// The largest tax-free lump sum from a DB pension of `pension` a year before commutation, at a
/// commutation factor of `factor` pounds of lump sum for each £1 a year given up, with `bridging`
/// a year of bridging pension that is not commuted and is in C (uk.md §12.4 [S49]): 20 f (g + b)
/// / (20 + 3 f). Never more than giving up the whole pension, f g. Nil without a factor.
pub fn commutation_maximum(factor: f64, pension: f64, bridging: f64) -> f64 {
    if factor > 0.0 && pension > 0.0 {
        let in_c = pension + bridging.max(0.0);
        (VALUATION_FACTOR * factor * in_c / (VALUATION_FACTOR + 3.0 * factor)).min(factor * pension)
    } else {
        0.0
    }
}

/// The yearly limit on a bridging pension's step-down: 200% of the full rate of the State Pension
/// (uk.md §12.5 [S88]), a year taken as 52 weeks. Derived from the full rate, not a figure of its
/// own.
pub fn bridging_limit(full_weekly: f64) -> f64 {
    2.0 * full_weekly * WEEKS_A_YEAR
}

fn number(data: &PackData, field: &str) -> Option<f64> {
    data.0.get(field).and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn text<'a>(data: &'a PackData, field: &str) -> Option<&'a str> {
    data.0.get(field).and_then(Value::as_str)
}

fn month(data: &PackData, field: &str) -> Option<YearMonth> {
    serde_json::from_value(data.0.get(field)?.clone()).ok()
}

/// How a stream rises from a choice of `prices`, `fixed` (with the rate in `rate_field`) or `none`
/// (uk.md §11.4, §12.2, §12.3; §9 Q23, Q24: the user enters the rate; no statutory minimum and no
/// triple lock at 1.0). Not entered, it rises with inflation, the stated default (§23.3, §23.4),
/// and the second value is false so the caller can say so.
fn growth(data: &PackData, field: &str, rate_field: &str) -> (GrowthRule, bool) {
    match text(data, field) {
        None => (WITH_INFLATION, false),
        Some("prices") => (WITH_INFLATION, true),
        Some("fixed") => (GrowthRule::Fixed(number(data, rate_field).unwrap_or(0.0)), true),
        Some(_) => (GrowthRule::None, true),
    }
}

/// "With inflation" for the State Pension's uprating and a DB pension's revaluation and
/// indexation: each year's rate is the plan's inflation, never below zero, so a year of falling
/// prices leaves the amount level rather than cutting it (uk.md §23.3, §23.4).
const WITH_INFLATION: GrowthRule = GrowthRule::Inflation { floor: Some(0.0), cap: None };

/// Prices with no floor or cap: protected payments and deferral increments rise with CPI (uk.md
/// §11.1, §11.3, §11.4 [S71; S72; S80]).
const PRICES: GrowthRule = GrowthRule::Inflation { floor: None, cap: None };

/// Years from `from` to `to`, never negative, as the core measures stream growth.
fn years_between(from: YearMonth, to: YearMonth) -> f64 {
    from.months_until(to).max(0) as f64 / 12.0
}

fn birth_of(plan: &Plan, who: &PersonId) -> Option<Date> {
    plan.people.iter().find(|p| p.person.id == *who).map(|p| p.person.birth)
}

fn income(id: String, name: String, owner: &PersonId, annual: f64, start: StreamBoundary) -> CashFlowStream {
    CashFlowStream {
        id,
        name,
        owner: Some(owner.clone()),
        direction: StreamDirection::Income,
        annual_amount: annual,
        start,
        end: StreamBoundary::AtDeath(owner.clone()),
        growth: GrowthRule::None,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::StatePension,
        class: SpendingClass::Essential,
    }
}

fn warn(code: &'static str, owner: &PersonId, data: Value) -> Warning {
    Warning { code, period: None, person: Some(owner.clone()), account: None, data }
}

/// The plan's entitlements as streams and lump sums, with what the pack had to simplify.
pub fn build(plan: &Plan, book: &Book, curve: &PriceCurve) -> EntitlementOutput {
    let mut out = EntitlementOutput::default();
    for e in &plan.entitlements {
        match e.entitlement.kind.as_str() {
            STATE_PENSION => state_pension(plan, book, curve, e, &mut out),
            DEFINED_BENEFIT => defined_benefit(plan, curve, e, &mut out),
            _ => {}
        }
    }
    out
}

/// The full rate a week in the plan's first tax year (uk.md §11.1), in the money of the plan's
/// start.
fn full_rate(plan: &Plan, book: &Book) -> f64 {
    book.get(FISCAL.tax_year_of(plan.start), "state_pension_full_weekly").unwrap_or(0.0)
}

/// The State Pension (uk.md §11): the weekly amount in today's money from a forecast, qualifying
/// years or the amount in payment (§11.1, §11.5, §11.6), as a yearly stream of 52 weeks from the
/// claim, uprated by the scenario's assumption (§11.4); a protected payment and any deferral
/// increment as streams of their own that rise with prices (§11.1, §11.3). The person's own: it
/// stops at death, with nothing for a survivor (§11.7).
fn state_pension(plan: &Plan, book: &Book, curve: &PriceCurve, e: &PlanEntitlement, out: &mut EntitlementOutput) {
    let ent = &e.entitlement;
    let owner = &ent.owner;
    let facts = &ent.pack;
    let (uprating, entered) = growth(&e.policy.pack, "uprating", "uprating_rate");
    if !entered {
        out.warnings.push(warn("uk.uprating_not_entered", owner, json!({ "entitlement": ent.id })));
    }
    let claim = month(&e.policy.pack, "claim");
    let basis = text(facts, "basis").unwrap_or("forecast");
    let weekly = match basis {
        "qualifying_years" => {
            let whole = |f| number(facts, f).map_or(0, |n| n.max(0.0).min(f64::from(u32::MAX)) as u32);
            let years = whole("qualifying_years").saturating_add(whole("further_years"));
            if years < 10 {
                out.warnings.push(warn(
                    "uk.state_pension_too_few_years",
                    owner,
                    json!({ "entitlement": ent.id, "qualifying_years": years, "minimum": 10 }),
                ));
            }
            new_state_pension_weekly(years, full_rate(plan, book))
        }
        "in_payment" => number(facts, "weekly_in_payment").unwrap_or(0.0),
        _ => number(facts, "weekly_forecast").unwrap_or(0.0),
    };
    let protected = number(facts, "protected_payment").unwrap_or(0.0).max(0.0);

    // When it starts: already in payment, at State Pension age (§11.2), or at a later claim
    // (§11.3), with the whole weeks of deferral that gives.
    let spa = birth_of(plan, owner).and_then(state_pension_age);
    let (start, weeks) = if basis == "in_payment" {
        if claim.is_some() {
            out.warnings.push(warn("uk.state_pension_claim_ignored", owner, json!({ "entitlement": ent.id })));
        }
        (StreamBoundary::PlanStart, 0)
    } else {
        match (claim, spa) {
            (None, _) => (StreamBoundary::Milestone { who: owner.clone(), code: STATE_PENSION_AGE.to_owned() }, 0),
            (Some(c), Some(spa)) => (StreamBoundary::Date(c), deferral_weeks(spa, c)),
            (Some(c), None) => {
                // Born before 6 October 1954: State Pension age was reached under rules uk.md
                // did not read (§11.2), so the weeks deferred are not known.
                out.warnings.push(warn(
                    "uk.state_pension_deferral_not_computed",
                    owner,
                    json!({ "entitlement": ent.id }),
                ));
                (StreamBoundary::Date(c), 0)
            }
        }
    };

    if weekly > 0.0 {
        let mut base = income(ent.id.clone(), ent.name.clone(), owner, weekly * WEEKS_A_YEAR, start.clone());
        base.growth = uprating;
        out.streams.push(base);
    }
    if protected > 0.0 {
        let mut stream = income(
            format!("{}.protected", ent.id),
            format!("{} (protected payment)", ent.name),
            owner,
            0.0,
            start.clone(),
        );
        stream.annual_amount = protected * WEEKS_A_YEAR;
        stream.growth = PRICES;
        out.streams.push(stream);
    }
    let increment = deferral_increment(weeks);
    if let (true, Some(c)) = (increment > 0.0 && weekly + protected > 0.0, claim) {
        // §11.3: the increment is a share of the whole weekly rate the person would otherwise have
        // had at the claim [S78 s.17(4)]: the base uprated as assumed and the protected payment
        // uprated by prices, each to then; after it, it rises with prices [S72; S80].
        let years = years_between(plan.start, c);
        let rate_at_claim =
            weekly * growth_factor(uprating, curve, 0.0, years) + protected * growth_factor(PRICES, curve, 0.0, years);
        let mut stream = income(
            format!("{}.deferral", ent.id),
            format!("{} (deferral increase)", ent.name),
            owner,
            increment * rate_at_claim * WEEKS_A_YEAR,
            StreamBoundary::Date(c),
        );
        stream.kind = StreamKind::DefinedBenefit;
        stream.growth = PRICES;
        out.streams.push(stream);
    }
}

/// A defined benefit pension (uk.md §12): the yearly pension entered in today's money, revalued
/// to its start at the rate the user enters (§12.2, §9 Q24), less any pension given up for a
/// tax-free lump sum within the permitted maximum (§12.4), then indexed in payment at the rate
/// the user enters (§12.3). The survivor's fraction continues to the household (§12.6), and a
/// bridging pension stops at State Pension age (§12.5). Taxable as `DefinedBenefit` (§12.6).
fn defined_benefit(plan: &Plan, curve: &PriceCurve, e: &PlanEntitlement, out: &mut EntitlementOutput) {
    let ent = &e.entitlement;
    let owner = &ent.owner;
    let facts = &ent.pack;
    let policy = &e.policy.pack;
    let Some(birth) = birth_of(plan, owner) else { return };
    let npa = number(facts, "normal_pension_age").map_or(65, |n| n.clamp(0.0, 255.0) as u8);
    let at_npa = birth.month_reaching_age(npa);
    let Some(start) = month(policy, "start").or(at_npa) else { return };
    let (revaluation, revaluation_entered) = growth(facts, "revaluation", "revaluation_rate");
    let (indexation, indexation_entered) = growth(facts, "indexation", "indexation_rate");
    let already_paid = start < plan.start;
    // uk.md §23.4: the stated default, said where it is used. A pension already in payment is not
    // revalued, so its revaluation is not assumed.
    if !revaluation_entered && !already_paid {
        out.warnings.push(warn("uk.revaluation_not_entered", owner, json!({ "entitlement": ent.id })));
    }
    if !indexation_entered {
        out.warnings.push(warn("uk.indexation_not_entered", owner, json!({ "entitlement": ent.id })));
    }
    // §12.2: revalued from today to the start; a pension already in payment is as entered.
    let revalued = growth_factor(revaluation, curve, 0.0, years_between(plan.start, start));
    let pension = number(facts, "annual_pension").unwrap_or(0.0).max(0.0) * revalued;
    let factor = number(facts, "commutation_factor").unwrap_or(0.0).max(0.0);

    // The scheme's early and late retirement factors are its own and not entered (§12.1).
    if month(policy, "start").is_some_and(|s| Some(s) != at_npa) && !already_paid {
        out.warnings.push(warn(
            "uk.db_retirement_factor_not_applied",
            owner,
            json!({ "entitlement": ent.id, "start": start, "normal_pension_age": npa }),
        ));
    }

    let bridging = number(facts, "bridging_pension").unwrap_or(0.0).max(0.0) * revalued;
    // §12.4: the lump sum, never above the permitted maximum's applicable amount. A bridging
    // pension is in C only when it is payable from the day the pension starts, which is before
    // State Pension age, when it stops (§12.5).
    let bridging_from_start = state_pension_age(birth).is_some_and(|spa| start < spa.year_month());
    let maximum = commutation_maximum(factor, pension, if bridging_from_start { bridging } else { 0.0 });
    let asked = match text(policy, "lump_sum") {
        Some("maximum") => maximum,
        Some("chosen") => number(policy, "lump_sum_amount").unwrap_or(0.0).max(0.0) * revalued,
        _ => 0.0,
    };
    let lump = if already_paid {
        if asked > 0.0 {
            out.warnings.push(warn("uk.db_lump_sum_already_paid", owner, json!({ "entitlement": ent.id })));
        }
        0.0
    } else if asked > maximum + 1e-6 {
        out.warnings.push(warn(
            "uk.db_lump_sum_above_maximum",
            owner,
            json!({ "entitlement": ent.id, "asked": asked, "maximum": maximum }),
        ));
        maximum
    } else {
        asked
    };
    let given_up = if factor > 0.0 { lump / factor } else { 0.0 };

    let stream = |id: String, name: String, annual: f64, end: StreamBoundary, survivor: Option<f64>| CashFlowStream {
        id,
        name,
        owner: Some(owner.clone()),
        direction: StreamDirection::Income,
        annual_amount: annual,
        start: StreamBoundary::Date(start),
        end,
        growth: indexation,
        survivor_percentage: survivor,
        kind: StreamKind::DefinedBenefit,
        character: Character::DefinedBenefit,
        class: SpendingClass::Essential,
    };
    let survivor = number(facts, "survivor_fraction").filter(|s| *s > 0.0);
    // A pension already in payment is the amount paid now: it grows from the plan's start.
    out.streams.push(stream(
        ent.id.clone(),
        ent.name.clone(),
        (pension - given_up).max(0.0),
        StreamBoundary::AtDeath(owner.clone()),
        survivor,
    ));
    if bridging > 0.0 {
        out.streams.push(stream(
            format!("{}.bridging", ent.id),
            format!("{} (bridging pension)", ent.name),
            bridging,
            StreamBoundary::Milestone { who: owner.clone(), code: STATE_PENSION_AGE.to_owned() },
            None,
        ));
    }
    if lump > 0.0 {
        out.lumps.push((
            start,
            EntitlementLump { entitlement: ent.id.clone(), person: owner.clone(), amount: lump, tag: DB_LUMP_SUM },
        ));
    }
}

/// What is wrong with the plan's entitlements under the law (uk.md §11.3, §12.4, §12.5): a claim
/// before State Pension age; a DB pension that starts before the normal minimum pension age, or
/// takes a lump sum with no commutation factor; a bridging pension above 200% of the full rate.
pub fn problems(plan: &Plan, book: &Book) -> Vec<Issue> {
    let mut issues = Vec::new();
    for (i, e) in plan.entitlements.iter().enumerate() {
        let ent = &e.entitlement;
        let at = |field: &str, policy: bool| {
            format!("entitlements[{i}].{}.pack.{field}", if policy { "policy" } else { "entitlement" })
        };
        let birth = birth_of(plan, &ent.owner);
        match ent.kind.as_str() {
            STATE_PENSION => {
                let spa = birth.and_then(state_pension_age);
                if let (Some(claim), Some(spa)) = (month(&e.policy.pack, "claim"), spa)
                    && claim < spa.year_month()
                    && text(&ent.pack, "basis") != Some("in_payment")
                {
                    issues.push(issue(
                        "state_pension_claim_before_age",
                        &at("claim", true),
                        format!(
                            "The State Pension can't be claimed before State Pension age, reached on {:04}-{:02}-{:02}",
                            spa.year, spa.month, spa.day
                        ),
                    ));
                }
            }
            DEFINED_BENEFIT => {
                let facts = &ent.pack;
                let policy = &e.policy.pack;
                let lump = text(policy, "lump_sum").is_some_and(|l| l != "none");
                if lump && number(facts, "commutation_factor").is_none_or(|f| f <= 0.0) {
                    issues.push(issue(
                        "db_commutation_factor_missing",
                        &at("commutation_factor", false),
                        "A tax-free lump sum needs the scheme's commutation factor".to_owned(),
                    ));
                }
                let npa = number(facts, "normal_pension_age").map_or(65, |n| n.clamp(0.0, 255.0) as u8);
                let start = month(policy, "start").or_else(|| birth.and_then(|b| b.month_reaching_age(npa)));
                if let (Some(birth), Some(start)) = (birth, start)
                    && start >= plan.start
                    && !pension_open(birth, start, book)
                {
                    // §12.4: a DB pension can't be paid before the normal minimum pension age
                    // (§3.1), outside the exceptions the pack does not model.
                    issues.push(issue(
                        "db_start_before_minimum_pension_age",
                        &at("start", true),
                        "A defined benefit pension can't start before the normal minimum pension age".to_owned(),
                    ));
                }
                // §12.5: a bridging pension is paid until State Pension age, so one that starts on
                // or after it is never paid.
                let spa = birth.and_then(state_pension_age).map(|d| d.year_month());
                if number(facts, "bridging_pension").is_some_and(|b| b > 0.0)
                    && let (Some(start), Some(spa)) = (start, spa)
                    && start >= spa
                {
                    issues.push(issue(
                        "db_bridging_never_paid",
                        &at("bridging_pension", false),
                        concat!(
                            "A bridging pension is paid only until State Pension age, and this pension starts on or ",
                            "after it, so the bridging pension can't be paid",
                        )
                        .to_owned(),
                    ));
                }
                // §12.5: the step-down is at State Pension age, which is always inside the window
                // from the 60th birthday to the later of the 65th and State Pension age, so only
                // its size is tested, in today's money against the full rate of the plan's first
                // year.
                let limit = bridging_limit(full_rate(plan, book));
                if number(facts, "bridging_pension").is_some_and(|b| b > limit + 1e-9) {
                    issues.push(issue(
                        "db_bridging_above_limit",
                        &at("bridging_pension", false),
                        format!(
                            "A bridging pension can step down by at most 200% of the full State Pension, {limit:.2} a \
                             year"
                        ),
                    ));
                }
            }
            _ => {}
        }
    }
    issues
}
