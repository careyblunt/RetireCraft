//! UK income tax for the people of one household in one tax year (uk.md §2, §5.2, §16.3), in the
//! order uk.md §2.11 gives a Verifier:
//!
//! 1. components: non-savings, non-dividend income ("NSND"), property income from 2027/28,
//!    savings and dividends (§2.4);
//! 2. net income, their sum (§2.3 Step 2);
//! 3. adjusted net income: net income less the gross relief-at-source contributions (§2.5, §5.2);
//! 4. the personal allowance and its taper, rounded up to a whole pound (§2.5);
//! 5. the allowance set against NSND, then property, then savings, then dividends (§2.8, §9 Q12);
//! 6. the limits extended by the gross relief-at-source contributions (§5.2, §9 Q5);
//! 7. the taxable components stacked in that order (§2.8);
//! 8. to 11. each charged by its position against the limits: NSND at the rest-of-UK or Scottish
//!    rates (§2.6, §2.7), property at the property rates (§2.6), savings after the starting rate
//!    and the savings allowance, dividends after the dividend allowance (§2.8, §2.9). Nil-rate
//!    income still uses up band (§9 Q6);
//! 12. the total, less Marriage Allowance as a Step 6 reduction limited to the tax due (§16.3,
//!     §9 Q29);
//! 13. capital gains tax on the year's gains, after income tax, on the Step 3 income and the
//!     extended UK basic rate limit of steps 6 and 7 (§14.1, §14.4).
//!
//! Every amount is carried with its rate of change as one person's NSND income rises (a [`Lin`]),
//! and every comparison notes how far it is from turning. So one pass gives the tax, the marginal
//! rate on the next pound of pension income (§2.11 "Then margins"; docs/07 §6.2), and, by walking
//! from one turning point to the next, how far that rate holds. Margins use the allowance before the
//! rounding of s.35(3), so in the taper they show the steady 1.5 × band rate (§2.5).

use std::ops::{Add, Mul, Sub};

use crate::book::Book;
use crate::targets::Level;

/// An amount and its rate of change as one person's NSND income rises.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lin {
    /// The amount.
    pub v: f64,
    /// Its rate of change.
    pub d: f64,
}

impl Lin {
    /// A fixed amount.
    pub const fn fixed(v: f64) -> Self {
        Self { v, d: 0.0 }
    }
}

impl Add for Lin {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self { v: self.v + o.v, d: self.d + o.d }
    }
}

impl Sub for Lin {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self { v: self.v - o.v, d: self.d - o.d }
    }
}

impl Mul<f64> for Lin {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self { v: self.v * k, d: self.d * k }
    }
}

const ZERO: Lin = Lin::fixed(0.0);

/// The comparisons of one computation. With `on`, each one notes how far it is from turning, so
/// the margin walk can find where the tax stops being a straight line.
#[derive(Debug, Default)]
struct Trace {
    on: bool,
    turns: Vec<Lin>,
}

impl Trace {
    fn note(&mut self, gap: Lin) {
        if self.on {
            self.turns.push(gap);
        }
    }

    /// The smaller; at a tie, the one that stays smaller as income rises.
    fn min(&mut self, a: Lin, b: Lin) -> Lin {
        self.note(a - b);
        if tie(a, b) {
            if a.d <= b.d { a } else { b }
        } else if a.v < b.v {
            a
        } else {
            b
        }
    }

    /// The larger; at a tie, the one that stays larger as income rises.
    fn max(&mut self, a: Lin, b: Lin) -> Lin {
        self.note(a - b);
        if tie(a, b) {
            if a.d >= b.d { a } else { b }
        } else if a.v > b.v {
            a
        } else {
            b
        }
    }

    fn pos(&mut self, a: Lin) -> Lin {
        self.max(a, ZERO)
    }

    /// Whether `a` is more than `b`; at a tie, whether it is just above as income rises. With no
    /// income varying (a plain tax), a tie is not above.
    fn above(&mut self, a: Lin, b: Lin) -> bool {
        self.note(a - b);
        if tie(a, b) { a.d > b.d } else { a.v > b.v }
    }
}

/// Whether two amounts are equal up to rounding error. At a tie the comparisons look at which way
/// they move, so the rate a margin gives is the one that holds just after the point, and a turning
/// point exactly where income stands is never reported as a threshold of nil.
fn tie(a: Lin, b: Lin) -> bool {
    (a.v - b.v).abs() <= 1e-9 * a.v.abs().max(b.v.abs()).max(1.0)
}

