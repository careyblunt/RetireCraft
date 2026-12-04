//! State income tax on one return for one tax year (us.md §17), as a pure computation the `tax`
//! hook calls after the federal one: most states start from federal adjusted gross income (§17.2),
//! so each takes the federal [`Computed`] and works from its AGI.
//!
//! **Part 1 of #83** holds the framework (§17.2), the states with no tax on wages or retirement
//! income (§17.3, with Washington's capital gains excise tax, §17.3.1), the user-entered rate for a
//! state outside the verified set (§17.9; Ohio until its 2026 figures are published, §17.8),
//! California (§17.4) and New York (§17.5). Pennsylvania, Illinois, Georgia, North Carolina, New
//! Jersey and Virginia (§17.6, §17.7, §17.10, §17.11, §17.13, §17.14) are part 2: until they land,
//! the run says their tax is not computed (rule 15).
//!
//! **Stub period (§3.8, §17.2).** State bands, deductions and thresholds scale with the period's
//! share of the year the way the federal ones do. Every state rule here is worked in whole-year
//! terms: the amounts on the return are divided by the share, the tax is worked, and the tax and the
//! amounts shown are multiplied back. That scales every threshold in a rule, such as New York's
//! $107,650 or California's $1,000,000, without a figure for each.
//!
//! **Margins (§3.8).** The state tax joins the federal one in the marginal rate and the distance to
//! the next change ([`turning_points`]).

use crate::federal::Computed;
use crate::figures::YearFigures;
use crate::kinds::{NO_INCOME_TAX_STATES, OTHER_STATE};
use crate::rules::FilingStatus;
use crate::state_figures::{
    CA_BHST_RATE, CA_BHST_THRESHOLD, CA_BRACKETS_JOINT, CA_BRACKETS_SINGLE, CA_CREDIT_PERSONAL_JOINT,
    CA_CREDIT_PERSONAL_SINGLE, CA_CREDIT_SENIOR, CA_PHASEOUT_JOINT, CA_PHASEOUT_REDUCTION, CA_PHASEOUT_SINGLE,
    CA_PHASEOUT_STEP, CA_STANDARD_JOINT, CA_STANDARD_SINGLE, NY_FLAT_TOP_AGI, NY_FLAT_TOP_RATE, NY_JOINT_BASE,
    NY_JOINT_BENEFIT, NY_JOINT_OFFSET_5, NY_JOINT_OVER, NY_PENSION_EXCLUSION, NY_RATES, NY_SINGLE_BASE,
    NY_SINGLE_BENEFIT, NY_SINGLE_OFFSET_4, NY_SINGLE_OVER, NY_STANDARD_JOINT, NY_STANDARD_SINGLE,
    NY_SUPPLEMENTAL_PHASE_IN, NY_SUPPLEMENTAL_TRIGGER, WA_DEDUCTION, WA_HIGH_THRESHOLD, WA_RATE, WA_RATE_HIGH,
};

/// The states whose tax is part 2 of #83: until it lands their tax is not computed (us.md §17.6,
/// §17.7, §17.10, §17.11, §17.13, §17.14).
pub const NOT_YET_MODELLED: &[&str] = &["pa", "il", "ga", "nc", "nj", "va"];
/// The states taxed at the rate the user enters (us.md §17.8, §17.9): Ohio until its 2026 figures
/// are published, and every state outside the verified set.
pub const USER_RATE_STATES: &[&str] = &["oh", OTHER_STATE];

/// California (us.md §17.4).
pub const CALIFORNIA: &str = "ca";
/// New York (us.md §17.5).
pub const NEW_YORK: &str = "ny";
/// Washington (us.md §17.3.1).
pub const WASHINGTON: &str = "wa";

/// How the pack taxes a region (us.md §17.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Treatment {
    /// No tax on wages or retirement income: the state line is zero (§17.3).
    NoTax,
    /// Washington's capital gains excise tax (§17.3.1).
    Washington,
    /// A flat rate the user enters, on AGI less Social Security (§17.9).
    UserRate,
    /// California (§17.4).
    California,
    /// New York (§17.5).
    NewYork,
    /// A state of the verified set whose tax is still to come (part 2 of #83).
    NotYet,
}

