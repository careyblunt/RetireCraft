//! State income tax on one return for one tax year (us.md §17), as a pure computation the `tax`
//! hook calls after the federal one: most states start from federal adjusted gross income (§17.2),
//! so each takes the federal [`Computed`] and works from its AGI.
//!
//! It holds the framework (§17.2), the states with no tax on wages or retirement income (§17.3,
//! with Washington's capital gains excise tax, §17.3.1), the user-entered rate for a state outside
//! the verified set (§17.9; Ohio until its 2026 figures are published, §17.8), California (§17.4),
//! New York (§17.5), Pennsylvania (§17.6), Illinois (§17.7), Georgia (§17.10), North Carolina
//! (§17.11), New Jersey (§17.13) and Virginia (§17.14).
//!
//! **Who owns what (§17.10, §17.13, §17.14).** Where a state works per person, each person's income
//! is what the core attributes to them: an account's income is its owner's and a property's is split
//! by the owners' shares. The model has no jointly owned account, so the 50/50 rule for joint
//! accounts (§9 Q43(c), Q51(a), Q53(c)) never has anything to split.
//!
//! **Stub period (§3.8, §17.2).** State bands, deductions and thresholds scale with the period's
//! share of the year the way the federal ones do. Every state rule here is worked in whole-year
//! terms: the amounts on the return are divided by the share, the tax is worked, and the tax and the
//! amounts shown are multiplied back. That scales every threshold in a rule, such as New York's
//! $107,650 or California's $1,000,000, without a figure for each.
//!
//! **Margins (§3.8).** The state tax joins the federal one in the marginal rate and the distance to
//! the next change ([`turning_points`]).

use retirecraft_core::Date;

use crate::federal::Computed;
use crate::figures::{CAPITAL_LOSS_LIMIT, YearFigures};
use crate::kinds::{NEW_JERSEY, NO_INCOME_TAX_STATES, OTHER_STATE};
use crate::rules::{FilingStatus, NJ_CONVERSION_EXCLUDED, NJ_EXCLUSION_STATUTE_UNREAD};
use crate::state_figures::{
    CA_BHST_RATE, CA_BHST_THRESHOLD, CA_BRACKETS_JOINT, CA_BRACKETS_SINGLE, CA_CREDIT_PERSONAL_JOINT,
    CA_CREDIT_PERSONAL_SINGLE, CA_CREDIT_SENIOR, CA_PHASEOUT_JOINT, CA_PHASEOUT_REDUCTION, CA_PHASEOUT_SINGLE,
    CA_PHASEOUT_STEP, CA_STANDARD_JOINT, CA_STANDARD_SINGLE, GA_EARNED_CAP, GA_EXCLUSION_62, GA_EXCLUSION_65, GA_RATE,
    GA_STANDARD_JOINT, GA_STANDARD_SINGLE, IL_EXEMPTION, IL_EXEMPTION_AGE, IL_EXEMPTION_LIMIT_JOINT,
    IL_EXEMPTION_LIMIT_SINGLE, IL_RATE, NC_RATE, NC_STANDARD_JOINT, NC_STANDARD_SINGLE, NJ_BRACKETS_JOINT,
    NJ_BRACKETS_SINGLE, NJ_EARNED_LIMIT, NJ_EXCLUSION_JOINT, NJ_EXCLUSION_SINGLE, NJ_EXEMPTION, NJ_EXEMPTION_AGE,
    NJ_FILING_JOINT, NJ_FILING_SINGLE, NJ_JOINT_SUBTRACT, NJ_SHARE_2_JOINT, NJ_SHARE_2_SINGLE, NJ_SHARE_3_JOINT,
    NJ_SHARE_3_SINGLE, NJ_SINGLE_SUBTRACT, NJ_TIER_1, NJ_TIER_2, NJ_TIER_3, NY_FLAT_TOP_AGI, NY_FLAT_TOP_RATE,
    NY_JOINT_BASE, NY_JOINT_BENEFIT, NY_JOINT_OFFSET_5, NY_JOINT_OVER, NY_PENSION_EXCLUSION, NY_RATES, NY_SINGLE_BASE,
    NY_SINGLE_BENEFIT, NY_SINGLE_OFFSET_4, NY_SINGLE_OVER, NY_STANDARD_JOINT, NY_STANDARD_SINGLE,
    NY_SUPPLEMENTAL_PHASE_IN, NY_SUPPLEMENTAL_TRIGGER, PA_RATE, VA_AGE_DEDUCTION, VA_AGE_DEDUCTION_START_JOINT,
    VA_AGE_DEDUCTION_START_SINGLE, VA_BRACKETS, VA_EXEMPTION, VA_EXEMPTION_AGE, VA_FILING_JOINT, VA_FILING_SINGLE,
    VA_STANDARD_JOINT, VA_STANDARD_SINGLE, WA_DEDUCTION, WA_HIGH_THRESHOLD, WA_RATE, WA_RATE_HIGH,
};

