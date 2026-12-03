//! US account rules as pure functions of their inputs (us.md §4–§6, §11): the Uniform Lifetime
//! Table and the required minimum distribution, the IRA phase-outs, the catch-up amounts by age,
//! the employer's match on what the member is allowed to pay, and month counting for the HSA.
//! [`crate::rules`] and [`crate::contributions`] call them from the hooks and turn their answers
//! into amounts, effects and warnings.

use retirecraft_core::YearMonth;
use retirecraft_core::model::account::MatchTier;

/// The Uniform Lifetime Table, ages 72 to 119 (us.md §5.2 [S24 (c), Table 2]); 120 and over use
/// [`DIVISOR_120_AND_OVER`]. It applies to distribution years from 2022. It is law with no year in
/// it, not a figure that indexes (§5.2).
const UNIFORM_LIFETIME: [f64; 48] = [
    27.4, 26.5, 25.5, 24.6, 23.7, 22.9, 22.0, 21.1, 20.2, 19.4, // 72–81
    18.5, 17.7, 16.8, 16.0, 15.2, 14.4, 13.7, 12.9, 12.2, 11.5, // 82–91
    10.8, 10.1, 9.5, 8.9, 8.4, 7.8, 7.3, 6.8, 6.4, 6.0, // 92–101
    5.6, 5.2, 4.9, 4.6, 4.3, 4.1, 3.9, 3.7, 3.5, 3.4, // 102–111
    3.3, 3.1, 3.0, 2.9, 2.8, 2.7, 2.5, 2.3, // 112–119
];

/// The table's first age (us.md §5.2).
const FIRST_AGE: i32 = 72;

/// The divisor for 120 and over (us.md §5.2 [S24 (c)]).
const DIVISOR_120_AND_OVER: f64 = 2.0;

/// The applicable denominator for an owner who is `age` on their birthday in the distribution
/// year (us.md §5.2 [S23 (c)(1); S24 (c)]). No applicable age in the §5.1 table is below 72 for a
/// distribution year from 2026, so a younger age takes the first row; the hooks never ask for one.
pub fn uniform_lifetime_divisor(age: i32) -> f64 {
    let index = usize::try_from(age.saturating_sub(FIRST_AGE)).unwrap_or(0);
    UNIFORM_LIFETIME.get(index).copied().unwrap_or(DIVISOR_120_AND_OVER)
}

/// The required minimum distribution for a year (us.md §5.2 [S23 (a)(1), (b)(1); S25 (b)(2)]):
/// the balance on 31 December of the year before over the applicable denominator, never more than
/// that balance.
pub fn required_minimum(prior_year_end: f64, age: i32) -> f64 {
    let prior = prior_year_end.max(0.0);
    (prior / uniform_lifetime_divisor(age)).min(prior)
}

/// A limit after an income phase-out (us.md §11.4 [S42 §219(g)(2); S43 §408A(c)(3)(A)]): the
/// reduction is in proportion to how far `magi` is into the range `from..to` and is rounded down to
/// the next lowest $10 [S42 §219(g)(2)(C); S141], so the limit left rounds up; it is not below $200
/// unless it reaches zero [S42 §219(g)(2)(B)].
pub fn phased(limit: f64, magi: f64, from: f64, to: f64) -> f64 {
    let limit = limit.max(0.0);
    if magi <= from || to <= from {
        return limit;
    }
    if magi >= to {
        return 0.0;
    }
    let reduction = limit * (magi - from) / (to - from);
    let reduced = limit - (reduction / 10.0).floor() * 10.0;
    if reduced <= 0.0 { 0.0 } else { reduced.max(PHASE_OUT_FLOOR).min(limit) }
}

/// The least a phase-out leaves unless it reaches zero (us.md §11.4 [S42 §219(g)(2)(B)]).
pub const PHASE_OUT_FLOOR: f64 = 200.0;

/// Which catch-up a person's age in the tax year gives (us.md §11.1, §11.5): the test is the age
/// reached by the end of the year [S40 §414(v)(5)], so the whole calendar year counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUp {
    /// Under 50 at the end of the year: none.
    None,
    /// 50 or over, other than 60 to 63 [S40 §414(v)(2)(B)].
    From50,
    /// Reaching 60, 61, 62 or 63 in the year [S40 §414(v)(2)(E)].
    From60To63,
}

/// The catch-up for someone born in `birth_year`, in `tax_year` (us.md §11.1).
pub fn catch_up(birth_year: i32, tax_year: i32) -> CatchUp {
    match tax_year.saturating_sub(birth_year) {
        60..=63 => CatchUp::From60To63,
        age if age >= 50 => CatchUp::From50,
        _ => CatchUp::None,
    }
}

/// The employer's matched share of earnings for an employee paying `paid` of them, tier by tier:
/// the same rule the core uses to build the request (docs/07 §5.3), so the pack can find the match
/// on a smaller accepted amount.
pub fn matched(tiers: &[MatchTier], paid: f64) -> f64 {
    let mut remaining = paid.max(0.0);
    let mut out = 0.0;
    for tier in tiers {
        if remaining <= 0.0 {
            break;
        }
        let used = remaining.min(tier.employee_percent.max(0.0));
        out += used * tier.match_percent.max(0.0);
        remaining -= used;
    }
    out
}

/// The employer's contribution when the member pays `accepted` of the `asked` they requested: the
/// matched part follows what the member is allowed to pay (#50, Appendix E case 16); a fixed share
/// does not.
pub fn employer_for(asked: f64, employer: f64, accepted: f64, salary: f64, tiers: &[MatchTier]) -> f64 {
    if salary <= 0.0 || tiers.is_empty() || accepted >= asked {
        return employer.max(0.0);
    }
    let lost = (matched(tiers, asked / salary) - matched(tiers, accepted.max(0.0) / salary)) * salary;
    (employer - lost).max(0.0)
}

/// The months from `first` to `last` inclusive that fall before `stop`, if any: the HSA counts
/// only the months before Medicare (us.md §11.6 [S44 §223(b)(7)]).
pub fn months_before(first: YearMonth, last: YearMonth, stop: Option<YearMonth>) -> f64 {
    let end = match stop {
        Some(stop) => last.min(stop.add_months(-1)),
        None => last,
    };
    if end < first { 0.0 } else { (first.months_until(end) + 1) as f64 }
}
