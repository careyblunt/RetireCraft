//! Federal income tax on one return for one tax year (us.md §3), as a pure computation the `tax`
//! hook calls: the order of operations of us.md §3.8, the rate schedules (§3.2), the standard
//! deduction and its addition for age (§3.4), long-term gains and qualified dividends stacked on
//! top of ordinary income (§3.5), the deduction for seniors and its phase-out (§3.6), the net
//! investment income tax (§3.7), and the §72(t) additional tax on the early part of a withdrawal
//! (§4.3, §4.4, §8 U1; #66).
//!
//! **Social Security (§12.7, #82).** The taxable part of the year's benefits joins AGI by the
//! provisional-income rule ([`crate::social_security::taxable_benefits`]), worked from AGI without
//! it (§3.8 step 3).
//!
//! **Capital losses (§13.1, #109).** A net loss counts against other income to $3,000 a year;
//! [`carry_forward`] works out what is left for the next year. The loss brought forward arrives in
//! `ReturnIncome::gains`, netted with the year's gains (§13.1 "Netting in `tax`"). State tax is [`crate::state`] (#83).
//!
//! **Margins (§3.8, docs/07 §6.2, §6.3).** The marginal rate is the rate on the next dollar of
//! `PensionTaxable` income through the whole computation, so it includes the gains pushed from 0%
//! to 15% (§3.5), the seniors-deduction phase-out (§3.6) and the NIIT (§3.7). The next threshold is
//! found from the points where any part of the computation may turn (each bracket edge, the gains
//! limits, the phase-out's start and end, the NIIT threshold, the provisional-income tiers, and
//! where the worksheet and the schedule cross), checked against the tax at each candidate.

use crate::figures::{
    AGE_ADDITION_MARRIED, AGE_ADDITION_UNMARRIED, BRACKETS_JOINT, BRACKETS_SINGLE, CAPITAL_LOSS_LIMIT,
    GAINS_FIFTEEN_TOP_JOINT, GAINS_FIFTEEN_TOP_SINGLE, GAINS_ZERO_TOP_JOINT, GAINS_ZERO_TOP_SINGLE, NIIT_RATE,
    NIIT_THRESHOLD_JOINT, NIIT_THRESHOLD_SINGLE, SENIOR_DEDUCTION, SENIOR_PHASEOUT_JOINT, SENIOR_PHASEOUT_RATE,
    SENIOR_PHASEOUT_SINGLE, STANDARD_DEDUCTION_JOINT, STANDARD_DEDUCTION_SINGLE, YearFigures,
};
use crate::rules::FilingStatus;
use crate::social_security::{self, FIRST_TIER_RATE, SECOND_TIER_RATE};

/// The rate on the part of the preferential income above the zero-rate amount, up to the 15% one
/// (us.md §3.5 [S5 §1(h)(1)(C)]).
pub const GAINS_RATE_MIDDLE: f64 = 0.15;
/// The rate on the part above the maximum 15% rate amount (us.md §3.5 [S5 §1(h)(1)(D)]).
pub const GAINS_RATE_TOP: f64 = 0.20;
/// The §72(t) additional tax: 10% of the part of an early distribution included in income (us.md
/// §4.3 [S12 §72(t)(1)]). A rate the statute fixes, so it is not a figure that indexes.
pub const EARLY_DISTRIBUTION_RATE: f64 = 0.10;
/// One year's figures for one return: the status's own, scaled by the period's share of the year
/// for a stub (us.md §3.8 "Stub period", docs/07 §7.7). Rates are never scaled.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnFigures {
    /// The rate schedule: (over, rate) rows (§3.2).
    pub brackets: Vec<(f64, f64)>,
    /// The basic standard deduction (§3.4).
    pub standard: f64,
    /// The addition for each person on the return who is 65 (§3.4).
    pub age_addition: f64,
    /// The deduction for seniors, per qualified person; 0 from 2029 (§3.6).
    pub senior: f64,
    /// The rate at which it phases out (§3.6).
    pub senior_rate: f64,
    /// The modified AGI where the phase-out starts (§3.6).
    pub senior_start: f64,
    /// The maximum zero rate amount, *Z* (§3.5).
    pub zero_top: f64,
    /// The maximum 15% rate amount, *F* (§3.5).
    pub fifteen_top: f64,
    /// The NIIT rate (§3.7).
    pub niit_rate: f64,
    /// The NIIT threshold (§3.7).
    pub niit_threshold: f64,
    /// The most of a net capital loss that counts against other income (§13.1 [S49 §1211(b)]); fixed
    /// in the statute, so a stub year does not scale it.
    pub loss_limit: f64,
    /// The base amount for Social Security (§12.7), fixed in the statute; scaled for a stub year
    /// like the brackets and the standard deduction (§3.8 "Stub period").
    pub benefits_base: f64,
    /// The adjusted base amount (§12.7), likewise.
    pub benefits_adjusted_base: f64,
}

