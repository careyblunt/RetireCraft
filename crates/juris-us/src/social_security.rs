//! Social Security (us.md §12, #82): each person's own retirement benefit from the claim month,
//! the widow(er)'s benefit for a married survivor, and how much of the year's benefits is taxable
//! income by the provisional-income rule.
//!
//! **Inputs (§12.1, §9 Q17).** The user enters the benefit at full retirement age (the primary
//! insurance amount, PIA) as a monthly amount in today's money, and a claim month; or the monthly
//! amount already in payment. The pack does not compute the PIA.
//!
//! **Streams.** Every benefit is a `Character::StatePension` stream in plan-start money
//! (`StreamKind::General`), so it grows with the COLA assumption from the plan start, before and
//! after the claim (§12.5). Each amount is fixed for the run when the plan is prepared, since the
//! claim month and each death month are fixed (§12.6 "The streams").
//!
//! **What is not modelled** (§10 "Social Security (part 2)") is named once a run with
//! [`SOCIAL_SECURITY_SIMPLIFIED`] (AGENTS.md rule 15).

use retirecraft_core::model::plan::Plan;
use retirecraft_core::model::stream::{
    CashFlowStream, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind,
};
use retirecraft_core::{Character, Date, Issue, Warning, YearMonth};
use serde_json::json;

use crate::kinds::{self, BENEFIT_AT_FRA, CLAIM_MONTH, COLA_RATE, IN_PAYMENT, SOCIAL_SECURITY};
use crate::milestones::{full_retirement_age, social_security_earliest};
use crate::rules::{FilingStatus, warning};
use crate::schema::{Fields, issue, read};

/// Raised once a run when the plan has Social Security: what us.md §10 lists as not modelled.
pub const SOCIAL_SECURITY_SIMPLIFIED: &str = "us.social_security_simplified";
/// Raised for a person with no claim month and no benefit in payment: they are taken to claim in
/// the month they reach full retirement age (us.md §12.2), when the benefit is neither reduced nor
/// raised.
pub const CLAIM_MONTH_ASSUMED: &str = "us.claim_month_assumed";
/// Raised for a person who reached 62 before 2005 and earns delayed retirement credits: the rate
/// used is 2/3 of 1% a month, which us.md §12.4 gives only for people who reach 62 after 2004
/// [S54 §402(w)(6)(D)]; the earlier rates were not read.
pub const DELAYED_CREDIT_RATE_ASSUMED: &str = "us.delayed_credit_rate_assumed";

/// What us.md §10 lists as not modelled for Social Security, named in [`SOCIAL_SECURITY_SIMPLIFIED`].
const NOT_MODELLED: [&str; 16] = [
    "pia_formula_and_wage_indexing",
    "spousal_benefit",
    "divorced_spouse_child_and_parent_benefits",
    "length_of_marriage",
    "earnings_test",
    "credits_from_next_january",
    "reduction_recomputed_at_full_retirement_age",
    "survivor_and_own_benefit_claimed_apart",
    "remarriage_and_disabled_widow_benefits",
    "benefit_rounding",
    "low_trust_fund_cola",
    "cola_make_up_after_price_fall",
    "cola_timing",
    "fully_insured_assumed",
    "tax_exempt_interest_in_provisional_income",
    "repayments",
];

/// The reduction for each of the first 36 months a benefit starts before full retirement age:
/// 5/9 of 1% (us.md §12.3 [S54 §402(q)(1)(A)]).
pub const REDUCTION_FIRST_36: f64 = 5.0 / 900.0;
/// The reduction for each month beyond 36: 5/12 of 1% (us.md §12.3 [S54 §402(q)(9)(A)]).
pub const REDUCTION_BEYOND_36: f64 = 5.0 / 1200.0;
/// The delayed retirement credit for each month after full retirement age and before 70: 2/3 of
/// 1% (us.md §12.4 [S54 §402(w)(1), (6)(D)]).
pub const DELAYED_CREDIT: f64 = 2.0 / 300.0;
/// The age no more credits are earned from (us.md §12.4 [S54 §402(w)(2)(A)]).
pub const CREDITS_END_AGE: u8 = 70;
/// The earliest age for a widow(er)'s benefit (us.md §12.6 [S56 §416(l)(2)]).
pub const SURVIVOR_EARLIEST_AGE: u8 = 60;
/// The widow(er)'s reduction at 60, falling linearly to nothing at the survivor full retirement
/// age (us.md §12.6 [S54 §402(q)(9)(B)]).
pub const SURVIVOR_REDUCTION_AT_60: f64 = 0.285;
/// The widow(er)'s limit when the deceased took a reduced benefit: no more than the larger of that
/// benefit and 82½% of their PIA (us.md §12.6 [S54 §402(e)(2)(D)]).
pub const WIDOW_LIMIT_SHARE: f64 = 0.825;