/// One line of a person's computation, for the tax-year inspector (docs/07 §6.2).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The English catalogue key (R14).
    pub label: &'static str,
    /// What it is charged on, or the allowance it shows.
    pub base: f64,
    /// The tax; negative for a reduction.
    pub amount: f64,
}

/// Scottish limits on taxable income, and rates, for one year (uk.md §2.7).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scottish {
    /// Where the basic, intermediate, higher, advanced and top rates start.
    limits: [f64; 5],
    /// Starter, basic, intermediate, higher, advanced and top.
    rates: [f64; 6],
}

/// The figures one tax year's computation uses, scaled for a stub period (docs/07 §7.7).
#[derive(Clone, Debug, PartialEq)]
pub struct YearFigures {
    pa: f64,
    taper: f64,
    brl: f64,
    hrl: f64,
    main: [f64; 3],
    savings: [f64; 3],
    dividend: [f64; 3],
    /// From 2027/28, when property income is its own class (uk.md §2.4, §2.6).
    property: Option<[f64; 3]>,
    starting_limit: f64,
    savings_allowance: [f64; 2],
    dividend_allowance: f64,
    scottish: Option<Scottish>,
    /// Marriage Allowance: the transferable amount and the receiver's rate (uk.md §16.3).
    ma_amount: f64,
    ma_rate: f64,
    /// Capital gains tax: the annual exempt amount (scaled) and the lower and higher rates
    /// (uk.md §14.1).
    cgt_exempt: f64,
    cgt_rates: [f64; 2],
}

/// `x` rounded up to a multiple of `step`; a value already on one, within rounding error, stays.
fn round_up(x: f64, step: f64) -> f64 {
    let units = x / step;
    let units = if (units - units.round()).abs() < 1e-9 { units.round() } else { units.ceil() };
    units * step
}

impl YearFigures {
    /// The figures of `tax_year` from `book`, for a Scottish taxpayer or not (uk.md §2.2, §2.7),
    /// scaled by `fraction` for a stub period (docs/07 §7.7). `read_year` refuses a year that lacks
    /// any figure, so a missing one cannot occur; it would read as zero.
    pub fn new(book: &Book, tax_year: i32, fraction: f64, scottish: bool) -> Self {
        let get = |id: &str| book.get(tax_year, id).unwrap_or(0.0);
        let scale = if fraction > 0.0 && fraction < 1.0 { fraction } else { 1.0 };
        let amount = |id: &str| get(id) * scale;
        let rates = |ids: [&str; 3]| ids.map(get);
        let property = match (
            book.get(tax_year, "property_basic_rate"),
            book.get(tax_year, "property_higher_rate"),
            book.get(tax_year, "property_additional_rate"),
        ) {
            (Some(b), Some(h), Some(a)) => Some([b, h, a]),
            _ => None,
        };
        let scottish = scottish.then(|| Scottish {
            limits: [
                "scottish_basic_threshold",
                "scottish_intermediate_threshold",
                "scottish_higher_threshold",
                "scottish_advanced_threshold",
                "scottish_top_threshold",
            ]
            .map(amount),
            rates: [
                "scottish_starter_rate",
                "scottish_basic_rate",
                "scottish_intermediate_rate",
                "scottish_higher_rate",
                "scottish_advanced_rate",
                "scottish_top_rate",
            ]
            .map(get),
        });
        // uk.md §16.3: 10% of the personal allowance of s.35(1), rounded up to a multiple of £10
        // (s.55B(4)-(5)), relieved at the receiver's basic rate: the Scottish basic rate for a
        // Scottish taxpayer, otherwise the basic rate (s.55B(1), (3); Wales is rUK, §2.6).
        let ma_amount = round_up(get("personal_allowance") * 0.1, 10.0) * scale;
        let ma_rate = if scottish.is_some() { get("scottish_basic_rate") } else { get("basic_rate") };
        Self {
            pa: amount("personal_allowance"),
            taper: amount("taper_threshold"),
            brl: amount("basic_rate_limit"),
            hrl: amount("higher_rate_limit"),
            main: rates(["basic_rate", "higher_rate", "additional_rate"]),
            savings: rates(["savings_basic_rate", "savings_higher_rate", "savings_additional_rate"]),
            dividend: rates(["dividend_ordinary_rate", "dividend_upper_rate", "dividend_additional_rate"]),
            property,
            starting_limit: amount("savings_starting_rate_limit"),
            savings_allowance: [amount("savings_allowance_basic"), amount("savings_allowance_higher")],
            dividend_allowance: amount("dividend_allowance"),
            scottish,
            ma_amount,
            ma_rate,
            cgt_exempt: amount("cgt_annual_exempt_amount"),
            cgt_rates: ["cgt_lower_rate", "cgt_higher_rate"].map(get),
        }
    }