impl Treatment {
    /// How `region` is taxed (§17.2); a region the pack does not list is not computed, never taxed
    /// at the user's rate.
    pub fn of(region: &str) -> Self {
        match region {
            CALIFORNIA => Self::California,
            NEW_YORK => Self::NewYork,
            WASHINGTON => Self::Washington,
            r if NO_INCOME_TAX_STATES.contains(&r) => Self::NoTax,
            r if USER_RATE_STATES.contains(&r) => Self::UserRate,
            // A state in `NOT_YET_MODELLED`, and a code the pack does not list at all (which
            // `prepare` refuses): its tax is not computed, and the run says so (rule 15).
            _ => Self::NotYet,
        }
    }
}

/// What one person on the return brings to a state's rules.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Member {
    /// `PensionTaxable`, `Annuity` and `DefinedBenefit` that is not a government pension, with the
    /// pensions of the year to date (us.md §17.5).
    pub pension: f64,
    /// `DefinedBenefit` of a person who receives a government pension (us.md §17.5, §10).
    pub government: f64,
    /// `RealisedGain` of the period, with the loss brought in netted (us.md §17.3.1).
    pub realised_gain: f64,
    /// Whether the person is 59½ for the whole period (us.md §17.5 [S69 §612(c)(3-a)]).
    pub over_59_half: bool,
}

/// What a state needs of the return, beside the federal computation.
#[derive(Clone, Debug)]
pub struct Input {
    /// The state (us.md §17.2).
    pub region: String,
    /// The filing status the state return uses: the federal one (§17.2).
    pub status: FilingStatus,
    /// The people on the return who count as 65 (§17.4).
    pub aged: u32,
    /// Each person on the return.
    pub members: Vec<Member>,
    /// The period's share of a year (§3.8 "Stub period").
    pub share: f64,
    /// The user's rate for a state outside the verified set, if entered (§17.9).
    pub rate: Option<f64>,
}

/// One state result line: its label, what it is charged on and the tax.
pub type Line = (&'static str, f64, f64);

/// The state's tax on a return, with the lines and the measures the margin follows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The state tax.
    pub total: f64,
    /// The lines, whose tax adds up to `total`.
    pub lines: Vec<Line>,
    /// The state's taxable income, where it has one.
    pub taxable: f64,
    /// The state's adjusted gross income, where it has one.
    pub agi: f64,
    /// California's tax on its schedule less the exemption credits, before the floor at zero: the
    /// tax starts where this passes zero (§17.4).
    pub gap: f64,
}

/// The tax on `x` by the schedule `rows` of (over, rate) rows (us.md §17.4).
fn schedule_tax(rows: &[(f64, f64)], x: f64) -> f64 {
    let mut tax = 0.0;
    let mut rest = rows.iter().peekable();
    while let Some((over, rate)) = rest.next() {
        if x <= *over {
            break;
        }
        let top = rest.peek().map_or(x, |(next, _)| next.min(x));
        tax += (top - over) * rate;
    }
    tax
}

/// The state's tax on the return (us.md §17), or `None` where the pack does not compute it.
pub fn compute(year: &YearFigures, input: &Input, fed: &Computed) -> Option<Outcome> {
    let share = if input.share.is_finite() && input.share > 0.0 { input.share.min(1.0) } else { 1.0 };
    // Whole-year terms (module doc): divide by the share, work the tax, multiply back.
    let whole = Whole {
        agi: fed.agi / share,
        benefits: fed.taxable_benefits / share,
        members: input
            .members
            .iter()
            .map(|m| Member {
                pension: m.pension / share,
                government: m.government / share,
                realised_gain: m.realised_gain / share,
                over_59_half: m.over_59_half,
            })
            .collect(),
    };
    let mut out = match Treatment::of(&input.region) {
        Treatment::NotYet => return None,
        Treatment::NoTax => Outcome {
            lines: vec![("No state income tax on wages or retirement income", 0.0, 0.0)],
            ..Outcome::default()
        },
        Treatment::Washington => washington(year, &whole),
        Treatment::UserRate => user_rate(input.rate.unwrap_or(0.0), &whole),
        Treatment::California => california(year, input, &whole),
        Treatment::NewYork => new_york(year, input, &whole),
    };
    out.total *= share;
    out.taxable *= share;
    out.agi *= share;
    out.gap *= share;
    for line in &mut out.lines {
        line.1 *= share;
        line.2 *= share;
    }
    Some(out)
}