impl ReturnFigures {
    /// The figures for `status` from a year's figures, scaled by `fraction` of the year (1 for a
    /// full year).
    pub fn new(year: &YearFigures, status: FilingStatus, fraction: f64) -> Self {
        let share = if fraction.is_finite() && fraction > 0.0 { fraction.min(1.0) } else { 1.0 };
        let (brackets, standard, addition, start, zero, fifteen, niit) = match status {
            FilingStatus::MarriedFilingJointly => (
                BRACKETS_JOINT,
                STANDARD_DEDUCTION_JOINT,
                AGE_ADDITION_MARRIED,
                SENIOR_PHASEOUT_JOINT,
                GAINS_ZERO_TOP_JOINT,
                GAINS_FIFTEEN_TOP_JOINT,
                NIIT_THRESHOLD_JOINT,
            ),
            // §3.4: the unmarried addition is for someone "not married and not a surviving spouse",
            // which is every single filer the pack offers (§2.1, §2.3).
            FilingStatus::Single => (
                BRACKETS_SINGLE,
                STANDARD_DEDUCTION_SINGLE,
                AGE_ADDITION_UNMARRIED,
                SENIOR_PHASEOUT_SINGLE,
                GAINS_ZERO_TOP_SINGLE,
                GAINS_FIFTEEN_TOP_SINGLE,
                NIIT_THRESHOLD_SINGLE,
            ),
        };
        let (benefits_base, benefits_adjusted_base) = social_security::base_amounts(year, status);
        Self {
            brackets: year.brackets(brackets).iter().map(|(over, rate)| (over * share, *rate)).collect(),
            standard: year.get(standard) * share,
            age_addition: year.get(addition) * share,
            senior: year.get(SENIOR_DEDUCTION) * share,
            senior_rate: year.get(SENIOR_PHASEOUT_RATE),
            senior_start: year.get(start) * share,
            zero_top: year.get(zero) * share,
            fifteen_top: year.get(fifteen) * share,
            niit_rate: year.get(NIIT_RATE),
            niit_threshold: year.get(niit) * share,
            loss_limit: year.get(CAPITAL_LOSS_LIMIT),
            benefits_base: benefits_base * share,
            benefits_adjusted_base: benefits_adjusted_base * share,
        }
    }

    /// The tax on `x` of ordinary taxable income by the rate schedule, *T*(*x*) (§3.2, §3.3: the
    /// schedule at every income, not the Tax Table).
    pub fn schedule_tax(&self, x: f64) -> f64 {
        self.bracket_parts(x).iter().map(|(_, _, amount)| amount).sum()
    }

    /// `x` split by the schedule: (rate, the part of `x` in that bracket, the tax on it), for each
    /// bracket `x` reaches.
    pub fn bracket_parts(&self, x: f64) -> Vec<(f64, f64, f64)> {
        let mut parts = Vec::new();
        let mut rows = self.brackets.iter().peekable();
        while let Some((over, rate)) = rows.next() {
            if x <= *over {
                break;
            }
            let top = rows.peek().map_or(x, |(next, _)| next.min(x));
            let base = top - over;
            parts.push((*rate, base, base * rate));
        }
        parts
    }
}

/// One return's income for the year, by what the computation needs (us.md §3.8 steps 1–2). Under
/// joint filing it is both people's; under single, one person's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReturnIncome {
    /// Ordinary income, *OI* (§3.1, §3.8 step 1), including the early part of a withdrawal.
    pub ordinary: f64,
    /// Qualified dividends, *QD*: every dividend (§3.1, §9 Q11).
    pub dividends: f64,
    /// Long-term gains and losses, netted: `RealisedGain` + `PropertyGain` (§3.8 step 2, §13.1).
    pub gains: f64,
    /// Interest and rent: the net investment income that is also ordinary income (§3.7).
    pub interest_and_rent: f64,
    /// The part of withdrawals taken early, which bears the §72(t) additional tax (§4.3, §4.4).
    pub early: f64,
    /// Social Security benefits received, *B* (`StatePension`, §12.7).
    pub benefits: f64,
    /// The people on the return who count as 65 for the year (§1.2, §2.2, §3.4, §3.6).
    pub aged: u32,
}