/// The states taxed at the rate the user enters (us.md §17.8, §17.9): Ohio until its 2026 figures
/// are published, and every state outside the verified set.
pub const USER_RATE_STATES: &[&str] = &["oh", OTHER_STATE];

/// California (us.md §17.4).
pub const CALIFORNIA: &str = "ca";
/// New York (us.md §17.5).
pub const NEW_YORK: &str = "ny";
/// Washington (us.md §17.3.1).
pub const WASHINGTON: &str = "wa";
/// Pennsylvania (us.md §17.6).
pub const PENNSYLVANIA: &str = "pa";
/// Illinois (us.md §17.7).
pub const ILLINOIS: &str = "il";
/// Georgia (us.md §17.10).
pub const GEORGIA: &str = "ga";
/// North Carolina (us.md §17.11).
pub const NORTH_CAROLINA: &str = "nc";
/// Virginia (us.md §17.14).
pub const VIRGINIA: &str = "va";

/// Illinois's further exemption is for anyone who "turned 65 at any point during the tax year"
/// (us.md §17.7 [S95]).
const IL_AGE: i32 = 65;
/// Georgia's exclusion starts at 62 and rises at 65, each age counting if reached by 31 December
/// (us.md §17.10 [S99 p. 24], decided §9 Q43(a)).
const GA_AGE_LOW: i32 = 62;
/// See [`GA_AGE_LOW`].
const GA_AGE_HIGH: i32 = 65;
/// New Jersey's exclusions need 62 on the last day of the tax year (us.md §17.13 [S121 p. 20]; the
/// milestone `us.nj_age_62`, §18).
const NJ_AGE_EXCLUSION: i32 = 62;
/// New Jersey's further exemption needs 65 on the last day of the tax year (us.md §17.13 [S121]).
const NJ_AGE_EXEMPTION: i32 = 65;
/// Virginia's age rules count someone 65 who is 65 on or before 1 January of the next year, so for
/// 2026 born on or before 1 January 1962 (us.md §17.14 [S135 pp. 9–10], accepted §9 Q53(a)).
const VA_AGE: i32 = 65;
/// Born on or before this day, the Virginia age deduction has no income test (us.md §17.14 [S132
/// (5)]).
const VA_OLD_BORN_BY: Date = Date { year: 1939, month: 1, day: 1 };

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
    /// Pennsylvania (§17.6).
    Pennsylvania,
    /// Illinois (§17.7).
    Illinois,
    /// Georgia (§17.10).
    Georgia,
    /// North Carolina (§17.11).
    NorthCarolina,
    /// New Jersey (§17.13).
    NewJersey,
    /// Virginia (§17.14).
    Virginia,
    /// A code the pack does not list, which `prepare` refuses: no tax is computed for it.
    Unlisted,
}

impl Treatment {
    /// How `region` is taxed (§17.2); a region the pack does not list is not computed, never taxed
    /// at the user's rate.
    pub fn of(region: &str) -> Self {
        match region {
            CALIFORNIA => Self::California,
            NEW_YORK => Self::NewYork,
            WASHINGTON => Self::Washington,
            PENNSYLVANIA => Self::Pennsylvania,
            ILLINOIS => Self::Illinois,
            GEORGIA => Self::Georgia,
            NORTH_CAROLINA => Self::NorthCarolina,
            NEW_JERSEY => Self::NewJersey,
            VIRGINIA => Self::Virginia,
            r if NO_INCOME_TAX_STATES.contains(&r) => Self::NoTax,
            r if USER_RATE_STATES.contains(&r) => Self::UserRate,
            // A code the pack does not list at all (which `prepare` refuses): its tax is not
            // computed, and the run says so (rule 15).
            _ => Self::Unlisted,
        }
    }
}

/// What one person on the return brings to a state's rules, each amount with the year to date
/// counted first (us.md §3.8 "Stub period").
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
    /// The date of birth, for each state's age test.
    pub birth: Option<Date>,
    /// Vested in a Bailey plan (us.md §17.11, §9 Q46(a)).
    pub bailey_vested: bool,
    /// `Earnings`, before any contribution comes off.
    pub earnings: f64,
    /// Pre-tax elective deferrals, which come off federal wages (us.md §11.7).
    pub deferred_wages: f64,
    /// Of which to a traditional 401(k) or 403(b) (us.md §17.13).
    pub deferred_401k: f64,
    /// Everything that comes off federal income: deferrals and the IRA and HSA deductions (§11.7).
    pub pre_tax: f64,
    /// `Interest`.
    pub interest: f64,
    /// `Dividends`.
    pub dividends: f64,
    /// `Rental`; a loss is negative.
    pub rental: f64,
    /// `PropertyGain`; a loss is negative.
    pub property_gain: f64,
    /// The loss carried in from earlier years, already netted in `realised_gain` (us.md §13.1).
    pub carried: f64,
    /// The early part of a Roth withdrawal, which bears the additional tax (us.md §4.4).
    pub early: f64,
    /// Any other pack income.
    pub other: f64,
    /// The part of `pension` Pennsylvania taxes (us.md §17.6).
    pub pa_taxable: f64,
    /// Roth conversions this tax year, part of `pension` (us.md §5.4).
    pub converted: f64,
}

