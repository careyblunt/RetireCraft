//! The Net worth destination's "Accounts only" view model (docs/07 §11.2 "Net worth", #663, epic #669): the spendable
//! money of the plan's single path, year by year. Plain Rust: no egui.
//!
//! **What it reads.** `project`'s periods only: each period's `accounts_total` and `unpaid_so_far` (#661), its ages and
//! its `shortfall`. Nothing is added up here that the projection does not give (rule 14).
//!
//! **What it holds.** One line of the accounts' balance at each tax year's end; below zero, from the first tax year
//! with spending that can't be paid, `-unpaid_so_far` as a second line, dashed by the chart's own line styles, so the
//! two are told apart by more than colour; a mark at the first such year that says the fact; and the plan's life events
//! at the year they fall in. Every amount is the projection's, unrounded; the chart writes them in whole units.

use super::chart_view::ChartRange;
use super::net_worth::{Dated, Marked};
use crate::i18n::{tr, trf};
use crate::shell::results::Month;
use retirecraft_ops::project::{Output, PeriodOut};

/// The name of the line of the accounts' balance.
pub fn accounts_layer() -> &'static str {
    tr("Accounts")
}

/// The name of the line of the spending left unpaid, which runs below zero.
pub fn unpaid_layer() -> &'static str {
    tr("Unpaid spending so far, below zero")
}

/// The first tax year with spending that can't be paid, as the chart marks it.
#[derive(Clone, Debug, PartialEq)]
pub struct Short {
    /// Its index among the periods.
    pub period: usize,
    /// The fact, as the mark says it: "Spending can't be fully paid from 2049/50 (Alex 75, Sam 74)".
    pub text: String,
    /// The same fact as the line under the chart says it: "On this path, spending can't be fully paid from 2049/50
    /// (Alex 75, Sam 74)."
    pub fact: String,
}

/// What the "Accounts only" view draws, as plain data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountsOnly {
    /// Each projected period's tax-year label.
    pub labels: Vec<String>,
    /// The accounts' balance at each period's end, then, when some period is short, `-unpaid_so_far` from the first
    /// short one on (`NaN` before it, where nothing is unpaid yet).
    pub series: Vec<(String, Vec<f64>)>,
    /// The first tax year with spending that can't be paid; `None` when every year is paid in full.
    pub short: Option<Short>,
    /// The plan's life events, at the period each falls in: retirements, deaths, pensions and other entitlements
    /// starting, spending steps and other events, moves, annuity purchases and debts cleared. An event's `id` opens it
    /// on Events; the others have an empty one.
    pub marks: Vec<Marked>,
    /// Each person's name and their age at each period, as text; empty where they are past their life expectancy.
    pub ages: Vec<(String, Vec<String>)>,
    /// The years the chart can be narrowed to besides the whole plan.
    pub ranges: Vec<ChartRange>,
}

impl AccountsOnly {
    /// The view of `output`'s periods. `people` is each person's name and the month their life expectancy ends in the
    /// plan, in household order; `starts` each period's first month; `last_end` the month its last period ends in;
    /// `ages` each person's name and ages at the periods (as [`super::net_worth::NetWorthModel::ages`] holds them,
    /// without the recorded history); `life` the plan's dated life events.
    pub fn of(
        output: &Output,
        people: &[(String, Option<Month>)],
        (starts, last_end): (&[Option<Month>], Option<Month>),
        ages: Vec<(String, Vec<String>)>,
        ranges: Vec<ChartRange>,
        life: &[Dated],
    ) -> AccountsOnly {
        let periods = &output.periods;
        let first_short = periods.iter().position(|p| p.shortfall > 0.0);
        let labels: Vec<String> = periods.iter().map(|p| p.label.clone()).collect();
        let mut series = vec![(accounts_layer().to_owned(), periods.iter().map(|p| p.accounts_total).collect())];
        if let Some(first) = first_short {
            let unpaid = periods.iter().enumerate().map(|(i, p)| if i < first { f64::NAN } else { -p.unpaid_so_far });
            series.push((unpaid_layer().to_owned(), unpaid.collect()));
        }
        let short = first_short
            .and_then(|at| periods.get(at).map(|p| short_of(at, p, people, starts.get(at).copied().flatten())));
        // The period a month falls in: the last that starts at or before it, none after the last one ends.
        let period_of = |month: Month| {
            if last_end.is_some_and(|end| month >= end) {
                return None;
            }
            starts.iter().rposition(|s| s.is_some_and(|s| s <= month))
        };
        let marks = life
            .iter()
            .filter_map(|e| Some(Marked { id: e.id.clone(), name: e.name.clone(), period: period_of(e.month)? }))
            .collect();
        AccountsOnly { labels, series, short, marks, ages, ranges }
    }

    /// The events that open on Events, marked at period `index`, in the order they were given.
    pub fn events_at(&self, index: usize) -> impl Iterator<Item = &Marked> {
        self.marks.iter().filter(move |m| m.period == index && !m.id.is_empty())
    }
}

/// "Spending can't be fully paid from 2049/50 (Alex 75, Sam 74)": the tax year and each person's age in it, for those
/// whose life expectancy has not ended before it starts. A fact, with no verdict (R17).
fn short_of(at: usize, period: &PeriodOut, people: &[(String, Option<Month>)], start: Option<Month>) -> Short {
    let ages: Vec<String> = people
        .iter()
        .zip(&period.ages)
        .filter(|((_, death), _)| match (death, start) {
            (Some(death), Some(start)) => *death >= start,
            _ => true,
        })
        .map(|((name, _), age)| trf("{person} {age}", &[("person", name), ("age", &age.to_string())]))
        .collect();
    let (year, people) = (period.label.as_str(), ages.join(", "));
    let (text, fact) = if ages.is_empty() {
        (
            trf("Spending can't be fully paid from {year}", &[("year", year)]),
            trf("On this path, spending can't be fully paid from {year}.", &[("year", year)]),
        )
    } else {
        (
            trf("Spending can't be fully paid from {year} ({people})", &[("year", year), ("people", &people)]),
            trf(
                "On this path, spending can't be fully paid from {year} ({people}).",
                &[("year", year), ("people", &people)],
            ),
        )
    };
    Short { period: at, text, fact }
}