/// The base amount for a single return (us.md §12.7 [S47 §86(c)(1)(A)]). Fixed in the statute,
/// not indexed.
pub const BASE_SINGLE: f64 = 25_000.0;
/// The adjusted base amount for a single return (us.md §12.7 [S47 §86(c)(2)(A)]).
pub const ADJUSTED_BASE_SINGLE: f64 = 34_000.0;
/// The base amount for a joint return (us.md §12.7 [S47 §86(c)(1)(B)]).
pub const BASE_JOINT: f64 = 32_000.0;
/// The adjusted base amount for a joint return (us.md §12.7 [S47 §86(c)(2)(B)]).
pub const ADJUSTED_BASE_JOINT: f64 = 44_000.0;
/// The share of benefits, and of provisional income over the base, in the first tier (us.md §12.7
/// [S47 §86(a)(1)]).
pub const FIRST_TIER_RATE: f64 = 0.5;
/// The share in the second tier, and the most of the benefits that is ever taxable (us.md §12.7
/// [S47 §86(a)(2)]).
pub const SECOND_TIER_RATE: f64 = 0.85;

/// The base and adjusted base amounts for a return (us.md §12.7).
pub fn base_amounts(status: FilingStatus) -> (f64, f64) {
    match status {
        FilingStatus::Single => (BASE_SINGLE, ADJUSTED_BASE_SINGLE),
        FilingStatus::MarriedFilingJointly => (BASE_JOINT, ADJUSTED_BASE_JOINT),
    }
}

/// How much of `benefits`, received in the year on one return, is income (us.md §12.7
/// [S47 §86(a)–(c)]), given `modified_agi`: AGI worked out without any Social Security
/// [S47 §86(b)(2)]. Provisional income is *P* = *M* + *B*/2. Never more than 85% of the benefits.
pub fn taxable_benefits(benefits: f64, modified_agi: f64, base: f64, adjusted: f64) -> f64 {
    if benefits <= 0.0 {
        return 0.0;
    }
    let provisional = modified_agi + FIRST_TIER_RATE * benefits;
    // §86(a)(1): the lesser of half the benefits and half the excess over the base amount.
    let first_tier = (FIRST_TIER_RATE * benefits).min(FIRST_TIER_RATE * (provisional - base)).max(0.0);
    if provisional <= adjusted {
        return first_tier;
    }
    // §86(a)(2): 85% of the excess over the adjusted base amount, plus the lesser of the first-tier
    // amount and half the gap between the two bases; never more than 85% of the benefits.
    let second = SECOND_TIER_RATE * (provisional - adjusted) + first_tier.min(FIRST_TIER_RATE * (adjusted - base));
    (SECOND_TIER_RATE * benefits).min(second)
}

/// The month a person attains `years` and `months` of age: the month of the day before that
/// anniversary of their birth [S57 20 CFR 404.2(c)(4)], so for someone born on the 1st the month
/// before (us.md §12.2).
fn month_attaining(birth: Date, years: u8, months: u8) -> Option<YearMonth> {
    let month = birth.month_reaching_age(years)?.add_months(i64::from(months));
    Some(if birth.day == 1 { month.add_months(-1) } else { month })
}

/// The month a person reaches full retirement age for their own benefit (us.md §12.2).
fn own_full_retirement_month(birth: Date) -> Option<YearMonth> {
    let (years, months) = full_retirement_age(birth);
    month_attaining(birth, years, months)
}

/// The survivor full retirement age in years and months (us.md §12.2 "Survivor benefit", from
/// [S56 §416(l)(1)–(2)] applied at 60). The row is the year of the day before the birth date, as
/// for the own benefit [S57].
pub fn survivor_full_retirement_age(birth: Date) -> (u8, u8) {
    let year = if birth.month == 1 && birth.day == 1 { birth.year - 1 } else { birth.year };
    let step = |first: i32| u8::try_from((year - first + 1) * 2).unwrap_or(0);
    match year {
        ..=1939 => (65, 0),
        1940..=1944 => (65, step(1940)),
        1945..=1956 => (66, 0),
        1957..=1961 => (66, step(1957)),
        _ => (67, 0),
    }
}