impl Member {
    /// The amounts divided by `share`, for whole-year terms.
    fn whole(&self, share: f64) -> Self {
        Self {
            pension: self.pension / share,
            government: self.government / share,
            realised_gain: self.realised_gain / share,
            earnings: self.earnings / share,
            deferred_wages: self.deferred_wages / share,
            deferred_401k: self.deferred_401k / share,
            pre_tax: self.pre_tax / share,
            interest: self.interest / share,
            dividends: self.dividends / share,
            rental: self.rental / share,
            property_gain: self.property_gain / share,
            carried: self.carried / share,
            early: self.early / share,
            other: self.other / share,
            pa_taxable: self.pa_taxable / share,
            converted: self.converted / share,
            ..*self
        }
    }

    /// Every gain and loss of the person as it stands before a state's rules: realised and on
    /// property, with no loss carried in.
    fn gains_before_carry(&self) -> f64 {
        self.realised_gain + self.carried + self.property_gain
    }

    /// Retirement income: pensions, annuities and withdrawals, government pensions, and the early
    /// part of a Roth withdrawal.
    fn retirement(&self) -> f64 {
        self.pension + self.government + self.early
    }

    /// Whether the person reaches `age` by 31 December of `tax_year`.
    fn reaches(&self, age: i32, tax_year: i32) -> bool {
        self.birth.is_some_and(|b| b.year.saturating_add(age) <= tax_year)
    }
}

/// What a state needs of the return, beside the federal computation.
#[derive(Clone, Debug)]
pub struct Input {
    /// The state (us.md §17.2).
    pub region: String,
    /// The filing status the state return uses: the federal one (§17.2).
    pub status: FilingStatus,
    /// The tax year.
    pub tax_year: i32,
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

/// A point where a state's tax may turn: a measure of the return that rises with income, and the
/// value at which the tax turns (us.md §3.8 "Margins"). The margin finds the income at which the
/// measure reaches it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    /// The measure as the return stands.
    pub measure: f64,
    /// Where the tax turns.
    pub at: f64,
}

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
    /// Further points where the tax may turn, in the same order however the income changes.
    pub turns: Vec<Turn>,
    /// What the run must say about this return (rule 15): a warning code and the amount it is about.
    pub notes: Vec<(&'static str, f64)>,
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
        members: input.members.iter().map(|m| m.whole(share)).collect(),
        // The federal return nets losses to at most $3,000 on the period's income (§13.1).
        loss_limit: year.get(CAPITAL_LOSS_LIMIT) / share,
        joint: input.status == FilingStatus::MarriedFilingJointly,
        tax_year: input.tax_year,
    };
    let mut out = match Treatment::of(&input.region) {
        Treatment::Unlisted => return None,
        Treatment::NoTax => Outcome {
            lines: vec![("No state income tax on wages or retirement income", 0.0, 0.0)],
            ..Outcome::default()
        },
        Treatment::Washington => washington(year, &whole),
        Treatment::UserRate => user_rate(input.rate.unwrap_or(0.0), &whole),
        Treatment::California => california(year, input, &whole),
        Treatment::NewYork => new_york(year, input, &whole),
        Treatment::Pennsylvania => pennsylvania(year, &whole),
        Treatment::Illinois => illinois(year, &whole),
        Treatment::Georgia => georgia(year, &whole),
        Treatment::NorthCarolina => north_carolina(year, &whole),
        Treatment::NewJersey => new_jersey(year, &whole),
        Treatment::Virginia => virginia(year, &whole),
    };
    out.total *= share;
    out.taxable *= share;
    out.agi *= share;
    out.gap *= share;
    for line in &mut out.lines {
        line.1 *= share;
        line.2 *= share;
    }
    for turn in &mut out.turns {
        turn.measure *= share;
        turn.at *= share;
    }
    for note in &mut out.notes {
        note.1 *= share;
    }
    Some(out)
}

/// The return in whole-year terms.
struct Whole {
    agi: f64,
    benefits: f64,
    members: Vec<Member>,
    /// The most net loss federal AGI takes (us.md §13.1), in whole-year terms.
    loss_limit: f64,
    joint: bool,
    tax_year: i32,
}

impl Whole {
    /// Federal AGI less the taxable part of Social Security, where most states start (§17.2).
    fn agi_less_benefits(&self) -> f64 {
        self.agi - self.benefits
    }

    /// The people on the return.
    fn people(&self) -> f64 {
        self.members.len() as f64
    }

    /// How many of them `counts`.
    fn count(&self, counts: impl Fn(&Member) -> bool) -> f64 {
        self.members.iter().filter(|m| counts(m)).count() as f64
    }