/// The return in whole-year terms.
struct Whole {
    agi: f64,
    benefits: f64,
    members: Vec<Member>,
}

/// A flat rate the user enters, on federal AGI less the taxable part of Social Security, floored at
/// zero (us.md §17.9, §9 Q33).
fn user_rate(rate: f64, whole: &Whole) -> Outcome {
    let base = (whole.agi - whole.benefits).max(0.0);
    let tax = rate * base;
    Outcome {
        total: tax,
        lines: vec![("State tax at the rate you entered", base, tax)],
        taxable: base,
        agi: base,
        ..Outcome::default()
    }
}

/// Washington's capital gains excise tax (us.md §17.3.1 [S80 RCW 82.87.040, .060]): 7% of the
/// household's gains above the standard deduction, which spouses share, and 2.9% more of each
/// person's gains above $1,000,000. No federal AGI is used.
fn washington(year: &YearFigures, whole: &Whole) -> Outcome {
    let gains: f64 = whole.members.iter().map(|m| m.realised_gain).sum();
    let above_deduction = (gains - year.get(WA_DEDUCTION)).max(0.0);
    let high: f64 = whole.members.iter().map(|m| (m.realised_gain - year.get(WA_HIGH_THRESHOLD)).max(0.0)).sum();
    let tax = year.get(WA_RATE) * above_deduction + year.get(WA_RATE_HIGH) * high;
    Outcome {
        total: tax,
        lines: vec![("Washington capital gains tax", above_deduction, tax)],
        taxable: above_deduction,
        agi: 0.0,
        gap: 0.0,
    }
}

/// California (us.md §17.4): taxable income = federal AGI − taxable Social Security − the standard
/// deduction [S67 Schedule CA line 6]; the schedule, plus 1% over $1,000,000, less the exemption
/// credits after their phase-out. Capital gains are ordinary income [S67 line 7a].
fn california(year: &YearFigures, input: &Input, whole: &Whole) -> Outcome {
    let joint = input.status == FilingStatus::MarriedFilingJointly;
    let (brackets, standard, personal, phase_start) = if joint {
        (CA_BRACKETS_JOINT, CA_STANDARD_JOINT, CA_CREDIT_PERSONAL_JOINT, CA_PHASEOUT_JOINT)
    } else {
        (CA_BRACKETS_SINGLE, CA_STANDARD_SINGLE, CA_CREDIT_PERSONAL_SINGLE, CA_PHASEOUT_SINGLE)
    };
    let agi = (whole.agi - whole.benefits).max(0.0);
    let taxable = (agi - year.get(standard)).max(0.0);
    let schedule = schedule_tax(year.brackets(brackets), taxable);
    let bhst = year.get(CA_BHST_RATE) * (taxable - year.get(CA_BHST_THRESHOLD)).max(0.0);

    // The exemption credits: one personal credit each for the people on the return, and a senior one
    // for each of them who is 65 (§17.4). Each loses $6 for each $2,500 of AGI over the start of
    // the phase-out [S67 AGI Limitation Worksheet]; the reduction is worked on each dollar, as the
    // pack does not round to the step (§9 Q29).
    let people = if joint { 2.0 } else { 1.0 };
    let reduction = year.get(CA_PHASEOUT_REDUCTION) * (agi - year.get(phase_start)).max(0.0)
        / year.get(CA_PHASEOUT_STEP).max(f64::MIN_POSITIVE);
    let each = |amount: f64| (amount - reduction).max(0.0);
    let credits = people * each(year.get(personal) / people) + f64::from(input.aged) * each(year.get(CA_CREDIT_SENIOR));
    let credit = credits.min(schedule);
    let total = schedule - credit + bhst;
    let mut lines = vec![("California income tax", taxable, schedule)];
    if bhst > 0.0 {
        lines.push(("California Behavioral Health Services Tax", taxable, bhst));
    }
    if credit > 0.0 {
        lines.push(("California exemption credits", credits, -credit));
    }
    Outcome { total, lines, taxable, agi, gap: schedule - credits }
}