/// How a benefit claimed in `claim` compares with the PIA (us.md §12.3, §12.4): reduced by 5/9 of
/// 1% for each of the first 36 months before full retirement age and 5/12 of 1% for each month
/// beyond; raised by 2/3 of 1% for each month after it, counting no month from the one in which
/// the person reaches 70. Fixed for life (§12.3 "Model"), and applied from the claim month (§9 Q18).
pub fn claim_factor(birth: Date, claim: YearMonth) -> f64 {
    let Some(full) = own_full_retirement_month(birth) else { return 1.0 };
    let early = claim.months_until(full);
    if early > 0 {
        let months = early as f64;
        return 1.0 - REDUCTION_FIRST_36 * months.min(36.0) - REDUCTION_BEYOND_36 * (months - 36.0).max(0.0);
    }
    let last = month_attaining(birth, CREDITS_END_AGE, 0).map_or(0, |m| full.months_until(m)).max(0);
    let late = full.months_until(claim).clamp(0, last);
    1.0 + DELAYED_CREDIT * late as f64
}

/// The share of the widow(er)'s benefit paid to a survivor whose benefit starts in `start` (us.md
/// §12.6 [S54 §402(q)(9)(B)]): 28.5% less at 60, falling linearly by the month to nothing at the
/// survivor full retirement age.
pub fn survivor_factor(birth: Date, start: YearMonth) -> f64 {
    let (years, months) = survivor_full_retirement_age(birth);
    let span = i64::from(years) * 12 + i64::from(months) - i64::from(SURVIVOR_EARLIEST_AGE) * 12;
    let Some(full) = month_attaining(birth, years, months) else { return 1.0 };
    if span <= 0 {
        return 1.0;
    }
    let early = start.months_until(full).clamp(0, span);
    1.0 - SURVIVOR_REDUCTION_AT_60 * early as f64 / span as f64
}

/// The widow(er)'s monthly benefit (us.md §12.6) from the deceased's PIA and `deceased_factor`, the
/// deceased's benefit over their PIA (above 1 with delayed credits, below 1 if they claimed early),
/// for a survivor paid `survivor_share` of it for their age ([`survivor_factor`]).
///
/// The deceased's PIA, or their higher benefit with delayed credits [S54 §402(e)(2)(A), (C)], is
/// reduced for the survivor's age; if the deceased took a reduced benefit, the result is no more
/// than the larger of that benefit and 82½% of the PIA [S54 §402(e)(2)(D)]. The limit is applied
/// after the age reduction: us.md §12.6 does not give the order, and this one is an assumption for
/// the Verifier.
pub fn widow_benefit(pia: f64, deceased_factor: f64, survivor_share: f64) -> f64 {
    let full = pia * deceased_factor.max(1.0);
    let reduced = full * survivor_share;
    if deceased_factor < 1.0 { reduced.min(pia * deceased_factor.max(WIDOW_LIMIT_SHARE)) } else { reduced }
}

/// One person's own benefit, as the plan gives it.
struct Claimant {
    person: String,
    entitlement: String,
    name: String,
    birth: Date,
    /// The month of death (the life expectancy age).
    death: Option<YearMonth>,
    /// The PIA, monthly, in today's money.
    pia: f64,
    /// The first month paid; the plan start for a benefit already in payment.
    start: YearMonth,
    /// Whether it is already in payment.
    in_payment: bool,
    /// The benefit over the PIA.
    factor: f64,
    growth: GrowthRule,
}

impl Claimant {
    fn monthly(&self) -> f64 {
        self.pia * self.factor
    }

    /// The deceased's benefit over their PIA for the widow(er)'s benefit (us.md §12.6): the
    /// claimed benefit's, if paid by the death; otherwise the PIA with any delayed credits counted
    /// up to the month before death [S54 §402(e)(2)(C)].
    fn factor_at_death(&self) -> f64 {
        match self.death {
            Some(death) if !self.in_payment && self.start > death => claim_factor(self.birth, death).max(1.0),
            _ => self.factor,
        }
    }
}

/// What the plan's Social Security pays: the streams, and the warnings about them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SocialSecurity {
    /// The benefit streams, fixed for the run.
    pub streams: Vec<CashFlowStream>,
    /// The run's warnings about them.
    pub warnings: Vec<Warning>,
}