    /// Each person's share of the net gain as it enters federal AGI (us.md §17.10, §9 Q43(c)): their
    /// own gains and losses, with the loss carried in; where the return's net loss is over the
    /// federal limit, each person's part is scaled so the parts add up to the limit.
    fn gains_in_agi(&self) -> Vec<f64> {
        let own: Vec<f64> = self.members.iter().map(|m| m.realised_gain + m.property_gain).collect();
        let net: f64 = own.iter().sum();
        let allowed = net.max(-self.loss_limit);
        let scale = if net < allowed { allowed / net } else { 1.0 };
        own.into_iter().map(|g| g * scale).collect()
    }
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
        ..Outcome::default()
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
    Outcome { total, lines, taxable, agi, gap: schedule - credits, ..Outcome::default() }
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
    Outcome { total: table + supplemental, lines, taxable, agi, ..Outcome::default() }
}

/// The joint figure on a joint return, the single one otherwise.
fn pick(year: &YearFigures, joint: bool, joint_name: &str, single_name: &str) -> f64 {
    year.get(if joint { joint_name } else { single_name })
}

/// Turns at each edge above zero of a schedule's bands, met by `measure` (us.md §3.8 "Margins").
fn band_turns(rows: &[(f64, f64)], measure: f64) -> impl Iterator<Item = Turn> + '_ {
    rows.iter().filter(|(over, _)| *over > 0.0).map(move |(over, _)| Turn { measure, at: *over })
}

/// Pennsylvania (us.md §17.6): 3.07% of each person's classes of income, worked separately for each
/// spouse [S73 p. 7], with no deduction and no exemption. PA does not start from federal AGI [S74]:
/// - compensation is `Earnings` with no pre-tax deferral taken off, since PA taxes employee
///   contributions when they are made [S74 Gross Compensation];
/// - interest, dividends and net rent, a net loss counting as nothing, since a loss in one class
///   can't reduce another [S74 Brief Overview];
/// - net gains from the disposition of property, realised and on property, floored at zero, with no
///   loss carried in or back [S74];
/// - retirement income only where PA taxes it [S72 §301; S74]: what `pa_taxable` holds (a withdrawal
///   or conversion from an account whose access is `Penalised`, or from an employer plan before the
///   owner's retirement month), and the early part of a Roth withdrawal, which bears the penalty;
/// - Social Security is not taxable [S74].
///
/// Tax forgiveness and PA basis in plan contributions are not modelled (§10).
///
/// The margin adds its dollar to `pension`, which PA leaves out, so it shows no PA tax on the next
/// dollar: a withdrawal PA would tax (before separation from an employer plan, or penalised) is
/// recorded as `pa_taxable` by the withdrawal hook, which the margin's extra dollar does not pass
/// through, so its PA tax is not in the margin.
fn pennsylvania(year: &YearFigures, w: &Whole) -> Outcome {
    let base: f64 = w
        .members
        .iter()
        .map(|m| {
            m.earnings.max(0.0)
                + m.interest.max(0.0)
                + m.dividends.max(0.0)
                + m.rental.max(0.0)
                + m.gains_before_carry().max(0.0)
                + m.pa_taxable.max(0.0)
                + m.early.max(0.0)
        })
        .sum();
    let tax = year.get(PA_RATE) * base;
    Outcome {
        total: tax,
        lines: vec![("Pennsylvania income tax", base, tax)],
        taxable: base,
        agi: base,
        ..Outcome::default()
    }
}

/// Illinois (us.md §17.7): 4.95% of federal AGI less taxable Social Security, less retirement income
/// to the extent it is in federal AGI, with no age condition [S77; S75 line 5] (a `DefinedBenefit`
/// pension included, decided §9 Q31), less the exemptions [S75 line 10; S95]: $2,925 a person and
/// $1,000 more for each person who turns 65 during the year, none at all above $250,000 of federal
/// AGI ($500,000 joint). Capital gains are taxed at the flat rate [S75].
fn illinois(year: &YearFigures, w: &Whole) -> Outcome {
    let retirement: f64 = w.members.iter().map(Member::retirement).sum::<f64>().max(0.0);
    let limit = pick(year, w.joint, IL_EXEMPTION_LIMIT_JOINT, IL_EXEMPTION_LIMIT_SINGLE);
    let aged = w.count(|m| m.reaches(IL_AGE, w.tax_year));
    let exemptions =
        if w.agi > limit { 0.0 } else { year.get(IL_EXEMPTION) * w.people() + year.get(IL_EXEMPTION_AGE) * aged };
    let before = w.agi_less_benefits() - retirement - exemptions;
    let taxable = before.max(0.0);
    let tax = year.get(IL_RATE) * taxable;
    let mut lines = Vec::new();
    if retirement > 0.0 {
        lines.push(("Illinois retirement income subtraction", retirement, 0.0));
    }
    lines.push(("Illinois income tax", taxable, tax));
    // The exemptions go at the AGI limit, a step in the tax; the tax starts once the exemptions are
    // used up.
    let turns = vec![Turn { measure: w.agi, at: limit }, Turn { measure: before, at: 0.0 }];
    Outcome { total: tax, lines, taxable, agi: w.agi_less_benefits(), turns, ..Outcome::default() }
}