/// The computation for one return, step by step (us.md §3.8), with each amount the tax lines show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Computed {
    /// Adjusted gross income, which is also modified AGI (§3.8 step 4, §3.6, §3.7).
    pub agi: f64,
    /// The taxable part of the benefits, *S* (§3.8 step 3, §12.7); included in `agi`.
    pub taxable_benefits: f64,
    /// The standard deduction with its additions for age (step 5).
    pub standard: f64,
    /// The deduction for seniors after its phase-out (step 6).
    pub senior: f64,
    /// Taxable income, *TI* (step 7).
    pub taxable: f64,
    /// Taxable income before its floor at zero: AGI less both deductions. The capital-loss
    /// carry-forward's adjusted taxable income starts from it (§13.1 [S50 §1212(b)(2)]).
    pub unfloored: f64,
    /// Whether the worksheet's result is below the schedule on all of *TI* (§3.5 step 7). When it
    /// isn't, the whole of *TI* is taxed by the schedule and nothing at the gains rates.
    pub stacked: bool,
    /// The ordinary part taxed by the schedule: *O*, or *TI* when not stacked.
    pub ordinary_taxed: f64,
    /// The preferential income taxed at 0%, 15% and 20%: *z*, *f*, *t* (§3.5 steps 4–6).
    pub zero: f64,
    /// See [`Computed::zero`].
    pub fifteen: f64,
    /// See [`Computed::zero`].
    pub twenty: f64,
    /// The worksheet's tax: the ordinary part by the schedule and the rest at the gains rates
    /// (§3.5 steps 1–6).
    pub worksheet: f64,
    /// The schedule's tax on all of taxable income, *T*(*TI*) (§3.5 step 7).
    pub schedule: f64,
    /// The regular tax, the lesser of the two (step 8).
    pub regular: f64,
    /// The amount the NIIT is charged on: the lesser of net investment income and MAGI over the
    /// threshold (§3.7).
    pub niit_base: f64,
    /// The NIIT (step 9).
    pub niit: f64,
    /// The §72(t) additional tax (§4.3).
    pub additional: f64,
    /// Everything: the regular tax, the NIIT and the additional tax.
    pub total: f64,
}

/// AGI without Social Security, *M* (us.md §3.8 step 3, §12.7 [S47 §86(b)(2)]), with `extra` more
/// ordinary income: a net capital loss counts only to $3,000 (§13.1 [S49 §1211(b)]). The model has
/// no tax-exempt interest to add (§12.7, §10).
fn modified_agi(fig: &ReturnFigures, income: &ReturnIncome, extra: f64) -> f64 {
    income.ordinary + extra + income.dividends + allowed_gain(fig, income)
}

/// The capital gain or loss that counts in income: a net loss only to the §1211(b) limit (us.md
/// §13.1 [S49 §1211(b)]). AGI and net investment income both take it from here (§3.7 [S143
/// §1.1411-4(d)(2)]).
fn allowed_gain(fig: &ReturnFigures, income: &ReturnIncome) -> f64 {
    income.gains.max(-fig.loss_limit)
}

/// Net investment income (us.md §3.7, §3.8 step 9): interest, rent, every dividend and the net
/// gain, with a net loss counted as far as it is allowed against other income [S143
/// §1.1411-4(d)(2)]; never below zero. Plan distributions are not in it.
fn net_investment_income(fig: &ReturnFigures, income: &ReturnIncome) -> f64 {
    (income.interest_and_rent + income.dividends + allowed_gain(fig, income)).max(0.0)
}

/// The taxable part of the benefits (us.md §3.8 step 3, §12.7).
fn taxable_benefits(fig: &ReturnFigures, income: &ReturnIncome, extra: f64) -> f64 {
    social_security::taxable_benefits(
        income.benefits,
        modified_agi(fig, income, extra),
        fig.benefits_base,
        fig.benefits_adjusted_base,
    )
}

/// The adjusted gross income (us.md §3.8 step 4) with `extra` more ordinary income.
fn agi(fig: &ReturnFigures, income: &ReturnIncome, extra: f64) -> f64 {
    modified_agi(fig, income, extra) + taxable_benefits(fig, income, extra)
}

