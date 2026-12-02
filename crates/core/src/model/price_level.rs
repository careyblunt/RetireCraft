// Ported from `crates/engine/src/model/price_level.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the path is laid on the fiscal-year grid, so period 0 is the stub to the next fiscal-year
// start and `over_calendar_years` becomes `over_fiscal_years`; the cached levels move from
// `PricePath` into `PriceCurve`, which also takes `Inflation { floor, cap }` (C7, section 5.4)
// and the `deflator`; `index_to` comes from `presets.rs`.
//
//! The price level a run is measured against (docs/07 §7.2): nominal figures plus deflators.
//!
//! [`PriceLevel`] is the input; [`PriceCurve`] is it laid on a fiscal-year grid, which answers
//! two questions on two clocks, as eelozano's did:
//!
//! - `growth` measures from the plan start in fractional years: the deflator's exponent, and
//!   every figure grown "from plan start" by the stream convention. Period 0 may be a stub, so
//!   its rate applies to the stub's share of a year.
//! - `over_fiscal_years` measures fiscal-year start to fiscal-year start: how a pack's figures
//!   index from the tax year they were published for.

use crate::time::{FiscalYear, YearMonth};

/// How prices move through a run (§7.2, ported).
#[derive(Clone, Debug, PartialEq)]
pub enum PriceLevel {
    /// One yearly rate, every year.
    Constant(f64),
    /// One rate per period, then `assumed` past the end: a stress test's inflation (§7.5) or a
    /// history file's.
    Path(PricePath),
}

/// A sequence of yearly inflation rates laid on the projection's periods (§7.2).
#[derive(Clone, Debug, PartialEq)]
pub struct PricePath {
    /// The plan's first month, where period 0 starts.
    pub start: YearMonth,
    /// The rate before the sequence and past its end: the scenario's own inflation.
    pub assumed: f64,
    /// `rates[n]` is the yearly inflation in period `n`.
    pub rates: Vec<f64>,
}

/// A [`PriceLevel`] laid on a fiscal-year grid, with its cumulative levels worked out once.
#[derive(Clone, Debug, PartialEq)]
pub struct PriceCurve {
    kind: CurveKind,
}

#[derive(Clone, Debug, PartialEq)]
enum CurveKind {
    Constant(f64),
    Path(PathCurve),
}

#[derive(Clone, Debug, PartialEq)]
struct PathCurve {
    /// The tax year period 0 falls in.
    start_tax_year: i32,
    /// Share of a year period 0 covers: 1.0 when the plan starts on a fiscal-year start.
    first_fraction: f64,
    assumed: f64,
    rates: Vec<f64>,
    /// Price level at each period's start relative to the plan start, one more entry than
    /// `rates`: the last is where the sequence ends.
    at_period: Vec<f64>,
    /// Price level at each fiscal-year start from `start_tax_year`, relative to the start of that
    /// fiscal year, one more entry than `rates`.
    at_fiscal_year: Vec<f64>,
}

/// The yearly rate held between a floor and a cap, where each is given. The floor is applied
/// first, so a floor above the cap gives the cap.
fn held(rate: f64, floor: Option<f64>, cap: Option<f64>) -> f64 {
    let raised = floor.map_or(rate, |f| rate.max(f));
    cap.map_or(raised, |c| raised.min(c))
}

impl PriceCurve {
    /// The curve of `prices` on the grid of a pack with `fiscal`. A [`PricePath`] is laid on the
    /// periods starting at its own `start`.
    pub fn new(prices: &PriceLevel, fiscal: FiscalYear) -> Self {
        let kind = match prices {
            PriceLevel::Constant(rate) => CurveKind::Constant(*rate),
            PriceLevel::Path(path) => {
                let first_fraction = path.start.months_until(fiscal.next_start_after(path.start)) as f64 / 12.0;
                let mut at_period = vec![1.0];
                let mut at_fiscal_year = vec![1.0];
                for (n, rate) in path.rates.iter().enumerate() {
                    let length = if n == 0 { first_fraction } else { 1.0 };
                    let last_period = at_period.last().copied().unwrap_or(1.0);
                    let last_year = at_fiscal_year.last().copied().unwrap_or(1.0);
                    at_period.push(last_period * (1.0 + rate).powf(length));
                    at_fiscal_year.push(last_year * (1.0 + rate));
                }
                CurveKind::Path(PathCurve {
                    start_tax_year: fiscal.tax_year_of(path.start),
                    first_fraction,
                    assumed: path.assumed,
                    rates: path.rates.clone(),
                    at_period,
                    at_fiscal_year,
                })
            }
        };
        PriceCurve { kind }
    }

    /// How much prices rise over `years`, starting `from` years after the plan start. `Constant`
    /// ignores `from`: every stretch of the same length rises by the same factor.
    pub fn growth(&self, from: f64, years: f64) -> f64 {
        match &self.kind {
            CurveKind::Constant(rate) => (1.0 + rate).powf(years),
            CurveKind::Path(path) => path.level(from + years) / path.level(from),
        }
    }

