//! UK pension rules as pure functions of their inputs (uk.md §3, §5, §15): how a withdrawal from a
//! defined contribution pot splits into tax-free cash and taxable income, which designates funds to
//! drawdown and which triggers the money purchase annual allowance; which months of a contribution
//! count against the MPAA and which get relief before 75; and the annual allowance with its taper.
//! [`crate::rules`] calls them from the hooks and turns their answers into parts, effects and
//! warnings.

use retirecraft_core::YearMonth;
use retirecraft_core::model::policy::Escalation;

/// How money comes out of a defined contribution pension: a scenario decision (uk.md §3.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Flexi-access drawdown: tax-free cash first, then taxable income from the drawdown fund.
    #[default]
    Drawdown,
    /// Uncrystallised funds pension lump sums: a quarter of each tax-free.
    Ufpls,
}

/// The lump sum allowance and the lump sum and death benefit allowance a person has left
/// (uk.md §3.3). Never negative.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Allowances {
    /// The lump sum allowance left.
    pub lsa: f64,
    /// The lump sum and death benefit allowance left.
    pub lsdba: f64,
}

impl Allowances {
    /// The smaller of the two: the cap on tax-free cash (uk.md §3.4, §3.5).
    pub fn cap(self) -> f64 {
        self.lsa.min(self.lsdba).max(0.0)
    }

    /// Which allowance binds, as a code for a warning.
    pub fn binding(self) -> &'static str {
        if self.lsa <= self.lsdba { "lump_sum_allowance" } else { "lump_sum_and_death_benefit_allowance" }
    }
}

/// How one withdrawal comes out of a pot (uk.md §3.4, §3.5).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Split {
    /// Tax-free cash: a PCLS or the tax-free part of a UFPLS.
    pub tax_free: f64,
    /// Taxable pension income.
    pub taxable: f64,
    /// Uncrystallised funds designated to drawdown by this withdrawal.
    pub designated: f64,
    /// What was paid out of the drawdown fund, after any designation.
    pub from_drawdown: f64,
    /// Whether part of it was a UFPLS (uk.md §3.7: a trigger).
    pub ufpls: bool,
    /// Whether income was drawn from a flexi-access drawdown fund (uk.md §3.7: a trigger).
    pub drawdown_income: bool,
    /// The tax-free cash the allowances withheld: the natural amount less what was paid.
    pub capped: f64,
    /// What was asked beyond the drawdown fund while new access is closed (uk.md §3.1, §9 Q7).
    pub beyond_fund: f64,
}

impl Split {
    /// The share of the balance left in drawdown after the withdrawal (uk.md §3.2; seam
    /// walk-through S4): `(C + designated − from_drawdown) / (B − X)`.
    pub fn share_after(&self, balance: f64, share: f64, gross: f64) -> f64 {
        let left = balance.max(0.0) - gross.max(0.0);
        if left <= 1e-9 {
            return 0.0;
        }
        let crystallised = share.clamp(0.0, 1.0) * balance.max(0.0) + self.designated - self.from_drawdown;
        (crystallised / left).clamp(0.0, 1.0)
    }
}