/// The deduction for seniors at `magi` (us.md §3.6 [S8 §151(d)(5)(C)(iii)(I); S29 lines 37–43]):
/// worked once and taken for each qualified person, never below zero.
fn senior_deduction(fig: &ReturnFigures, aged: u32, magi: f64) -> f64 {
    let each = (fig.senior - fig.senior_rate * (magi - fig.senior_start).max(0.0)).max(0.0);
    f64::from(aged) * each
}

/// AGI less both deductions, before the floor at zero: taxable income wherever it is positive.
fn raw_taxable(fig: &ReturnFigures, income: &ReturnIncome, extra: f64) -> f64 {
    let agi = agi(fig, income, extra);
    agi - fig.standard - f64::from(income.aged) * fig.age_addition - senior_deduction(fig, income.aged, agi)
}

/// The tax on `income` with `extra` more ordinary income (us.md §3.8).
pub fn compute(fig: &ReturnFigures, income: &ReturnIncome, extra: f64) -> Computed {
    // Steps 1–4, with step 3's taxable Social Security. MAGI is AGI: the model has none of the
    // exclusions either MAGI adds back (§3.6, §3.7, §9 Q35).
    let taxable_benefits = taxable_benefits(fig, income, extra);
    let agi = modified_agi(fig, income, extra) + taxable_benefits;
    // Step 5 (§3.4 [S7 §63(c)(1), (f)]).
    let standard = fig.standard + f64::from(income.aged) * fig.age_addition;
    // Step 6 (§3.6).
    let senior = senior_deduction(fig, income.aged, agi);
    // Step 7.
    let unfloored = agi - standard - senior;
    let taxable = unfloored.max(0.0);

    // Step 8: the Qualified Dividends and Capital Gain Tax Worksheet (§3.5 [S28 p. 38]). A net
    // loss leaves no gain to stack (§3.5, §13.1).
    let preferential = income.dividends.max(0.0) + income.gains.max(0.0);
    let ordinary = (taxable - preferential).max(0.0);
    let inside = taxable.min(preferential);
    let zero_cap = taxable.min(fig.zero_top);
    let zero = zero_cap - ordinary.min(zero_cap);
    let fifteen = (inside - zero).min((taxable.min(fig.fifteen_top) - (ordinary + zero)).max(0.0)).max(0.0);
    let twenty = (inside - zero - fifteen).max(0.0);
    let worksheet = fig.schedule_tax(ordinary) + GAINS_RATE_MIDDLE * fifteen + GAINS_RATE_TOP * twenty;
    let schedule = fig.schedule_tax(taxable);
    // §3.5 step 7: never more than the schedule on all of taxable income.
    let stacked = worksheet <= schedule;
    let regular = worksheet.min(schedule);

    // Step 9 (§3.7 [S11 §1411(a)(1)]).
    let investment = net_investment_income(fig, income);
    let niit_base = investment.min((agi - fig.niit_threshold).max(0.0));
    let niit = fig.niit_rate * niit_base;

    // The §72(t) additional tax on the early part (§4.3, §4.4; #66).
    let additional = EARLY_DISTRIBUTION_RATE * income.early.max(0.0);

    let (ordinary_taxed, zero, fifteen, twenty) =
        if stacked { (ordinary, zero, fifteen, twenty) } else { (taxable, 0.0, 0.0, 0.0) };
    Computed {
        agi,
        taxable_benefits,
        standard,
        senior,
        taxable,
        unfloored,
        stacked,
        ordinary_taxed,
        zero,
        fifteen,
        twenty,
        worksheet,
        schedule,
        regular,
        niit_base,
        niit,
        additional,
        total: regular + niit + additional,
    }
}

/// The net capital loss carried to the next year (us.md §13.1 [S50 §1212(b)(2)]): the return's net
/// loss, less what it could use: up to $3,000, and no more than its adjusted taxable income, which
/// is taxable income (before the floor at zero, so a year of negative taxable income uses less)
/// plus the loss allowed against other income plus the seniors deduction, a deduction under §151
/// (§9 Q24). `income.gains` holds the year's gains netted with the loss brought in, so a year with
/// a net gain carries nothing.
pub fn carry_forward(fig: &ReturnFigures, computed: &Computed, income: &ReturnIncome) -> f64 {
    let net_loss = (-income.gains).max(0.0);
    let allowed = net_loss.min(fig.loss_limit);
    let adjusted_taxable = computed.unfloored + allowed + computed.senior;
    (net_loss - fig.loss_limit.min(adjusted_taxable.max(0.0))).max(0.0)
}