fn stream(
    id: String,
    name: String,
    owner: &str,
    monthly: f64,
    span: (StreamBoundary, StreamBoundary),
    growth: GrowthRule,
) -> CashFlowStream {
    CashFlowStream {
        id,
        name,
        owner: Some(owner.to_owned()),
        direction: StreamDirection::Income,
        annual_amount: monthly * 12.0,
        start: span.0,
        end: span.1,
        growth,
        survivor_percentage: None,
        kind: StreamKind::General,
        character: Character::StatePension,
        class: SpendingClass::Essential,
    }
}

/// The plan's Social Security (us.md §12): each person's own benefit, and under joint filing the
/// widow(er)'s benefit for the one who outlives the other. Problems with the fields themselves are
/// the schema reader's, reported by `check`; this reports the claim months us.md refuses.
///
/// # Errors
/// A claim month before the earliest (§12.3, §9 Q23, Q38) or after the month of the 70th birthday
/// (§12.4, `us.claim_after_70`).
pub fn read_plan(plan: &Plan, filing: FilingStatus) -> Result<SocialSecurity, Vec<Issue>> {
    let Some(spec) = kinds::entitlement_specs().into_iter().find(|k| k.id == SOCIAL_SECURITY) else {
        return Ok(SocialSecurity::default());
    };
    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    let mut claimants = Vec::new();
    for (i, e) in plan.entitlements.iter().enumerate() {
        let ent = &e.entitlement;
        if ent.kind != SOCIAL_SECURITY {
            continue;
        }
        let facts = read(&spec.fields, &ent.pack, "").unwrap_or_default();
        let policy = read(&spec.policy_fields, &e.policy.pack, "").unwrap_or_default();
        let (Some(person), Some(pia)) =
            (plan.people.iter().find(|p| p.person.id == ent.owner), facts.number(BENEFIT_AT_FRA))
        else {
            continue;
        };
        let birth = person.person.birth;
        let growth = cola(&policy);
        let base = Claimant {
            person: ent.owner.clone(),
            entitlement: ent.id.clone(),
            name: ent.name.clone(),
            birth,
            death: birth.month_reaching_age(person.policy.life_expectancy_age),
            pia,
            start: plan.start,
            in_payment: false,
            factor: 1.0,
            growth,
        };
        // §12.1: a benefit already in payment is paid as it is from the plan start.
        if let Some(paid) = facts.number(IN_PAYMENT) {
            let factor = if pia > 0.0 { paid / pia } else { 1.0 };
            claimants.push(Claimant { in_payment: true, factor, ..base });
            continue;
        }
        let path = format!("entitlements[{i}].policy.pack.{CLAIM_MONTH}");
        let claim = match policy.month(CLAIM_MONTH) {
            Some(claim) => claim,
            None => {
                let Some(full) = own_full_retirement_month(birth) else { continue };
                warnings.push(warning(
                    CLAIM_MONTH_ASSUMED,
                    Some(ent.owner.clone()),
                    json!({ "claim_month": full.to_string() }),
                ));
                full
            }
        };
        // §12.3, §9 Q23, Q38: not before the earliest month.
        if social_security_earliest(birth).is_some_and(|earliest| claim < earliest) {
            problems.push(issue(
                "claim_before_earliest",
                &path,
                "Social Security can be claimed from the month after you turn 62, or the month you turn 62 if \
                 you were born on the 1st or 2nd"
                    .to_owned(),
            ));
            continue;
        }
        // §12.4: no later than the month of the 70th birthday.
        if birth.month_reaching_age(CREDITS_END_AGE).is_some_and(|seventy| claim > seventy) {
            problems.push(issue(
                "claim_after_70",
                &path,
                "Claiming after the month you turn 70 doesn't raise the benefit; choose a month up to then".to_owned(),
            ));
            continue;
        }
        let factor = claim_factor(birth, claim);
        // §12.4: the 2/3% rate is for people who reach 62 after 2004.
        if factor > 1.0 && month_attaining(birth, 62, 0).is_some_and(|m| m.year < 2005) {
            warnings.push(warning(
                DELAYED_CREDIT_RATE_ASSUMED,
                Some(ent.owner.clone()),
                json!({ "monthly_credit": DELAYED_CREDIT }),
            ));
        }
        claimants.push(Claimant { start: claim, factor, ..base });
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    if !claimants.is_empty() {
        warnings.insert(0, warning(SOCIAL_SECURITY_SIMPLIFIED, None, json!({ "not_modelled": NOT_MODELLED })));
    }
    let married = filing == FilingStatus::MarriedFilingJointly && plan.people.len() == 2;
    let mut streams = Vec::new();
    for p in &plan.people {
        let who = p.person.id.as_str();
        let own = claimants.iter().find(|c| c.person == who);
        let death = p.person.birth.month_reaching_age(p.policy.life_expectancy_age);
        let survivor = if married { survivor_benefit(plan, who, &claimants) } else { None };
        let own_end = survivor.as_ref().map_or(StreamBoundary::AtDeath(who.to_owned()), |s| s.boundary.clone());
        if let Some(c) = own
            && survivor.as_ref().is_none_or(|s| c.start < s.start)
            && death.is_none_or(|d| c.start <= d)
        {
            let start = if c.in_payment { StreamBoundary::PlanStart } else { StreamBoundary::Date(c.start) };
            streams.push(stream(c.entitlement.clone(), c.name.clone(), who, c.monthly(), (start, own_end), c.growth));
        }
        let Some(s) = survivor else { continue };
        let name = format!("{} (survivor)", s.name);
        let to_death = StreamBoundary::AtDeath(who.to_owned());
        match own {
            // §12.6, §9 Q19: the survivor's benefit from the earliest month; their own, once claimed,
            // if it is larger.
            Some(c) if c.start > s.start => {
                let from_claim = StreamBoundary::Date(c.start);
                streams.push(stream(
                    s.id.clone(),
                    name.clone(),
                    who,
                    s.monthly,
                    (s.boundary.clone(), from_claim.clone()),
                    s.growth,
                ));
                streams.push(stream(
                    format!("{}.with_survivor", c.entitlement),
                    name,
                    who,
                    s.monthly.max(c.monthly()),
                    (from_claim, to_death),
                    s.growth,
                ));
            }
            _ => {
                let monthly = s.monthly.max(own.map_or(0.0, Claimant::monthly));
                streams.push(stream(s.id.clone(), name, who, monthly, (s.boundary.clone(), to_death), s.growth));
            }
        }
    }
    Ok(SocialSecurity { streams, warnings })
}

/// The COLA assumption (us.md §12.5): the pack's inflation path, floored at zero since no COLA is
/// paid in a year with no CPI rise and benefits never fall with prices [S55 §415(i)]; or a fixed
/// yearly rate entered, which the field holds at zero or more.
fn cola(policy: &Fields) -> GrowthRule {
    policy.number(COLA_RATE).map_or(GrowthRule::Inflation { floor: Some(0.0), cap: None }, GrowthRule::Fixed)
}

/// A widow(er)'s benefit for one survivor.
struct Survivor {
    id: String,
    name: String,
    /// The first month paid, and its boundary.
    start: YearMonth,
    boundary: StreamBoundary,
    monthly: f64,
    growth: GrowthRule,
}

/// The widow(er)'s benefit `who` is paid when their spouse dies first with a Social Security
/// benefit (us.md §12.6): from the month after the death, or the month the survivor attains 60 if
/// later (the day before the birthday [S57], as [`survivor_factor`] counts it), while the survivor
/// lives. `None` if the spouse has no benefit, outlives `who`, or the
/// survivor dies before it starts.
fn survivor_benefit(plan: &Plan, who: &str, claimants: &[Claimant]) -> Option<Survivor> {
    let me = plan.people.iter().find(|p| p.person.id == who)?;
    let my_death = me.person.birth.month_reaching_age(me.policy.life_expectancy_age)?;
    let deceased = claimants.iter().find(|c| c.person != who)?;
    let their_death = deceased.death?;
    if their_death >= my_death {
        return None;
    }
    let after_death = their_death.add_months(1);
    let at_60 = month_attaining(me.person.birth, SURVIVOR_EARLIEST_AGE, 0)?;
    let start = after_death.max(at_60);
    if start > my_death {
        return None;
    }
    let boundary = if start == after_death {
        StreamBoundary::AtDeath(deceased.person.clone())
    } else {
        StreamBoundary::Date(start)
    };
    let monthly = widow_benefit(deceased.pia, deceased.factor_at_death(), survivor_factor(me.person.birth, start));
    Some(Survivor {
        id: format!("{}.survivor", deceased.entitlement),
        name: deceased.name.clone(),
        start,
        boundary,
        monthly,
        growth: deceased.growth,
    })
}