/// How a withdrawal of `gross` from a pot of `balance`, of which the share `share` is in drawdown,
/// is paid (uk.md §3.4, §3.5). `new_access` is false while the normal minimum pension age is not
/// met but funds designated before the 2028 rise keep paying (§3.1, §9 Q7): then only the drawdown
/// fund pays, all of it taxable, and nothing new is designated.
///
/// - **UFPLS** (§3.5): from uncrystallised funds, *T* = min(25% of it, the allowances left) is
///   tax-free and the rest is taxable; anything beyond the uncrystallised funds comes from the
///   drawdown fund, taxable.
/// - **Drawdown** (§3.4): tax-free cash first, *T* = min(the withdrawal, a quarter of the
///   uncrystallised funds, the allowances left), designating 3*T* so that the applicable amount,
///   a third of what is designated, is *T*; the rest of the withdrawal is taxable income from the
///   drawdown fund, designating more without tax-free cash once the fund is spent.
pub fn withdraw(method: Method, gross: f64, balance: f64, share: f64, left: Allowances, new_access: bool) -> Split {
    let x = gross.max(0.0);
    let b = balance.max(0.0);
    let c = share.clamp(0.0, 1.0) * b;
    let u = (b - c).max(0.0);
    if !new_access {
        let from = x.min(c);
        return Split {
            taxable: x,
            from_drawdown: from,
            drawdown_income: from > 0.0,
            beyond_fund: x - from,
            ..Split::default()
        };
    }
    match method {
        Method::Ufpls => {
            let lump = x.min(u);
            let natural = 0.25 * lump;
            let tax_free = natural.min(left.cap());
            let from = x - lump;
            Split {
                tax_free,
                taxable: x - tax_free,
                from_drawdown: from,
                ufpls: lump > 0.0,
                drawdown_income: from > 0.0,
                capped: natural - tax_free,
                ..Split::default()
            }
        }
        Method::Drawdown => {
            let natural = x.min(u / 4.0);
            let tax_free = natural.min(left.cap());
            let fund = c + 3.0 * tax_free;
            let rest = x - tax_free;
            let from_fund = rest.min(fund);
            // Once the fund is spent, more is designated, with no tax-free cash: the allowances
            // or the pot already gave all there is.
            let more = (rest - from_fund).min((u - 4.0 * tax_free).max(0.0));
            Split {
                tax_free,
                taxable: rest,
                designated: 3.0 * tax_free + more,
                from_drawdown: from_fund + more,
                drawdown_income: rest > 0.0,
                capped: natural - tax_free,
                ..Split::default()
            }
        }
    }
}

/// The most tax-free cash the pot can pay now under drawdown: a quarter of the uncrystallised
/// funds, within the allowances left (uk.md §3.4; the conversion pair of docs/07 §7.8).
pub fn tax_free_room(balance: f64, share: f64, left: Allowances) -> f64 {
    let u = balance.max(0.0) * (1.0 - share.clamp(0.0, 1.0));
    (u / 4.0).min(left.cap()).max(0.0)
}

/// How an amount taken to buy a lifetime annuity splits (uk.md §3.6).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Purchase {
    /// Tax-free cash paid out, a PCLS within the allowances left.
    pub tax_free: f64,
    /// What buys the annuity: the amount less the tax-free cash.
    pub premium: f64,
}

/// How an amount `a` taken from a pot of `balance`, of which the share `share` is in drawdown, buys
/// an annuity (uk.md §3.6). The amount is split by the crystallised share. From the uncrystallised
/// part *U*, with `tax_free_first` and new access open, *T* = min(*U*/4, the allowances left) is
/// tax-free cash; from the drawdown fund none. The premium is the amount less *T*. (A premium of
/// *P* from *U* allows a third of *P*, which is a quarter of *U* when uncapped: *T* = (*U* − *T*)/3.)
pub fn buy_annuity(
    a: f64,
    balance: f64,
    share: f64,
    left: Allowances,
    tax_free_first: bool,
    new_access: bool,
) -> Purchase {
    let a = a.max(0.0).min(balance.max(0.0));
    let uncrystallised = a * (1.0 - share.clamp(0.0, 1.0));
    let natural = if tax_free_first && new_access { uncrystallised / 4.0 } else { 0.0 };
    let tax_free = natural.min(left.cap());
    Purchase { tax_free, premium: a - tax_free }
}

/// How far the contract of a price-linked annuity lets its income fall (uk.md §3.6): the account's
/// `annuity_fall` fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriceFall {
    /// Never falls: a floor of 0%.
    Never,
    /// Falls only in line with the retail prices index, or by no more than it falls.
    WithinRpi,
    /// Can fall by more than the retail prices index, such as CPI with no floor.
    BeyondRpi,
}

impl PriceFall {
    /// The fact's code, as entered; `None` for a code the schema doesn't have.
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "never" => Some(Self::Never),
            "within_rpi" => Some(Self::WithinRpi),
            "beyond_rpi" => Some(Self::BeyondRpi),
            _ => None,
        }
    }
}