    /// The personal allowance of s.35(1), as scaled.
    pub fn personal_allowance(&self) -> f64 {
        self.pa
    }

    /// The full savings allowance (uk.md §2.6: £1,000 for a basic-rate taxpayer).
    pub fn full_savings_allowance(&self) -> f64 {
        self.savings_allowance[0]
    }

    /// Whether these are a Scottish taxpayer's figures (uk.md §2.2, §2.7).
    pub fn is_scottish(&self) -> bool {
        self.scottish.is_some()
    }
}

/// One person's income for the year by component (uk.md §2.4, §2.11 step 1), and the gross
/// relief-at-source contributions they paid in it (§5.2).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PersonIncome {
    /// Non-savings, non-dividend income, with rental income in years it is not its own class.
    pub nsnd: f64,
    /// Rental income, its own class from 2027/28 (uk.md §2.4); NSND before.
    pub property: f64,
    /// Interest.
    pub savings: f64,
    /// Dividends.
    pub dividends: f64,
    /// Gross relief-at-source contributions (uk.md §5.2).
    pub ras_gross: f64,
    /// The year's gains less its losses, from general investment accounts and property: negative
    /// when losses are the larger (uk.md §14.1, §8 S13).
    pub gains: f64,
    /// Net losses of earlier years not yet used (uk.md §14.1, §8 S13).
    pub losses_brought_forward: f64,
}

/// One person's tax before any Marriage Allowance reduction, and what the household rules need.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersonTax {
    /// The tax.
    pub tax: Lin,
    /// Net income (uk.md §2.3 Step 2).
    pub net_income: Lin,
    /// Whether no income is charged above a basic rate (uk.md §16.3, §9 Q29b).
    pub basic_rate_only: bool,
    /// How far taxable income passes the limit that decides `basic_rate_only`.
    pub over_basic: f64,
    /// The savings allowance the person has (uk.md §2.8).
    pub savings_allowance: f64,
    /// The tax on their savings and dividends (uk.md §2.11 steps 10 and 11).
    pub savings_dividend_tax: f64,
    /// Savings above the starting rate that the full allowance would have covered and this one
    /// doesn't: above zero, income above a limit cut the allowance, a cliff (docs/07 §6.3).
    pub savings_allowance_lost: f64,
    /// How far taxable income passes the limit that cut the savings allowance.
    pub over_savings_limit: f64,
    /// The Marriage Allowance the person transfers to their partner (uk.md §16.3): nil unless
    /// they are the giver and the election applies.
    pub marriage_transferred: f64,
    /// Step 3 income: taxable income after the allowance, nil-rate income included (uk.md §14.1).
    pub taxable: Lin,
    /// The basic rate limit extended by relief-at-source contributions, which sets how many gains
    /// are at the lower rate (uk.md §14.1, §9 Q5).
    pub gains_band_top: f64,
    /// Capital gains tax (uk.md §14.1), after income tax.
    pub cgt: Lin,
    /// Net losses of the year, to carry forward (uk.md §14.1, §8 S13).
    pub loss_added: f64,
    /// Losses brought forward that this year's gains used.
    pub loss_used: f64,
    /// The lines.
    pub lines: Vec<Line>,
}

/// Labels of the rest-of-UK main rates (uk.md §2.6).
const MAIN: [&str; 3] = ["Basic rate", "Higher rate", "Additional rate"];
/// Labels of the Scottish rates (uk.md §2.7).
const SCOTTISH: [&str; 6] = [
    "Starter rate (Scotland)",
    "Basic rate (Scotland)",
    "Intermediate rate (Scotland)",
    "Higher rate (Scotland)",
    "Advanced rate (Scotland)",
    "Top rate (Scotland)",
];
const PROPERTY: [&str; 3] = ["Property basic rate", "Property higher rate", "Property additional rate"];
const SAVINGS: [&str; 3] = ["Savings basic rate", "Savings higher rate", "Savings additional rate"];
const DIVIDEND: [&str; 3] = ["Dividend ordinary rate", "Dividend upper rate", "Dividend additional rate"];