/// The cumulative tax at the start of each of New York's bands, each built from the previous one
/// rounded to the dollar, as the statute prints them (us.md §17.5 [S68 §601]); a band of the same
/// rate as the one before it carries on unrounded, since the statute prints no base for it.
fn ny_schedule(year: &YearFigures, joint: bool) -> ([f64; 9], [f64; 9], [f64; 9]) {
    let names = if joint { &NY_JOINT_OVER } else { &NY_SINGLE_OVER };
    let mut overs = [0.0; 9];
    let mut rates = [0.0; 9];
    for (i, name) in NY_RATES.iter().enumerate() {
        if let Some(r) = rates.get_mut(i) {
            *r = year.get(name);
        }
    }
    for (i, name) in names.iter().enumerate() {
        if let Some(o) = overs.get_mut(i + 1) {
            *o = year.get(name);
        }
    }
    let mut bases = [0.0; 9];
    for k in 1..9 {
        let (Some(prev_over), Some(over), Some(prev_rate), Some(rate), Some(prev_base)) =
            (overs.get(k - 1), overs.get(k), rates.get(k - 1), rates.get(k), bases.get(k - 1))
        else {
            continue;
        };
        let raw = prev_base + prev_rate * (over - prev_over);
        let base = if (rate - prev_rate).abs() < 1e-12 { raw } else { (raw + 1e-9).round() };
        if let Some(b) = bases.get_mut(k) {
            *b = base;
        }
    }
    (overs, rates, bases)
}

/// New York's table tax on taxable income `x` (us.md §17.5 [S68 §601(a), (c)]).
fn ny_table_tax(schedule: &([f64; 9], [f64; 9], [f64; 9]), x: f64) -> f64 {
    let (overs, rates, bases) = schedule;
    if x <= 0.0 {
        return 0.0;
    }
    let band = overs.iter().rposition(|over| *over < x).unwrap_or(0);
    match (overs.get(band), rates.get(band), bases.get(band)) {
        (Some(over), Some(rate), Some(base)) => base + rate * (x - over),
        _ => 0.0,
    }
}

