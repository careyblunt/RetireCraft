//! What the series charts (stacked area, stacked bar, line) hand back to the app besides pixels: the values at a period
//! for a readout, a table of every value, and a summary of numbers. None of it is English; the app writes the words.
//!
//! A value that is not [`drawable`] (NaN, infinite, absurdly large), or that a series is too short to have, is `None`
//! here and is skipped when drawn.

use crate::style::drawable;

/// One series: its name and a value for each period.
#[derive(Clone, Copy, Debug)]
pub struct Series<'a> {
    /// The series' name, in the app's words.
    pub label: &'a str,
    /// The value at each period, in the order of the chart's period labels. A series shorter than the periods has no
    /// value for the later ones; values past the last period are ignored.
    pub values: &'a [f64],
}

impl Series<'_> {
    /// The value at `index`, when there is one that can be drawn.
    pub fn at(&self, index: usize) -> Option<f64> {
        self.values.get(index).copied().filter(|v| drawable(*v))
    }
}

/// One series' value at a period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeriesValue<'a> {
    /// The series' name.
    pub label: &'a str,
    /// Its value, when it has one.
    pub value: Option<f64>,
}

/// Everything at one period: for a pointer or keyboard readout.
#[derive(Clone, Debug, PartialEq)]
pub struct Readout<'a> {
    /// The period's index.
    pub index: usize,
    /// The period's label.
    pub period: &'a str,
    /// Each series' value, in series order.
    pub values: Vec<SeriesValue<'a>>,
    /// The sum of the values that exist, for a stacked chart; `None` for a line chart or when no series has a value.
    pub total: Option<f64>,
    /// The value of the line over a stacked chart's bars ([`crate::Overline`]), when it has one.
    pub line: Option<SeriesValue<'a>>,
    /// The labels of the event marks at the period ([`crate::EventMark`]), in the order given.
    pub events: Vec<&'a str>,
    /// The stages that span the period ([`crate::Stage`]), in the order given.
    pub stages: Vec<&'a str>,
    /// Whether the period is recorded (before the divider, [`crate::Divider`]) rather than projected; `None` with no
    /// divider.
    pub recorded: Option<bool>,
}

/// One row of a [`DataTable`]: a period.
#[derive(Clone, Debug, PartialEq)]
pub struct TableRow {
    /// The period's label.
    pub label: String,
    /// One value for each of the table's columns.
    pub values: Vec<Option<f64>>,
    /// The sum of the row's values for a stacked chart.
    pub total: Option<f64>,
    /// The value of the line over a stacked chart's bars, when it has one.
    pub line: Option<f64>,
}

/// A chart's data as a table, for the "show as table" view: a row for each period, a column for each series.
#[derive(Clone, Debug, PartialEq)]
pub struct DataTable {
    /// The series' names, one a column.
    pub columns: Vec<String>,
    /// The periods.
    pub rows: Vec<TableRow>,
    /// Whether each row also has a total (a stacked chart's does).
    pub has_total: bool,
    /// The name of the line over a stacked chart's bars, when there is one: each row has its value.
    pub line: Option<String>,
}

/// A value and where it falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extreme {
    /// The period's index.
    pub index: usize,
    /// The value there.
    pub value: f64,
}

/// What a series did, in numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// The first value that exists.
    pub first: Option<f64>,
    /// The last value that exists.
    pub last: Option<f64>,
    /// The lowest value, at its first period.
    pub lowest: Option<Extreme>,
    /// The highest value, at its first period.
    pub highest: Option<Extreme>,
}

impl Stats {
    /// The statistics of values indexed from zero; `None` entries are missing.
    pub fn of(values: impl IntoIterator<Item = Option<f64>>) -> Stats {
        let mut stats = Stats::default();
        for (index, value) in values.into_iter().enumerate() {
            let Some(value) = value else { continue };
            stats.first = stats.first.or(Some(value));
            stats.last = Some(value);
            if stats.lowest.is_none_or(|e| value < e.value) {
                stats.lowest = Some(Extreme { index, value });
            }
            if stats.highest.is_none_or(|e| value > e.value) {
                stats.highest = Some(Extreme { index, value });
            }
        }
        stats
    }
}

/// One series' [`Stats`].
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesSummary<'a> {
    /// The series' name.
    pub label: &'a str,
    /// Its numbers.
    pub stats: Stats,
}

/// A chart in numbers, for the app to put into a translated sentence for the accessibility node.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary<'a> {
    /// The number of periods.
    pub periods: usize,
    /// The first period's label.
    pub first_period: Option<&'a str>,
    /// The last period's label.
    pub last_period: Option<&'a str>,
    /// Each series.
    pub series: Vec<SeriesSummary<'a>>,
    /// The totals' numbers, for a stacked chart.
    pub total: Option<Stats>,
    /// The line over a stacked chart's bars, when there is one.
    pub line: Option<SeriesSummary<'a>>,
}

/// The sum of the values that exist at `index`, `None` when none does.
pub(crate) fn total_at(series: &[Series<'_>], index: usize) -> Option<f64> {
    series.iter().filter_map(|s| s.at(index)).fold(None, |sum, v| Some(sum.unwrap_or(0.0) + v))
}

pub(crate) fn readout<'a>(
    labels: &'a [String],
    series: &[Series<'a>],
    index: usize,
    stacked: bool,
) -> Option<Readout<'a>> {
    let period = labels.get(index)?.as_str();
    let values = series.iter().map(|s| SeriesValue { label: s.label, value: s.at(index) }).collect();
    Some(Readout {
        index,
        period,
        values,
        total: if stacked { total_at(series, index) } else { None },
        line: None,
        events: Vec::new(),
        stages: Vec::new(),
        recorded: None,
    })
}

pub(crate) fn table(labels: &[String], series: &[Series<'_>], stacked: bool) -> DataTable {
    let rows = labels
        .iter()
        .enumerate()
        .map(|(i, label)| TableRow {
            label: label.clone(),
            values: series.iter().map(|s| s.at(i)).collect(),
            total: if stacked { total_at(series, i) } else { None },
            line: None,
        })
        .collect();
    DataTable { columns: series.iter().map(|s| s.label.to_owned()).collect(), rows, has_total: stacked, line: None }
}

pub(crate) fn summary<'a>(labels: &'a [String], series: &[Series<'a>], stacked: bool) -> Summary<'a> {
    Summary {
        periods: labels.len(),
        first_period: labels.first().map(String::as_str),
        last_period: labels.last().map(String::as_str),
        series: series
            .iter()
            .map(|s| SeriesSummary { label: s.label, stats: Stats::of((0..labels.len()).map(|i| s.at(i))) })
            .collect(),
        total: stacked.then(|| Stats::of((0..labels.len()).map(|i| total_at(series, i)))),
        line: None,
    }
}