/// Builds the lines only when asked; the margin walk doesn't need them.
struct Lines(Option<Vec<Line>>);

impl Lines {
    fn push(&mut self, label: &'static str, base: f64, amount: f64) {
        if let Some(lines) = self.0.as_mut()
            && base != 0.0
        {
            lines.push(Line { label, base, amount });
        }
    }
}

/// The tax on taxable income stacked from `start` to `end`, band by band: band `i` runs from
/// `limits[i - 1]` (or the bottom) to `limits[i]` (or the top) and is charged at `rates[i]`.
fn charge(
    t: &mut Trace,
    lines: &mut Lines,
    (start, end): (Lin, Lin),
    limits: &[Lin],
    rates: &[f64],
    labels: &[&'static str],
) -> Lin {
    let mut tax = ZERO;
    for (i, (rate, label)) in rates.iter().zip(labels).enumerate() {
        let from = match i.checked_sub(1).and_then(|j| limits.get(j)) {
            Some(lo) => t.max(start, *lo),
            None => start,
        };
        let to = match limits.get(i) {
            Some(hi) => t.min(end, *hi),
            None => end,
        };
        let amount = t.pos(to - from);
        let due = amount * *rate;
        tax = tax + due;
        lines.push(label, amount.v, due.v);
    }
    tax
}

/// One person's tax. `nsnd` carries the rate of change the margin needs; `given` is the Marriage
/// Allowance they transfer (uk.md §16.3); `mode.round` applies s.35(3)'s rounding of the tapered
/// allowance.
fn person(t: &mut Trace, f: &YearFigures, income: &PersonIncome, nsnd: Lin, given: f64, mode: Mode) -> PersonTax {
    let mut lines = Lines(mode.lines.then(Vec::new));
    let g = income.ras_gross.max(0.0);
    // uk.md §2.4, §2.7, §9 Q3: rental income is its own class from 2027/28 for a rest-of-UK
    // taxpayer; a Scottish taxpayer's is taxed at Scottish rates, as NSND is, so it joins NSND.
    let own_property = f.property.filter(|_| f.scottish.is_none());
    let property_in = Lin::fixed(income.property.max(0.0));
    let (nsnd, property) = if own_property.is_some() { (nsnd, property_in) } else { (nsnd + property_in, ZERO) };
    let savings = Lin::fixed(income.savings.max(0.0));
    let dividends = Lin::fixed(income.dividends.max(0.0));

    // §2.11 steps 2-3: net income, and adjusted net income less the gross relief-at-source
    // contributions (s.58 Step 3; §2.5, §5.2).
    let net = nsnd + property + savings + dividends;
    let ani = net - Lin::fixed(g);
    // Step 4: the allowance less half the excess over the income limit (s.35(2)), rounded up to a
    // whole pound (s.35(3)).
    let excess = t.pos(ani - Lin::fixed(f.taper));
    let mut tapered = t.pos(Lin::fixed(f.pa) - excess * 0.5);
    if mode.round {
        tapered.v = round_up(tapered.v, 1.0);
    }
    // Marriage Allowance given up reduces the giver's allowance (s.55B(6); §16.3).
    let transferred = t.min(Lin::fixed(given.max(0.0)), tapered);
    let allowance = tapered - transferred;
    lines.push("Personal allowance", allowance.v, 0.0);
    lines.push("Personal allowance withdrawn above the income limit", f.pa - tapered.v, 0.0);
    lines.push("Marriage Allowance transferred to partner", transferred.v, 0.0);

    // Step 5: the allowance against NSND first, then property, savings and dividends (§2.8,
    // §9 Q12). From 2027/28 s.25(3A) puts NSND other than property first and leaves the rest to
    // the least-tax rule (§2.11 step 5); the pack keeps Q12's fixed order for the rest too (listed in uk.md §10).
    let mut left = allowance;
    let mut take = |t: &mut Trace, part: Lin| {
        let used = t.min(part, left);
        left = left - used;
        part - used
    };
    let n = take(t, nsnd);
    let p = take(t, property);
    let s = take(t, savings);
    let d = take(t, dividends);

    // Step 6: s.192(4) extends the basic and higher rate limits by the gross contribution; for a
    // Scottish taxpayer s.192(4A) extends the Scottish basic limit and every one above it, and
    // the pack extends the UK limits too, a reading that is not settled (§5.2, §9 Q5). Only the
    // comparison behind `uk.scottish_relief_extension_unsettled` leaves the UK limits alone.
    lines.push("Rate limits extended by relief at source contributions", g, 0.0);
    let uk_g = if f.scottish.is_some() && !mode.scottish_uk_extension { 0.0 } else { g };
    let brl = Lin::fixed(f.brl + uk_g);
    let hrl = Lin::fixed(f.hrl + uk_g);
    let uk_limits = [brl, hrl];

    // Steps 7-8: NSND from the bottom.
    let mut tax = match f.scottish {
        Some(sc) => {
            let [starter_top, intermediate, higher, advanced, top] = sc.limits;
            let limits = [starter_top, intermediate + g, higher + g, advanced + g, top + g].map(Lin::fixed);
            charge(t, &mut lines, (ZERO, n), &limits, &sc.rates, &SCOTTISH)
        }
        None => charge(t, &mut lines, (ZERO, n), &uk_limits, &f.main, &MAIN),
    };
    // Step 9: property above NSND, at the property rates (§2.6, §2.8).
    if let Some(rates) = own_property {
        tax = tax + charge(t, &mut lines, (n, n + p), &uk_limits, &rates, &PROPERTY);
    }

    // Step 10: savings. The starting rate covers what falls within the starting-rate limit of
    // taxable income, where it would otherwise be at the basic rate (s.12; §2.8).
    let a0 = n + p;
    let total = a0 + s + d;
    let limit = t.min(Lin::fixed(f.starting_limit), brl);
    let room = t.min(limit - a0, s);
    let starting = t.pos(room);
    // The savings allowance turns on whether any income is above the basic or higher rate
    // limit, nil-rate income included (s.12B(2)-(4), (8)); a Scottish taxpayer is judged by the
    // UK limits as if not Scottish (§2.9).
    let higher = t.above(total, brl);
    let additional = t.above(total, hrl);
    let [sa_basic, sa_higher] = f.savings_allowance;
    let sa = if additional {
        0.0
    } else if higher {
        sa_higher
    } else {
        sa_basic
    };
    let after_starting = s - starting;
    let nil = t.min(Lin::fixed(sa), after_starting);
    lines.push("Starting rate for savings", starting.v, 0.0);
    lines.push("Personal savings allowance", nil.v, 0.0);
    let savings_tax = charge(t, &mut lines, (a0 + starting + nil, a0 + s), &uk_limits, &f.savings, &SAVINGS);
    tax = tax + savings_tax;
    let sa_lost = (after_starting.v.min(sa_basic) - sa).max(0.0);
    let over_sa = if additional { total.v - hrl.v } else { total.v - brl.v };

    // Step 11: dividends on top; the first slice at the dividend nil rate (s.13A; §2.8).
    let b0 = a0 + s;
    let dividend_nil = t.min(Lin::fixed(f.dividend_allowance), d);
    lines.push("Dividend allowance", dividend_nil.v, 0.0);
    let dividend_tax = charge(t, &mut lines, (b0 + dividend_nil, b0 + d), &uk_limits, &f.dividend, &DIVIDEND);
    tax = tax + dividend_tax;

    // Basic-rate taxpayer for Marriage Allowance (§16.3, §9 Q29b): nothing above the basic rate
    // limit and, in Scotland, no NSND above the intermediate rate.
    let mut over_basic = total.v - brl.v;
    let mut basic_rate_only = !higher;
    if let Some(Scottish { limits: [_, _, higher_start, _, _], .. }) = f.scottish {
        let scottish_higher = Lin::fixed(higher_start + g);
        basic_rate_only &= !t.above(n, scottish_higher);
        over_basic = over_basic.max(n.v - scottish_higher.v);
    }

    PersonTax {
        tax,
        net_income: net,
        basic_rate_only,
        over_basic: over_basic.max(0.0),
        savings_allowance: sa,
        savings_dividend_tax: (savings_tax + dividend_tax).v,
        savings_allowance_lost: sa_lost,
        over_savings_limit: over_sa.max(0.0),
        marriage_transferred: transferred.v,
        taxable: total,
        gains_band_top: brl.v,
        cgt: ZERO,
        loss_added: 0.0,
        loss_used: 0.0,
        lines: lines.0.unwrap_or_default(),
    }
}

/// Capital gains tax for one person, after income tax (uk.md §14.1, §14.4), on their Step 3 income
/// (`p.taxable`) and extended UK basic rate limit (`p.gains_band_top`). Gains are the year's
/// gains net of its losses; a net loss pays nothing and is carried forward. Gains up to the unused
/// part of the band are at the lower rate and the rest at the higher; the exempt amount, then
/// losses brought forward, are set against the higher-rate gains first, where they save most
/// [S102 s.1K(5)]. The exempt amount never makes a loss [S102 s.1K(1)]. With `p.taxable` carrying
/// its rate of change, a pound of pension income that reaches the band's top moves a pound of
/// gains from the lower rate to the higher, which the margin shows (§14.4).
fn capital_gains(t: &mut Trace, f: &YearFigures, income: &PersonIncome, p: &mut PersonTax, want_lines: bool) {
    let net = if income.gains.is_finite() { income.gains } else { 0.0 };
    if net <= 0.0 {
        p.loss_added = -net;
        return;
    }
    let all = Lin::fixed(net);
    // The unused part of the extended basic rate limit holds the lower-rate gains.
    let band = t.pos(Lin::fixed(p.gains_band_top) - p.taxable);
    let lower = t.min(all, band);
    let higher = all - lower;
    // The exempt amount (s.1K(4)-(5)), against the higher-rate gains first.
    let exempt = Lin::fixed(f.cgt_exempt.max(0.0));
    let exempt_higher = t.min(exempt, higher);
    let exempt_lower = t.min(exempt - exempt_higher, lower);
    let (lower, higher) = (lower - exempt_lower, higher - exempt_higher);
    // Losses brought forward, after the exempt amount, the same way.
    let losses = Lin::fixed(income.losses_brought_forward.max(0.0));
    let used_higher = t.min(losses, higher);
    let used_lower = t.min(losses - used_higher, lower);
    let (lower, higher) = (lower - used_lower, higher - used_higher);
    let [lower_rate, higher_rate] = f.cgt_rates;
    p.cgt = lower * lower_rate + higher * higher_rate;
    p.loss_used = (used_higher + used_lower).v;
    if want_lines {
        let used = exempt_higher + exempt_lower;
        let push = |lines: &mut Vec<Line>, label, base: f64, amount| {
            if base != 0.0 {
                lines.push(Line { label, base, amount });
            }
        };
        push(&mut p.lines, "Capital gains annual exempt amount", used.v, 0.0);
        push(&mut p.lines, "Capital losses brought forward used", p.loss_used, 0.0);
        push(&mut p.lines, "Capital gains tax at the lower rate", lower.v, (lower * lower_rate).v);
        push(&mut p.lines, "Capital gains tax at the higher rate", higher.v, (higher * higher_rate).v);
    }
}

/// A Marriage Allowance election in the household (uk.md §16.3): indices into the people.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marriage {
    /// Who gives up part of their allowance.
    pub giver: usize,
    /// Who gets the tax reduction.
    pub receiver: usize,
    /// The receiver dies in the year: the giver's allowance is then not reduced (s.55B(7)).
    pub receiver_dies: bool,
}