/// Slopes closer than this are the same rate.
const SAME_RATE: f64 = 1e-7;
/// Turning points closer than this to the income are ignored: the rate is the one that follows.
const NEAR: f64 = 1e-6;
/// Past the last turning point the tax is a straight line; this far on stands for its end.
const FAR: f64 = 1e9;
/// How far past a step at the income itself the margin is taken: a cent's tenth, more than
/// [`NEAR`] and far less than any amount the plan shows.
const PAST_STEP: f64 = 1e-3;

/// The extra ordinary income `d` at which `measure` reaches `target`. The measures used, taxable
/// income before its floor (us.md §3.8 step 7) and AGI (step 4), rise by at least $1 for each $1
/// of `d`, so bisection over [0, target − now] finds it; `None` if it is already there.
fn extra_for(measure: impl Fn(f64) -> f64, target: f64) -> Option<f64> {
    let now = measure(0.0);
    if !target.is_finite() || target <= now {
        return None;
    }
    let (mut lo, mut hi) = (0.0_f64, target - now);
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

/// Where the computation may turn, as extra ordinary income from where the return stands (us.md
/// §3.8 "Margins"): the edges of the schedule and the gains limits, met by taxable income or by its
/// ordinary part; the seniors deduction's start and end; the NIIT threshold, and the point past it
/// where MAGI's excess overtakes net investment income; and the provisional-income tiers of §12.7,
/// where the taxable part of the benefits starts to rise, changes rate and reaches its cap.
fn turning_points(fig: &ReturnFigures, income: &ReturnIncome) -> Vec<f64> {
    let preferential = income.dividends.max(0.0) + income.gains.max(0.0);
    let mut taxable_at = vec![0.0, preferential, fig.zero_top, fig.fifteen_top];
    taxable_at.extend([preferential + fig.zero_top, preferential + fig.fifteen_top]);
    for (over, _) in &fig.brackets {
        taxable_at.extend([*over, preferential + over]);
    }
    let mut points: Vec<f64> =
        taxable_at.into_iter().filter_map(|t| extra_for(|d| raw_taxable(fig, income, d), t)).collect();

    let investment = net_investment_income(fig, income);
    let mut agi_at = vec![fig.niit_threshold, fig.niit_threshold + investment];
    if income.aged > 0 && fig.senior > 0.0 && fig.senior_rate > 0.0 {
        agi_at.extend([fig.senior_start, fig.senior_start + fig.senior / fig.senior_rate]);
    }
    points.extend(agi_at.into_iter().filter_map(|a| extra_for(|d| agi(fig, income, d), a)));

    // §12.7: provisional income *P* rises $1 for each $1 of `d`. The first tier starts at the base
    // and stops rising at base + *B*; the second starts at the adjusted base and stops at the cap,
    // 85% of *B*.
    if income.benefits > 0.0 {
        let provisional = modified_agi(fig, income, 0.0) + FIRST_TIER_RATE * income.benefits;
        let (base, adjusted) = (fig.benefits_base, fig.benefits_adjusted_base);
        let first_capped = (FIRST_TIER_RATE * income.benefits).min(FIRST_TIER_RATE * (adjusted - base));
        let cap = adjusted + (SECOND_TIER_RATE * income.benefits - first_capped) / SECOND_TIER_RATE;
        points.extend([base, base + income.benefits, adjusted, cap].map(|p| p - provisional));
    }

    points.retain(|d| d.is_finite() && *d > NEAR);
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() <= NEAR);
    points
}

/// The marginal rate on the next dollar of ordinary income, and how many more dollars before it
/// changes (us.md §3.8 "Margins", docs/07 §6.2): `None` if it never does.
///
/// Between two turning points every part of the computation is a straight line in the extra
/// income, so the rate can change only at a turning point, or inside a segment where the worksheet
/// and the schedule on all of taxable income cross (§3.5 step 7): their difference is a straight
/// line there too, so the crossing is found exactly.
pub fn margin(fig: &ReturnFigures, income: &ReturnIncome) -> (f64, Option<f64>) {
    margin_with(fig, income, &|_| 0.0, &[])
}