/// New York's supplemental tax, which recaptures the benefit of the lower bands once NY AGI `a` is
/// over $107,650 (us.md §17.5 [S68 §601(d-5), (d-6), (d-7)]), on taxable income `t`.
fn ny_supplemental(year: &YearFigures, joint: bool, schedule: &([f64; 9], [f64; 9], [f64; 9]), a: f64, t: f64) -> f64 {
    let trigger = year.get(NY_SUPPLEMENTAL_TRIGGER);
    if a <= trigger {
        return 0.0;
    }
    let (overs, rates, _) = schedule;
    let tab = ny_table_tax(schedule, t);
    let width = year.get(NY_SUPPLEMENTAL_PHASE_IN).max(f64::MIN_POSITIVE);
    let fraction = |x: f64| x.max(0.0).min(width) / width;
    // Above $25,000,000 of NY AGI the whole of taxable income is taxed at the top rate (until 2033).
    let flat_rate = year.get(NY_FLAT_TOP_RATE);
    if flat_rate > 0.0 && a > year.get(NY_FLAT_TOP_AGI) {
        return flat_rate * t - tab;
    }
    // The rows: joint rows are bands 4 to 8, single rows bands 5 to 8 (§17.5).
    let (first_band, bases, benefits, last_offset): (usize, &[&str], &[&str], &str) = if joint {
        (3, &NY_JOINT_BASE, &NY_JOINT_BENEFIT, NY_JOINT_OFFSET_5)
    } else {
        (4, &NY_SINGLE_BASE, &NY_SINGLE_BENEFIT, NY_SINGLE_OFFSET_4)
    };
    let Some(first_over) = overs.get(first_band) else { return 0.0 };
    // Less than the first row: the first band's rate on all of it, less the table tax. At exactly
    // the first row's lower bound the statute's two rules both leave a gap (§9 Q55(b), not decided);
    // this follows "over, not over": the bound belongs to the rule below it.
    if t <= *first_over {
        let first_rate = rates.get(first_band).copied().unwrap_or(0.0);
        return (first_rate * t - tab).max(0.0) * fraction(a - trigger);
    }
    let row = (0..bases.len()).rev().find(|i| overs.get(first_band + i).is_some_and(|over| t > *over)).unwrap_or(0);
    let offset = if row == 0 {
        trigger
    } else if row + 1 == bases.len() {
        year.get(last_offset)
    } else {
        overs.get(first_band + row).copied().unwrap_or(0.0)
    };
    let base = bases.get(row).map_or(0.0, |n| year.get(n));
    let benefit = benefits.get(row).map_or(0.0, |n| year.get(n));
    base + benefit * fraction(a - offset)
}

/// New York State (us.md §17.5): NY AGI = federal AGI − taxable Social Security − government
/// pensions − for each person 59½ or over the first $20,000 of their pension and annuity income
/// [S69 §612(c)(3-c), (3), (3-a)]; taxable income = NY AGI − the standard deduction [S70; S90]; the
/// table tax plus the supplemental tax [S68 §601]. Capital gains are in the same schedule.
fn new_york(year: &YearFigures, input: &Input, whole: &Whole) -> Outcome {
    let joint = input.status == FilingStatus::MarriedFilingJointly;
    let cap = year.get(NY_PENSION_EXCLUSION);
    let government: f64 = whole.members.iter().map(|m| m.government).sum();
    // On a joint return each spouse's exclusion is worked as if they filed separately [S69; S70].
    let exclusion: f64 = whole.members.iter().filter(|m| m.over_59_half).map(|m| m.pension.max(0.0).min(cap)).sum();
    let agi = (whole.agi - whole.benefits - government - exclusion).max(0.0);
    let standard = year.get(if joint { NY_STANDARD_JOINT } else { NY_STANDARD_SINGLE });
    let taxable = (agi - standard).max(0.0);
    let schedule = ny_schedule(year, joint);
    let table = ny_table_tax(&schedule, taxable);
    let supplemental = ny_supplemental(year, joint, &schedule, agi, taxable);
    let mut lines = Vec::new();
    if exclusion + government > 0.0 {
        lines.push(("New York pension and annuity exclusions", exclusion + government, 0.0));
    }
    lines.push(("New York income tax", taxable, table));
    if supplemental != 0.0 {
        lines.push(("New York supplemental tax", agi, supplemental));
    }
    Outcome { total: table + supplemental, lines, taxable, agi, gap: 0.0 }
}

/// The point where `measure`, which never falls as `d` rises, reaches `target`; `None` if it is
/// already there or never gets there.
fn crossing(measure: impl Fn(f64) -> f64, target: f64) -> Option<f64> {
    let now = measure(0.0);
    if !target.is_finite() || target <= now {
        return None;
    }
    let mut hi = (target - now).max(1.0);
    for _ in 0..60 {
        if measure(hi) >= target {
            break;
        }
        hi *= 2.0;
    }
    if measure(hi) < target {
        return None;
    }
    let mut lo = 0.0_f64;
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if measure(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo <= 1e-9 * hi.max(1.0) {
            break;
        }
    }
    Some(hi)
}