    /// Like [`PriceCurve::growth`], with each period's yearly rate held between `floor` and `cap`
    /// first (C7). A stretch that crosses periods is taken period by period, so a cap bounds
    /// every year and not only the average. With neither bound it is `growth`.
    pub fn growth_held(&self, from: f64, years: f64, floor: Option<f64>, cap: Option<f64>) -> f64 {
        if floor.is_none() && cap.is_none() {
            return self.growth(from, years);
        }
        match &self.kind {
            CurveKind::Constant(rate) => (1.0 + held(*rate, floor, cap)).powf(years),
            CurveKind::Path(path) => path.growth_held(from, years, floor, cap),
        }
    }

    /// The deflator `years` after the plan start: what a nominal amount is multiplied by to give
    /// plan-start money. It falls with positive inflation and is 1 with none.
    pub fn deflator(&self, years: f64) -> f64 {
        1.0 / self.growth(0.0, years)
    }

    /// How much prices rise from the start of the fiscal year that begins in `from_tax_year` to
    /// the start of the one that begins in `to_tax_year`. Below 1 when `to_tax_year` is the
    /// earlier.
    pub fn over_fiscal_years(&self, from_tax_year: i32, to_tax_year: i32) -> f64 {
        match &self.kind {
            CurveKind::Constant(rate) => (1.0 + rate).powi(to_tax_year.saturating_sub(from_tax_year)),
            CurveKind::Path(path) => path.fiscal_year_start(to_tax_year) / path.fiscal_year_start(from_tax_year),
        }
    }
}

impl PathCurve {
    /// Years from the plan start to period `n`'s start.
    fn period_start(&self, n: usize) -> f64 {
        match n {
            0 => 0.0,
            n => self.first_fraction + (n - 1) as f64,
        }
    }

    /// The period that `t` years after the plan start falls in. Period starts are month counts
    /// over 12, which are not exact in binary, so a `t` that is a period start must not floor
    /// into the period before it.
    fn period_at(&self, t: f64) -> usize {
        if t < self.first_fraction { 0 } else { (t - self.first_fraction + 1e-9).floor() as usize + 1 }
    }

    fn rate(&self, n: usize) -> f64 {
        self.rates.get(n).copied().unwrap_or(self.assumed)
    }

    /// Price level `t` years after the plan start, relative to it.
    fn level(&self, t: f64) -> f64 {
        if t <= 0.0 || self.rates.is_empty() {
            return (1.0 + self.assumed).powf(t);
        }
        let n = self.period_at(t).min(self.rates.len());
        let base = self.at_period.get(n).copied().unwrap_or(1.0);
        base * (1.0 + self.rate(n)).powf(t - self.period_start(n))
    }

    fn growth_held(&self, from: f64, years: f64, floor: Option<f64>, cap: Option<f64>) -> f64 {
        if years < 0.0 {
            // Backwards over a stretch is the inverse of forwards over it, as `growth` has it.
            return 1.0 / self.growth_held(from + years, -years, floor, cap);
        }
        let end = from + years;
        let mut t = from;
        let mut factor = 1.0;
        while t < end {
            // Before the plan start the assumed rate applies throughout.
            let (rate, stop) = if t < 0.0 {
                (self.assumed, 0.0)
            } else {
                let n = self.period_at(t);
                (self.rate(n), self.period_start(n + 1))
            };
            let stop = stop.min(end);
            factor *= (1.0 + held(rate, floor, cap)).powf(stop - t);
            if stop <= t {
                break;
            }
            t = stop;
        }
        factor
    }

    /// Price level at the start of the fiscal year beginning in `tax_year`, relative to the start
    /// of the fiscal year the plan starts in.
    fn fiscal_year_start(&self, tax_year: i32) -> f64 {
        let k = i64::from(tax_year) - i64::from(self.start_tax_year);
        let len = self.rates.len() as i64;
        let assumed_years = |years: i64| (1.0 + self.assumed).powf(years as f64);
        if k < 0 {
            assumed_years(k)
        } else if k <= len {
            usize::try_from(k).ok().and_then(|k| self.at_fiscal_year.get(k)).copied().unwrap_or(1.0)
        } else {
            self.at_fiscal_year.last().copied().unwrap_or(1.0) * assumed_years(k - len)
        }
    }
}

/// `base` indexed by `factor` (how much prices rose since the figure was published, from
/// [`PriceCurve::over_fiscal_years`]) and rounded down to a multiple of the statutory `increment`.
/// Statutory figures hold for a few years and then step, so smooth growth would drift from the
/// real schedule. An `increment` that is not positive leaves the indexed figure unrounded.
pub fn index_to(base: f64, increment: f64, factor: f64) -> f64 {
    let indexed = base * factor;
    if increment > 0.0 { (indexed / increment).floor() * increment } else { indexed }
}