/// [`margin`] with a state's tax on top (us.md §3.8 "Margins", §17.2): `extra_tax(d)` is the state
/// tax with `d` more ordinary income, and `extra_points` are where it may turn, as found by
/// [`crate::state::turning_points`].
pub fn margin_with(
    fig: &ReturnFigures,
    income: &ReturnIncome,
    extra_tax: &dyn Fn(f64) -> f64,
    extra_points: &[f64],
) -> (f64, Option<f64>) {
    let tax = |d: f64| compute(fig, income, d).total + extra_tax(d);
    // A state's step that the income sits exactly on, such as New Jersey's exclusion at $100,000
    // of total income or Illinois's exemption at its AGI limit, is a point at nil: the tax jumps on
    // the next dollar. The rate is the one just past the jump, and the threshold is that jump, so
    // the cliff shows (us.md §3.8 "Margins", §17.2). The slope past the step is taken over the
    // next `PAST_STEP` only, so another turn soon after can't mix in; and a point at nil where the
    // rate only changes (a kink, such as Georgia's unearned income at nil) has no jump, so it is
    // not a cliff and the margin is worked as usual.
    if extra_points.iter().any(|d| d.is_finite() && d.abs() <= NEAR) {
        let after = (tax(2.0 * PAST_STEP) - tax(PAST_STEP)) / PAST_STEP;
        let jump = tax(PAST_STEP) - tax(0.0) - after * PAST_STEP;
        if jump.abs() > SAME_RATE {
            return (after, Some(PAST_STEP));
        }
    }
    let mut points = turning_points(fig, income);
    points.extend(extra_points.iter().copied().filter(|d| d.is_finite() && *d > NEAR));
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() <= NEAR);
    let last = points.last().copied().unwrap_or(0.0);
    points.push(last + FAR);
    let first = points.first().copied().unwrap_or(FAR);
    let base = compute(fig, income, 0.0);
    let step = (0.5 * first).min(1.0);
    let rate = (tax(step) - tax(0.0)) / step;
    // Whether the rate just after `d`, up to `room` on, differs from `rate`.
    let turns_at = |d: f64, room: f64| {
        let probe = (0.5 * room).min(1.0);
        ((tax(d + probe) - tax(d)) / probe - rate).abs() > SAME_RATE
    };

    let (mut from, mut gap_from) = (0.0, base.worksheet - base.schedule);
    let mut rest = points.iter().copied().peekable();
    while let Some(to) = rest.next() {
        let at_to = compute(fig, income, to);
        let gap_to = at_to.worksheet - at_to.schedule;
        if (gap_from < 0.0 && gap_to > 0.0) || (gap_from > 0.0 && gap_to < 0.0) {
            let cross = from + (to - from) * gap_from / (gap_from - gap_to);
            if cross > NEAR && turns_at(cross, to - cross) {
                return (rate, Some(cross));
            }
        }
        if let Some(next) = rest.peek().copied()
            && turns_at(to, next - to)
        {
            return (rate, Some(to));
        }
        from = to;
        gap_from = gap_to;
    }
    (rate, None)
}

/// How much more ordinary income the return can have before its measure passes `level` (us.md
/// §15.1): with `total`, taxable income, *TI*; otherwise its ordinary part, *TI* − *A*, which is
/// what the deductions and brackets fill first (§3.5). Worked through [`compute`], so the
/// deductions, their phase-out and a floor at zero all count. Never negative.
pub fn room_below(fig: &ReturnFigures, income: &ReturnIncome, level: f64, total: bool) -> f64 {
    let preferential = income.dividends.max(0.0) + income.gains.max(0.0);
    let measure = |d: f64| {
        let c = compute(fig, income, d);
        if total { c.taxable } else { (c.taxable - preferential).max(0.0) }
    };
    if !level.is_finite() || measure(0.0) > level {
        return 0.0;
    }
    // The measure rises by at least $1 for each $1 once past the deductions, so this is past the
    // level; doubling covers anything the bound misses.
    let deductions = fig.standard + f64::from(income.aged) * (fig.age_addition + fig.senior);
    let mut hi = level.max(0.0) + deductions + preferential + income.gains.min(0.0).abs() + income.ordinary.abs() + 1.0;
    for _ in 0..64 {
        if measure(hi) > level {
            break;
        }
        hi *= 2.0;
    }
    let mut lo = 0.0_f64;
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if measure(mid) <= level {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo <= 1e-9 * hi.max(1.0) {
            break;
        }
    }
    lo
}