/// Where the state's tax may turn, as extra ordinary income `d` from where the return stands (us.md
/// §3.8 "Margins"): each edge of the state's schedule met by its taxable income, and the AGI
/// thresholds of its credits and supplemental tax, the standard deduction (where the tax starts),
/// and California's point where the schedule first passes the credits. `at` gives the state outcome
/// with `d` more ordinary income for person `who` of the return (federal tax worked at `d` too), and
/// the room left under New York's $20,000 exclusion for that person is found directly.
pub fn turning_points(year: &YearFigures, input: &Input, who: usize, at: &dyn Fn(f64) -> Option<Outcome>) -> Vec<f64> {
    let share = if input.share.is_finite() && input.share > 0.0 { input.share.min(1.0) } else { 1.0 };
    let joint = input.status == FilingStatus::MarriedFilingJointly;
    let mut taxable_at: Vec<f64> = Vec::new();
    let mut agi_at: Vec<f64> = Vec::new();
    let mut points = Vec::new();
    let mut gap_at = false;
    match Treatment::of(&input.region) {
        Treatment::California => {
            let (brackets, phase_start, personal) = if joint {
                (CA_BRACKETS_JOINT, CA_PHASEOUT_JOINT, CA_CREDIT_PERSONAL_JOINT)
            } else {
                (CA_BRACKETS_SINGLE, CA_PHASEOUT_SINGLE, CA_CREDIT_PERSONAL_SINGLE)
            };
            taxable_at.extend(year.brackets(brackets).iter().map(|(over, _)| *over));
            taxable_at.push(year.get(CA_BHST_THRESHOLD));
            agi_at.push(year.get(if joint { CA_STANDARD_JOINT } else { CA_STANDARD_SINGLE }));
            // The tax starts once the schedule passes the credits (§17.4).
            gap_at = true;
            // The agi here is California AGI + the standard deduction's worth is not needed: the
            // phase-out is on California AGI, which `Outcome::agi` is.
            let step = year.get(CA_PHASEOUT_STEP);
            let reduction = year.get(CA_PHASEOUT_REDUCTION).max(f64::MIN_POSITIVE);
            let start = year.get(phase_start);
            let people = if joint { 2.0 } else { 1.0 };
            for credit in [year.get(personal) / people, year.get(CA_CREDIT_SENIOR)] {
                agi_at.extend([start, start + credit / reduction * step]);
            }
        }
        Treatment::NewYork => {
            let schedule = ny_schedule(year, joint);
            taxable_at.extend(schedule.0.iter().copied().filter(|o| *o > 0.0));
            agi_at.push(year.get(if joint { NY_STANDARD_JOINT } else { NY_STANDARD_SINGLE }));
            let trigger = year.get(NY_SUPPLEMENTAL_TRIGGER);
            let width = year.get(NY_SUPPLEMENTAL_PHASE_IN);
            let offsets = [trigger, year.get(NY_FLAT_TOP_AGI)];
            let row_starts = schedule.0.iter().skip(if joint { 3 } else { 4 }).copied();
            let last = year.get(if joint { NY_JOINT_OFFSET_5 } else { NY_SINGLE_OFFSET_4 });
            for start in offsets.into_iter().chain(row_starts).chain([last]) {
                agi_at.extend([start, start + width]);
            }
            // The person's exclusion stops rising at the cap.
            if let Some(first) = input.members.get(who).filter(|m| m.over_59_half) {
                let room = year.get(NY_PENSION_EXCLUSION) * share - first.pension.max(0.0);
                if room > 0.0 {
                    points.push(room);
                }
            }
        }
        _ => {}
    }
    let measure_taxable = |d: f64| at(d).map_or(0.0, |o| o.taxable);
    let measure_agi = |d: f64| at(d).map_or(0.0, |o| o.agi);
    if gap_at {
        points.extend(crossing(|d| at(d).map_or(0.0, |o| o.gap), 0.0));
    }
    points.extend(taxable_at.into_iter().filter_map(|t| crossing(measure_taxable, t * share)));
    points.extend(agi_at.into_iter().filter_map(|a| crossing(measure_agi, a * share)));
    points
}