/// Georgia (us.md §17.10): 4.99% of federal AGI less taxable Social Security [S99 p. 22], less each
/// person's retirement income exclusion, less the standard deduction [S101 §2-3]. No personal
/// exemption and no addition for age [S99 p. 16; S112 p. 9].
///
/// **The exclusion, per person** [S99 pp. 21, 24; S100 Sch. 1 p. 2; S101 (xiii)–(xiv)]: from the year
/// a person reaches 62, the least of the cap ($35,000 at 62–64, $65,000 at 65 or over, $70,000 from
/// 2027) and their earned income up to $5,000 [S105 (E)(i)] plus their other retirement income:
/// interest, dividends, their part of the net gain as federal AGI takes it, net rent, pensions,
/// annuities and withdrawals (Roth conversions included, decided §9 Q43(b)) and other income. The
/// earned part and the rest are each floored at zero [S100]; neither spouse uses the other's unused
/// amount [S109] (inferred; §9 Q61).
fn georgia(year: &YearFigures, w: &Whole) -> Outcome {
    let gains = w.gains_in_agi();
    let earned_cap = year.get(GA_EARNED_CAP);
    let mut exclusion = 0.0;
    let mut turns = Vec::new();
    for (m, g) in w.members.iter().zip(gains) {
        let eligible = m.reaches(GA_AGE_LOW, w.tax_year);
        let cap =
            if m.reaches(GA_AGE_HIGH, w.tax_year) { year.get(GA_EXCLUSION_65) } else { year.get(GA_EXCLUSION_62) };
        let earned = earned_cap.min((m.earnings - m.deferred_wages).max(0.0));
        let unearned = m.interest + m.dividends + g + m.rental + m.retirement() + m.other;
        let own = if eligible { cap.min(earned + unearned.max(0.0)) } else { 0.0 };
        exclusion += own;
        // Where the person's other income starts to count, and where the exclusion is full; none for
        // someone under 62. The earned income cap is not met by more pension income, so it is no turn
        // of the margin.
        let (counts_from, full_at) = if eligible { (0.0, cap) } else { (f64::INFINITY, f64::INFINITY) };
        turns.push(Turn { measure: unearned, at: counts_from });
        turns.push(Turn { measure: earned + unearned.max(0.0), at: full_at });
    }
    let standard = pick(year, w.joint, GA_STANDARD_JOINT, GA_STANDARD_SINGLE);
    let before = w.agi_less_benefits() - exclusion - standard;
    let taxable = before.max(0.0);
    let tax = year.get(GA_RATE) * taxable;
    turns.push(Turn { measure: before, at: 0.0 });
    let mut lines = Vec::new();
    if exclusion > 0.0 {
        lines.push(("Georgia retirement income exclusion", exclusion, 0.0));
    }
    lines.push(("Georgia income tax", taxable, tax));
    Outcome { total: tax, lines, taxable, agi: w.agi_less_benefits(), turns, ..Outcome::default() }
}

/// North Carolina (us.md §17.11): 3.99% of federal AGI less taxable Social Security [S113 p. 18
/// line 19], less the Bailey deduction, less the standard deduction [S113 p. 14]. No personal
/// exemption, no addition for age, and no other retirement deduction [S113 pp. 14, 18–20]: private
/// pensions, IRAs, early withdrawals and Roth conversions are taxed, and gains at the flat rate
/// (inferred; §9 Q46(c)).
///
/// **Bailey** [S113 p. 18 line 20]: the government pension of a person vested in a Bailey plan is
/// left out in full (decided, §9 Q46(a)). The State 401(k) and 457 route and uniformed services
/// retired pay are not modelled (§10, §9 Q46(b)).
fn north_carolina(year: &YearFigures, w: &Whole) -> Outcome {
    let bailey: f64 = w.members.iter().filter(|m| m.bailey_vested).map(|m| m.government.max(0.0)).sum();
    let standard = pick(year, w.joint, NC_STANDARD_JOINT, NC_STANDARD_SINGLE);
    let before = w.agi_less_benefits() - bailey - standard;
    let taxable = before.max(0.0);
    let tax = year.get(NC_RATE) * taxable;
    let mut lines = Vec::new();
    if bailey > 0.0 {
        lines.push(("North Carolina Bailey retirement deduction", bailey, 0.0));
    }
    lines.push(("North Carolina income tax", taxable, tax));
    let turns = vec![Turn { measure: before, at: 0.0 }];
    Outcome { total: tax, lines, taxable, agi: w.agi_less_benefits(), turns, ..Outcome::default() }
}

/// New Jersey's tax on taxable income `x` (us.md §17.13 [S121 p. 63]): "Multiply, then subtract", the
/// band's rate times `x` less the band's printed amount.
fn nj_schedule_tax(rows: &[(f64, f64)], subtract: &[f64], x: f64) -> f64 {
    let Some(band) = rows.iter().rposition(|(over, _)| *over < x) else { return 0.0 };
    match (rows.get(band), subtract.get(band)) {
        (Some((_, rate)), Some(less)) => rate * x - less,
        _ => 0.0,
    }
}

