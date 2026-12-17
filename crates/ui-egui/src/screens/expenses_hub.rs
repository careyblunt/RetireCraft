//! What the Expenses hub's chart shows (docs/07 §11.2 "Spending", docs/ui-style-guide.md §2, #508): the plan's yearly
//! spending, essential and discretionary, piled a bar a calendar year. Plain Rust: no egui.
//!
//! Each expense counts at its yearly amount as entered, in the money of the plan's start, for the months it runs within
//! the plan, so the plan's first and last years count only their months within it. When it runs is read from the
//! plan's timeline (`list_timeline`), as Income's timeline dates its incomes ([`super::income::boundary_month`]). Nothing
//! is worked out that the plan doesn't say: how an expense grows other than with prices, and events that change
//! spending, are the projection's, and the chart's notes say so rather than guess them (AGENTS.md rule 15).

use super::data::{Growth, SpendingClass, StreamItem, TimelineResult};
use super::income::{boundary_month, month_index};
use super::spending::SpendingModel;
use crate::i18n::{tr, trf};

/// The plan's yearly spending, as the Expenses hub charts it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YearlySpending {
    /// Each calendar year the plan runs in, in words.
    pub years: Vec<String>,
    /// The essential spending in each year.
    pub essential: Vec<f64>,
    /// The discretionary spending in each year.
    pub discretionary: Vec<f64>,
    /// Each expense with no month within the plan, in words with why: it is left off the chart.
    pub undated: Vec<String>,
    /// Each expense charted at its amount as entered though it grows other than with prices, in words.
    pub as_entered: Vec<String>,
}

impl SpendingModel {
    /// The current plan's timeline, or why it could not be worked out; `None` with no plan.
    pub fn timeline(&self) -> Option<&Result<TimelineResult, String>> {
        self.timeline.as_ref()
    }

    /// Where the timeline places `stream`: the months it runs, `[start, end)` as [`month_index`] gives them, cut to the
    /// plan; or, in words, why it runs no month within the plan.
    fn months_within(&self, timeline: &TimelineResult, stream: &StreamItem, name: &str) -> Result<(i32, i32), String> {
        let place = |boundary| boundary_month(timeline, self.people(), &self.event_dates, boundary).map(|(at, _)| at);
        let undated = || trf("{item}: no date within the plan", &[("item", name)]);
        let (Some(start), Some(end)) = (place(&stream.start), place(&stream.end)) else { return Err(undated()) };
        // One that ends before it starts costs nothing, as Income says of an income that pays nothing.
        if end < start {
            return Err(trf("{item}: ends before it starts, so it costs nothing", &[("item", name)]));
        }
        let (start, end) = (start.max(month_index(timeline.start)), end.min(month_index(timeline.end)));
        if start < end { Ok((start, end)) } else { Err(undated()) }
    }

    /// The plan's yearly spending, essential and discretionary, by calendar year, read from its expenses and its
    /// timeline; empty, with no year, when the plan has no expense or its timeline could not be worked out.
    pub fn yearly_spending(&self) -> YearlySpending {
        let mut out = YearlySpending::default();
        let Some(Ok(timeline)) = &self.timeline else { return out };
        let expenses = self.expenses();
        if expenses.is_empty() {
            return out;
        }
        let first_year = timeline.start.year;
        // The plan runs to the month before its end.
        let last_year = (month_index(timeline.end) - 1).div_euclid(12).max(first_year);
        let years = usize::try_from(last_year - first_year + 1).unwrap_or(0);
        out.years = (first_year..=last_year).map(|year| year.to_string()).collect();
        out.essential = vec![0.0; years];
        out.discretionary = vec![0.0; years];
        for stream in &expenses {
            let name = self.expense_item_name(&stream.id);
            let (start, end) = match self.months_within(timeline, stream, &name) {
                Ok(months) => months,
                Err(why) => {
                    out.undated.push(why);
                    continue;
                }
            };
            if !matches!(stream.growth, Growth::Inflation { floor: None, cap: None }) {
                out.as_entered.push(name);
            }
            let row = match stream.class {
                SpendingClass::Essential => &mut out.essential,
                SpendingClass::Discretionary => &mut out.discretionary,
            };
            for (at, total) in row.iter_mut().enumerate() {
                let year_start = first_year.saturating_add(i32::try_from(at).unwrap_or(i32::MAX)).saturating_mul(12);
                let months = end.min(year_start.saturating_add(12)) - start.max(year_start);
                if months > 0 {
                    *total += stream.annual_amount * f64::from(months) / 12.0;
                }
            }
        }
        out
    }
}

/// The heading of the Expenses hub's chart, naming the plan and the money its amounts are in (§11.7 C6).
pub fn chart_heading(plan: &str) -> String {
    trf("Yearly spending in {plan}, in the money of the plan's start", &[("plan", plan)])
}

/// The names of the chart's two series, essential then discretionary.
pub fn series_names() -> [&'static str; 2] {
    [tr("Essential"), tr("Discretionary")]
}