/// What became of a Marriage Allowance election this year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarriageOutcome {
    /// Applied, with this reduction.
    Applied {
        /// The receiver's tax reduction.
        reduction: f64,
    },
    /// Not applied: the giver's income is above the personal allowance, by this much.
    GiverIncomeAboveAllowance {
        /// By how much.
        over: f64,
    },
    /// Not applied: the receiver pays tax above a basic rate; taxable income passes the limit by
    /// this much.
    ReceiverAboveBasicRate {
        /// By how much.
        over: f64,
    },
    /// Not applied: the giver's tax would rise by more than the receiver's falls, by this much.
    WouldCostMore {
        /// By how much the couple's tax would rise.
        extra: f64,
    },
}

/// The household's tax for the year.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Household {
    /// The total.
    pub total: Lin,
    /// Each person's tax, with any Marriage Allowance reduction taken off the receiver's.
    pub people: Vec<PersonTax>,
    /// The election's outcome, if there is one.
    pub marriage: Option<MarriageOutcome>,
}

/// How to compute.
#[derive(Clone, Copy, Debug)]
struct Mode {
    /// The person whose NSND income rises, and by how much.
    vary: Option<(usize, f64)>,
    round: bool,
    lines: bool,
    /// Whether a Scottish taxpayer's relief-at-source contributions extend the UK limits too, as
    /// the pack reads s.192(4) (uk.md §9 Q5, Q37).
    scottish_uk_extension: bool,
}

