//! Every tax year's figures for a run, built from a [`FiguresTimeline`] (docs/07 §6.4): a known
//! year as it is; a later year from the year before it, indexed where the law indexes, then the
//! scheduled changes that start that year. Chaining year by year matters: a threshold frozen to
//! 2030/31 is indexed from its 2030/31 value in 2031/32, not from 2026/27 (uk.md §2.12).

use std::collections::BTreeMap;

use retirecraft_core::{FigureValue, FiguresTimeline, Issue};

use crate::figures::{FIGURES, Indexing, read_year};

/// The figures of each tax year from the first known year to the last one asked for.
#[derive(Clone, Debug, Default)]
pub struct Book {
    years: BTreeMap<i32, BTreeMap<String, f64>>,
}

/// The value a scheduled change sets, in the pack's units: an age in whole and part years.
fn number(value: &FigureValue) -> Option<f64> {
    match value {
        FigureValue::Amount(n) | FigureValue::Rate(n) => Some(*n),
        FigureValue::Age { years, months } => Some(f64::from(*years) + f64::from(*months) / 12.0),
        FigureValue::Date(_) => None,
    }
}

/// `value` grown by `factor`, rounded up to a multiple of `step` (uk.md §2.12: ITA 2007 s.57(3)
/// and s.21(3), (3A) round up). A value already on a multiple stays there.
fn round_up(value: f64, factor: f64, step: f64) -> f64 {
    let units = value * factor / step;
    let units = if (units - units.round()).abs() < 1e-9 { units.round() } else { units.ceil() };
    units * step
}

impl Book {
    /// The book from `timeline`'s first known year through `through`. `growth(y)` is how much
    /// prices rise from the start of tax year `y − 1` to the start of `y`. With `held`, the
    /// scenario assumes frozen thresholds stay frozen when the freeze in law ends (uk.md §2.12), so
    /// no statutory figure is indexed; figures the pack indexes still are.
    ///
    /// # Errors
    /// No known year, or a known year whose figures the pack can't read.
    pub fn new(
        timeline: &FiguresTimeline,
        growth: impl Fn(i32) -> f64,
        held: bool,
        through: i32,
    ) -> Result<Self, Vec<Issue>> {
        let mut known: BTreeMap<i32, BTreeMap<String, f64>> = BTreeMap::new();
        let mut issues = Vec::new();
        for (year, figures) in &timeline.known {
            match read_year(&figures.data, &format!("figures.{year}")) {
                Ok(values) => {
                    known.insert(*year, values.into_iter().map(|(k, v)| (k.to_owned(), v)).collect());
                }
                Err(found) => issues.extend(found),
            }
        }
        let Some(first) = known.keys().next().copied() else {
            issues.push(crate::data::issue(
                "no_figures",
                "figures",
                "The UK pack needs figures for at least one tax year".to_owned(),
            ));
            return Err(issues);
        };
        if !issues.is_empty() {
            return Err(issues);
        }
        // A plan lasts at most a few lifetimes; the bound keeps a hostile `through` finite.
        let through = through.clamp(first, first.saturating_add(200));
        let mut years: BTreeMap<i32, BTreeMap<String, f64>> = BTreeMap::new();
        let mut previous: Option<BTreeMap<String, f64>> = None;
        for year in first..=through {
            let mut values = match (known.get(&year), previous.take()) {
                (Some(values), _) => values.clone(),
                (None, Some(mut values)) => {
                    // `held` freezes only the thresholds the law indexes (uk.md §2.12); a figure the
                    // pack itself indexes, such as a Scottish band, keeps rising with prices.
                    let factor = growth(year);
                    for f in FIGURES {
                        let Some(v) = values.get_mut(f.id) else { continue };
                        match f.indexing {
                            Indexing::Statutory(_) if held => {}
                            // ITA 2007 s.57(2) (personal allowance) and s.21(1) (basic rate limit,
                            // s.21(3); starting rate limit for savings, s.21(3A)) apply only "if the
                            // consumer prices index for the September before the start of a tax year
                            // is higher than it was for the previous September". In a year of no rise
                            // the amount stays; the next rise steps from that amount (uk.md §2.12).
                            Indexing::Statutory(step) if factor > 1.0 => *v = round_up(*v, factor, step),
                            Indexing::Statutory(_) => {}
                            Indexing::Pack => *v *= factor,
                            Indexing::Never | Indexing::HigherRateLimit => {}
                        }
                    }
                    // Law already made for this year (docs/07 §6.4): not an estimate, not indexed.
                    for change in timeline.scheduled.iter().filter(|c| c.from_tax_year == year) {
                        if let Some(n) = number(&change.value) {
                            values.insert(change.figure.clone(), n);
                        }
                    }
                    values
                }
                (None, None) => BTreeMap::new(),
            };
            // ITA 2007 s.10(5A): twice the personal allowance plus the taper threshold (uk.md
            // §2.6, §2.12), in every year, so an edited personal allowance moves it.
            if let (Some(pa), Some(taper)) =
                (values.get("personal_allowance").copied(), values.get("taper_threshold").copied())
            {
                values.insert("higher_rate_limit".to_owned(), 2.0 * pa + taper);
            }
            previous = Some(values.clone());
            years.insert(year, values);
        }
        Ok(Self { years })
    }

    /// Figure `id` in tax year `year`. A year before the first known one takes the first; a year
    /// past the last built takes the last.
    pub fn get(&self, year: i32, id: &str) -> Option<f64> {
        let values =
            self.years.range(..=year).next_back().or_else(|| self.years.iter().next()).map(|(_, values)| values)?;
        values.get(id).copied()
    }
}