/// New Jersey (us.md §17.13). NJ does not start from federal AGI: it adds categories of income, a net
/// loss in one counting as nothing [S121 pp. 7–8, 12]:
/// - wages are `Earnings` less traditional 401(k) deferrals only [S121 p. 8 line 15; S124 p. 8];
/// - interest, dividends, net gains (realised and on property, netted on the return, no loss carried
///   in or back; decided §9 Q51(b)) and net rent;
/// - pensions, annuities and withdrawals, Roth conversions included, at the federal amounts (NJ basis
///   is not tracked, `us.nj_basis_not_tracked`, decided §9 Q50(b)), and government pensions;
/// - other income. Social Security is exempt [S121 p. 8].
///
/// **Exclusions** [S121 p. 20, Worksheet D; S124 pp. 18–25], for a return with someone 62 or over on
/// 31 December and total income of $150,000 or less: the pension exclusion of their retirement
/// income, whole up to $100,000 ($75,000 single) where total income is $100,000 or less, then 50%
/// (37.5%) and 25% (18.75%) of it; and the other retirement income exclusion where earned income is
/// $3,000 or less, the maximum's unused part limited to their income, the maximum being a share of
/// total income above $100,000 (decided §9 Q49, with `us.nj_exclusion_statute_unread`). A conversion
/// at 62 or over is excluded as the forms allow (decided §9 Q50(a), `us.nj_conversion_excluded`).
///
/// **The tax** [S121 lines 6–7, 30–39]: none if NJ gross income is at or below $20,000 ($10,000
/// single) (inferred, decided §9 Q58); otherwise the schedule on gross income less $1,000 for each
/// filer and $1,000 more for each filer 65 or over on 31 December.
fn new_jersey(year: &YearFigures, w: &Whole) -> Outcome {
    let joint = w.joint;
    let wages_of = |m: &Member| (m.earnings - m.deferred_401k).max(0.0);
    let wages: f64 = w.members.iter().map(wages_of).sum();
    let interest: f64 = w.members.iter().map(|m| m.interest).sum();
    let dividends: f64 = w.members.iter().map(|m| m.dividends).sum();
    let gains = w.members.iter().map(Member::gains_before_carry).sum::<f64>().max(0.0);
    let rental = w.members.iter().map(|m| m.rental).sum::<f64>().max(0.0);
    let retirement: f64 = w.members.iter().map(Member::retirement).sum();
    let other: f64 = w.members.iter().map(|m| m.other).sum();
    let total = wages + interest + dividends + gains + rental + retirement + other;

    let qualifies = |m: &&Member| m.reaches(NJ_AGE_EXCLUSION, w.tax_year);
    let any = w.members.iter().any(|m| qualifies(&m));
    let qualified_retirement: f64 = w.members.iter().filter(qualifies).map(Member::retirement).sum();
    // The income of the people who qualify, by category as total income counts it (§9 Q51(a)).
    let qualified_income: f64 = w
        .members
        .iter()
        .filter(qualifies)
        .map(|m| {
            wages_of(m)
                + m.interest
                + m.dividends
                + m.gains_before_carry().max(0.0)
                + m.rental.max(0.0)
                + m.retirement()
                + m.other
        })
        .sum::<f64>()
        .min(total);
    let (tier_1, tier_2, tier_3) = (year.get(NJ_TIER_1), year.get(NJ_TIER_2), year.get(NJ_TIER_3));
    let full = pick(year, joint, NJ_EXCLUSION_JOINT, NJ_EXCLUSION_SINGLE);
    let share_2 = pick(year, joint, NJ_SHARE_2_JOINT, NJ_SHARE_2_SINGLE);
    let share_3 = pick(year, joint, NJ_SHARE_3_JOINT, NJ_SHARE_3_SINGLE);
    let in_tier = |whole: f64, of: f64| {
        if total <= tier_1 {
            whole
        } else if total <= tier_2 {
            share_2 * of
        } else {
            share_3 * of
        }
    };
    let open = any && total <= tier_3;
    let pension_exclusion =
        if open { in_tier(qualified_retirement.min(full), qualified_retirement).max(0.0) } else { 0.0 };
    // Worksheet D: the maximum is a share of total income above the first tier (decided, §9 Q49).
    let maximum = in_tier(full, total);
    let earned_limit = year.get(NJ_EARNED_LIMIT);
    let other_exclusion = if open && wages <= earned_limit {
        (maximum - pension_exclusion).max(0.0).min((qualified_income - pension_exclusion).max(0.0))
    } else {
        0.0
    };
    let gross = (total - pension_exclusion - other_exclusion).max(0.0);
    let threshold = pick(year, joint, NJ_FILING_JOINT, NJ_FILING_SINGLE);
    let aged = w.count(|m| m.reaches(NJ_AGE_EXEMPTION, w.tax_year));
    let exemptions = year.get(NJ_EXEMPTION) * w.people() + year.get(NJ_EXEMPTION_AGE) * aged;
    let before = gross - exemptions;
    let taxable = before.max(0.0);
    let (rows, names): (&[(f64, f64)], &[&str]) = if joint {
        (year.brackets(NJ_BRACKETS_JOINT), &NJ_JOINT_SUBTRACT)
    } else {
        (year.brackets(NJ_BRACKETS_SINGLE), &NJ_SINGLE_SUBTRACT)
    };
    let subtract: Vec<f64> = names.iter().map(|n| year.get(n)).collect();
    // At or below the filing threshold there is no tax (§9 Q58).
    let tax = if gross <= threshold { 0.0 } else { nj_schedule_tax(rows, &subtract, taxable).max(0.0) };

    let mut notes = Vec::new();
    if other_exclusion > 0.0 && total > tier_1 {
        notes.push((NJ_EXCLUSION_STATUTE_UNREAD, other_exclusion));
    }
    let converted: f64 = w.members.iter().filter(qualifies).map(|m| m.converted).sum();
    if pension_exclusion > 0.0 && converted > 0.0 {
        notes.push((NJ_CONVERSION_EXCLUDED, converted.min(pension_exclusion)));
    }
    // The exclusion lines show what they take off income, with no tax of their own.
    let mut lines = Vec::new();
    if pension_exclusion > 0.0 {
        lines.push(("New Jersey pension exclusion", pension_exclusion, 0.0));
    }
    if other_exclusion > 0.0 {
        lines.push(("New Jersey other retirement income exclusion", other_exclusion, 0.0));
    }
    lines.push(("New Jersey income tax", taxable, tax));

    // §17.13 "Cliffs": the tiers of total income, the earned income limit, the filing threshold;
    // and where the pension exclusion is full and where the other exclusion's two limits cross.
    let mut turns = vec![
        Turn { measure: total, at: tier_1 },
        Turn { measure: total, at: tier_2 },
        Turn { measure: total, at: tier_3 },
        Turn { measure: wages, at: earned_limit },
        Turn { measure: gross, at: threshold },
        Turn { measure: qualified_retirement, at: full },
        Turn { measure: qualified_income - maximum, at: 0.0 },
        Turn { measure: maximum - qualified_income, at: 0.0 },
    ];
    turns.extend(band_turns(rows, before));
    Outcome { total: tax, lines, taxable, agi: gross, turns, notes, ..Outcome::default() }
}