fn household_with(
    t: &mut Trace,
    f: &YearFigures,
    incomes: &[PersonIncome],
    marriage: Option<Marriage>,
    mode: Mode,
) -> Household {
    let nsnd = |i: usize, income: &PersonIncome| {
        let base = Lin::fixed(income.nsnd.max(0.0));
        match mode.vary {
            Some((who, extra)) if who == i => base + Lin { v: extra, d: 1.0 },
            _ => base,
        }
    };
    let compute =
        |t: &mut Trace, i: usize, income: &PersonIncome, given: f64| person(t, f, income, nsnd(i, income), given, mode);
    let mut people: Vec<PersonTax> = incomes.iter().enumerate().map(|(i, inc)| compute(t, i, inc, 0.0)).collect();
    let mut outcome = None;
    if let Some(m) = marriage
        && m.giver != m.receiver
        && let (Some(giver_income), Some(giver), Some(receiver)) =
            (incomes.get(m.giver), people.get(m.giver), people.get(m.receiver))
    {
        // §9 Q29b: the giver's income is below the personal allowance, and the receiver pays
        // tax at no rate above a basic rate.
        let giver_over = giver.net_income - Lin::fixed(f.pa);
        let giver_ok = !t.above(giver.net_income, Lin::fixed(f.pa));
        let receiver_ok = receiver.basic_rate_only;
        let receiver_over = receiver.over_basic;
        outcome = Some(if !giver_ok {
            MarriageOutcome::GiverIncomeAboveAllowance { over: giver_over.v }
        } else if !receiver_ok {
            MarriageOutcome::ReceiverAboveBasicRate { over: receiver_over }
        } else {
            // The giver with their allowance cut (s.55B(6)), unless the receiver dies in the year
            // (s.55B(7)), and the receiver's Step 6 reduction, limited to the tax due (§2.3,
            // §9 Q29c).
            let giver_after =
                if m.receiver_dies { giver.clone() } else { compute(t, m.giver, giver_income, f.ma_amount) };
            let relief = t.min(Lin::fixed(f.ma_amount * f.ma_rate), receiver.tax);
            // Orchestrator ruling on #107: a couple keeps the election only in a year it doesn't
            // raise their tax; otherwise it is not applied.
            let extra = (giver_after.tax - giver.tax) - relief;
            if t.above(extra, ZERO) {
                MarriageOutcome::WouldCostMore { extra: extra.v }
            } else {
                if let Some(slot) = people.get_mut(m.giver) {
                    *slot = giver_after;
                }
                if let Some(r) = people.get_mut(m.receiver) {
                    r.tax = r.tax - relief;
                    if mode.lines {
                        r.lines.push(Line {
                            label: "Marriage Allowance tax reduction",
                            base: f.ma_amount,
                            amount: -relief.v,
                        });
                    }
                }
                MarriageOutcome::Applied { reduction: relief.v }
            }
        });
    }
    // Capital gains tax comes last, on each person's Step 3 income after any Marriage Allowance
    // (uk.md §14.4).
    for (income, p) in incomes.iter().zip(people.iter_mut()) {
        capital_gains(t, f, income, p, mode.lines);
    }
    let total = people.iter().fold(ZERO, |acc, p| acc + p.tax + p.cgt);
    Household { total, people, marriage: outcome }
}