/// Whether buying the annuity is a first flexible access (uk.md §3.6, §3.7): FA 2004 s.227G(7)–(8)
/// makes it one when the contract lets the income decrease other than as SI 2006/568 reg 2 allows,
/// which is in line with the retail prices index or by no more than it. Level and rising payments
/// cannot decrease, so a fixed rate of 0 or more does not trigger; a negative fixed rate falls
/// whatever prices do, so it does. A price-linked annuity triggers unless `fall` says it never
/// falls or falls no more than RPI; with `fall` not entered it is taken to trigger, as the
/// projection moves it with prices with no floor (uk.md §3.6).
pub fn triggers_mpaa(escalation: Escalation, fall: Option<PriceFall>) -> bool {
    match escalation {
        Escalation::Level => false,
        Escalation::Fixed(rate) => rate < 0.0,
        Escalation::Inflation => !matches!(fall, Some(PriceFall::Never | PriceFall::WithinRpi)),
    }
}

/// Months from `first` to `last` inclusive; at least one.
pub fn months_in((first, last): (YearMonth, YearMonth)) -> f64 {
    (first.months_until(last) + 1).max(1) as f64
}

/// The share of the months `first..=last` from `trigger` on, the trigger month included (uk.md
/// §3.7: in the trigger year only inputs after the trigger count, and the trigger falls inside its
/// month, so the month's later inputs count; seam walk-through decision 4; #348).
pub fn share_after(months: (YearMonth, YearMonth), trigger: YearMonth) -> f64 {
    let (first, last) = months;
    let from = first.max(trigger);
    if from > last { 0.0 } else { (from.months_until(last) + 1) as f64 / months_in(months) }
}

/// The share of the months `first..=last` before `month` (uk.md §15.1: no relief once 75 is
/// reached; an age is reached in the birthday month, §9 Q11).
pub fn share_before(months: (YearMonth, YearMonth), month: YearMonth) -> f64 {
    let (first, last) = months;
    let to = last.min(month.add_months(-1));
    if to < first { 0.0 } else { (first.months_until(to) + 1) as f64 / months_in(months) }
}

/// How a member's contribution splits for relief (uk.md §15.1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Relief {
    /// The part that gets relief.
    pub given: f64,
    /// The whole member amount, when no month of the period is before the 75th-birthday month, so
    /// none of it gets relief. Nil otherwise.
    pub after_75: f64,
    /// The part above relievable earnings.
    pub over_limit: f64,
}

/// Splits `member` for relief, given the relief `room` for the tax year and the share of the
/// period's months before 75 (uk.md §15.1). The room is the whole year's limit under s.190, never
/// prorated: only the payment date matters under s.188(3)(a). A contribution is taken as paid in
/// the months before 75 first, so in the year of 75 all of it up to the room is relieved; when no
/// month is before 75 none is.
pub fn relief_before_75(member: f64, room: f64, before_75: f64) -> Relief {
    let member = member.max(0.0);
    if before_75 <= 0.0 {
        return Relief { given: 0.0, after_75: member, over_limit: 0.0 };
    }
    let given = member.min(room.max(0.0));
    Relief { given, after_75: 0.0, over_limit: member - given }
}

/// The figures of the annual allowance test (uk.md §15.2), already scaled for a stub period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnnualAllowance {
    /// The annual allowance (s.228(1)).
    pub allowance: f64,
    /// The adjusted income above which it tapers (s.228ZA(1)).
    pub adjusted_limit: f64,
    /// The threshold income at or below which it doesn't (s.228ZA(3)).
    pub threshold_limit: f64,
    /// The least it tapers to (s.228ZA(2)).
    pub minimum: f64,
}

impl AnnualAllowance {
    /// The allowance for someone with `adjusted` income and `threshold` income, and whether it is
    /// tapered: £1 less for every £2 of adjusted income above the limit, the reduction rounded down
    /// to a whole pound, to no less than the minimum (uk.md §15.2).
    pub fn for_income(&self, adjusted: f64, threshold: f64) -> (f64, bool) {
        if adjusted > self.adjusted_limit && threshold > self.threshold_limit {
            let reduction = ((adjusted - self.adjusted_limit) / 2.0).floor();
            ((self.allowance - reduction).max(self.minimum), true)
        } else {
            (self.allowance, false)
        }
    }
}