/// Virginia (us.md §17.14). *X* is federal AGI less taxable Social Security [S131 (3)], the
/// household's on a joint return.
/// - **Age deduction** [S132 (5)], per person (decided §9 Q52(b)): $12,000 for someone born on or
///   before 1 January 1939; $12,000 less the excess of *X* over $50,000 ($75,000 married) for anyone
///   else 65 by the age date.
/// - **Filing threshold** [S128 (A)]: no tax if *X* (VAGI plus the age deduction, as the statute
///   reads; decided §9 Q52(a)) is under $11,950 ($23,900 joint).
/// - **Taxable income** = VAGI less the standard deduction [S132 (1)(b)] and the exemptions, $930 a
///   person and $800 more for each person 65 or over [S132 (2)]; one schedule for every status
///   [S127].
/// - **Spouse Tax Adjustment** on a joint return [S135 p. 12; S133 (B)(2)]: the tax saved by taxing
///   the lower spouse's part apart, capped at the schedule's own $257.50 (decided §9 Q52(c)), when
///   both spouses have income above their exemptions. Each spouse's VAGI is their own income in
///   federal AGI less their age deduction (accepted §9 Q53(c)).
///
/// Pensions, IRAs, early withdrawals, conversions and gains are taxed as in federal AGI (§17.14
/// "Income"); the credits and narrow subtractions are not modelled (§10).
fn virginia(year: &YearFigures, w: &Whole) -> Outcome {
    let joint = w.joint;
    let x = w.agi_less_benefits();
    let full = year.get(VA_AGE_DEDUCTION);
    let start = pick(year, joint, VA_AGE_DEDUCTION_START_JOINT, VA_AGE_DEDUCTION_START_SINGLE);
    let age_date = Date { year: w.tax_year.saturating_sub(VA_AGE - 1), month: 1, day: 1 };
    let old = |m: &Member| m.birth.is_some_and(|b| b <= VA_OLD_BORN_BY);
    let aged = |m: &Member| m.birth.is_some_and(|b| b <= age_date);
    let reduced = (full - (x - start).max(0.0)).max(0.0);
    let deduction_of = |m: &Member| {
        if old(m) {
            full
        } else if aged(m) {
            reduced
        } else {
            0.0
        }
    };
    let deduction: f64 = w.members.iter().map(deduction_of).sum();
    let vagi = x - deduction;
    let threshold = pick(year, joint, VA_FILING_JOINT, VA_FILING_SINGLE);
    let standard = pick(year, joint, VA_STANDARD_JOINT, VA_STANDARD_SINGLE);
    let (each, extra) = (year.get(VA_EXEMPTION), year.get(VA_EXEMPTION_AGE));
    let exemptions = each * w.people() + extra * w.count(aged);
    let before = vagi - standard - exemptions;
    let taxable = before.max(0.0);
    let rows = year.brackets(VA_BRACKETS);
    let schedule = |v: f64| schedule_tax(rows, v.max(0.0));
    let on_schedule = schedule(taxable);

    let mut turns = vec![
        Turn { measure: x, at: threshold },
        Turn { measure: x, at: start },
        Turn { measure: x, at: start + full },
        Turn { measure: before, at: 0.0 },
    ];
    turns.extend(band_turns(rows, before));

    // The Spouse Tax Adjustment (§17.14 "STA"): each spouse's VAGI less their own exemptions.
    let mut adjustment = 0.0;
    if joint && let [first, second] = w.members.as_slice() {
        let gains = w.gains_in_agi();
        // A spouse's VAGI less their exemptions, *L*.
        let own = |m: &Member, g: f64| {
            m.earnings + m.interest + m.dividends + g + m.rental + m.retirement() + m.other
                - m.pre_tax
                - deduction_of(m)
                - each
                - if aged(m) { extra } else { 0.0 }
        };
        let left = own(first, gains.first().copied().unwrap_or(0.0));
        let right = own(second, gains.get(1).copied().unwrap_or(0.0));
        let lower = left.min(right);
        let half = 0.5 * taxable;
        let raw = on_schedule - schedule(lower.min(half)) - schedule((taxable - lower).max(half));
        // The cap is the schedule's: the top rate on the top band's start less the tax there.
        let cap = rows.last().map_or(0.0, |(over, rate)| rate * over - schedule(*over));
        if left > 0.0 && right > 0.0 {
            adjustment = raw.max(0.0).min(cap);
        }
        turns.extend([Turn { measure: left, at: 0.0 }, Turn { measure: right, at: 0.0 }]);
        turns.extend([Turn { measure: lower - half, at: 0.0 }, Turn { measure: half - lower, at: 0.0 }]);
        turns.extend([Turn { measure: raw, at: cap }, Turn { measure: -raw, at: -cap }]);
        turns.extend([Turn { measure: raw, at: 0.0 }, Turn { measure: -raw, at: 0.0 }]);
        for measure in [lower, half, taxable - lower] {
            turns.extend(band_turns(rows, measure));
        }
    }

    let below = x < threshold;
    let tax = if below { 0.0 } else { on_schedule - adjustment };
    let mut lines = Vec::new();
    if deduction > 0.0 {
        lines.push(("Virginia age deduction", deduction, 0.0));
    }
    lines.push(("Virginia income tax", taxable, if below { 0.0 } else { on_schedule }));
    if !below && adjustment > 0.0 {
        lines.push(("Virginia spouse tax adjustment", taxable, -adjustment));
    }
    Outcome { total: tax, lines, taxable, agi: vagi, turns, ..Outcome::default() }
}