/// The household's tax, with every line, as the law computes it.
pub fn household(f: &YearFigures, incomes: &[PersonIncome], marriage: Option<Marriage>) -> Household {
    let mode = Mode { vary: None, round: true, lines: true, scottish_uk_extension: true };
    household_with(&mut Trace::default(), f, incomes, marriage, mode)
}

/// The household's tax on the other reading of s.192(4) for a Scottish taxpayer: their
/// relief-at-source contributions extend only the Scottish limits (s.192(4A)), not the UK limits
/// that govern their savings, dividends and gains (uk.md §9 Q5, Q37). The pack does not charge
/// this; it is what `uk.scottish_relief_extension_unsettled` compares against. Without lines.
pub fn household_without_scottish_uk_extension(
    f: &YearFigures,
    incomes: &[PersonIncome],
    marriage: Option<Marriage>,
) -> Household {
    let mode = Mode { vary: None, round: true, lines: false, scottish_uk_extension: false };
    household_with(&mut Trace::default(), f, incomes, marriage, mode)
}

/// Steps the margin walk takes before giving up on finding where the rate changes.
const MAX_STEPS: usize = 256;
/// How far past a turning point the walk looks, in pounds.
const PAST: f64 = 1e-6;

/// The marginal rate on person `who`'s next pound of NSND income, such as a pension withdrawal,
/// and how much more of it before that rate changes (docs/07 §6.2; uk.md §2.11). The rate counts
/// the whole household's tax, so a Marriage Allowance the extra pound costs shows. A jump in the
/// tax, such as the savings allowance falling at the basic rate limit, counts as a change.
pub fn margin(f: &YearFigures, incomes: &[PersonIncome], marriage: Option<Marriage>, who: usize) -> (f64, Option<f64>) {
    let eval = |extra: f64| {
        let mut t = Trace { on: true, turns: Vec::new() };
        let mode = Mode { vary: Some((who, extra)), round: false, lines: false, scottish_uk_extension: true };
        let total = household_with(&mut t, f, incomes, marriage, mode).total;
        (total, t.turns)
    };
    let (start, mut turns) = eval(0.0);
    let rate = start.d;
    let mut at = 0.0;
    for _ in 0..MAX_STEPS {
        // The nearest point at or after `at` where a comparison turns.
        let next = turns
            .iter()
            .filter(|g| g.d != 0.0)
            .map(|g| at - g.v / g.d)
            .filter(|x| x.is_finite() && *x >= at - PAST / 2.0)
            .fold(None, |best: Option<f64>, x| Some(best.map_or(x, |b| b.min(x))));
        let Some(next) = next else { return (rate, None) };
        let probe = next.max(at) + PAST;
        let (after, more) = eval(probe);
        let expected = start.v + rate * probe;
        let tolerance = 1e-9 * expected.abs().max(1.0) + 1e-6;
        if (after.d - rate).abs() > 1e-9 || (after.v - expected).abs() > tolerance {
            return (rate, Some(next.max(0.0)));
        }
        at = probe;
        turns = more;
    }
    (rate, None)
}

/// How much more NSND income, such as a pension withdrawal, a person can have before it reaches
/// `level` (uk.md §19; docs/07 §6.1 `target_room`), given their income now and the Marriage
/// Allowance they transfer (§16.3). Never negative. NSND sits at the bottom of the stack (§2.8), so
/// the level is on it alone; rental income counts with it in the years it is not its own class
/// (§2.4). In the taper the allowance falls by £1 for every £2 of adjusted net income above the
/// limit (§2.5), so the level moves as income rises and is solved for: the allowance before the
/// rounding of s.35(3), as the margins use.
pub fn room_to(f: &YearFigures, income: &PersonIncome, transferred: f64, level: Level) -> f64 {
    let own_property = f.property.is_some() && f.scottish.is_none();
    let property = income.property.max(0.0);
    let nsnd = income.nsnd.max(0.0) + if own_property { 0.0 } else { property };
    let other = if own_property { property } else { 0.0 } + income.savings.max(0.0) + income.dividends.max(0.0);
    let g = income.ras_gross.max(0.0);
    let at = match level {
        // §2.5: adjusted net income is net income less the gross relief-at-source contributions.
        Level::AdjustedNetIncome(limit) => limit + g - other,
        Level::Allowance | Level::AboveAllowance(_) => {
            // §5.2: relief at source extends a limit, not the allowance.
            let limit = if let Level::AboveAllowance(limit) = level { limit + g } else { 0.0 };
            let given = transferred.max(0.0);
            // The whole allowance: x = PA − M + K, while adjusted net income stays at or below
            // the income limit.
            let whole = f.pa - given + limit;
            if whole + other - g <= f.taper {
                whole
            } else {
                // In the taper: x = PA − (x + other − g − T) / 2 − M + K.
                let tapered = (f.pa - given + limit + (f.taper + g - other) / 2.0) / 1.5;
                if f.pa - (tapered + other - g - f.taper) / 2.0 > 0.0 { tapered } else { limit }
            }
        }
    };
    (at - nsnd).max(0.0)
}