/// The point where `measure`, which never falls as `d` rises, reaches `target`; `None` if it is
/// already there or never gets there.
fn crossing(measure: impl Fn(f64) -> f64, target: f64) -> Option<f64> {
    bracket(measure, target).map(|(_, hi)| hi)
}

/// The two ends of a narrow interval around where `measure` reaches `target`: below it at the
/// first, at or past it at the second.
fn bracket(measure: impl Fn(f64) -> f64, target: f64) -> Option<(f64, f64)> {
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
    Some((lo, hi))
}

/// Where the state's tax may turn, as extra ordinary income `d` from where the return stands (us.md
/// §3.8 "Margins"): each edge of the state's schedule met by its taxable income, and the AGI
/// thresholds of its credits and supplemental tax, the standard deduction (where the tax starts),
/// California's point where the schedule first passes the credits, and each turn the other states
/// name ([`Outcome::turns`]): their deductions and exemptions, bands, exclusions, phase-outs and
/// cliffs. `at` gives the state outcome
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
    // Each further turn the state names (§17.6–§17.14), taken just before the measure reaches it:
    // where a step in the tax lies, such as New Jersey's tiers or Virginia's filing threshold, the
    // step then lies just after the point, where the margin looks for the change.
    if let Some(now) = at(0.0) {
        for (i, turn) in now.turns.iter().enumerate() {
            let measure = |d: f64| at(d).and_then(|o| o.turns.get(i).map(|t| t.measure)).unwrap_or(0.0);
            // A measure exactly on its point turns on the next dollar: a point at nil, which the
            // margin reads as a step at the income itself.
            if turn.at.is_finite() && (turn.measure - turn.at).abs() <= 1e-9 * turn.at.abs().max(1.0) {
                points.push(0.0);
            }
            points.extend(bracket(measure, turn.at).map(|(lo, _)| lo));
        }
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
