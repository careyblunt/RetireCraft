//! Overview's "Paths still paying" (#664, epic #669): under the net-worth fan, on the same tax-year axis and width, the
//! share of the simulated paths that have paid spending in every year so far, on a scale of its own from 0 to 100%. It
//! starts at 100% and only falls, a step in each tax year in which paths first ran short, and ends at the share of paths
//! that last. The fan's bands hide a failure under a tenth of the paths and a home keeps net worth high after spendable
//! money has run out, so this says it in paths.
//!
//! The figures are `monte_carlo`'s own: its diagnostics give, for each tax year, how many paths first ran short in it,
//! and the running total is their sum, so the CLI and the MCP server hold the same numbers. The model is plain Rust
//! ([`StillPaying`]); [`show`] draws it. It states figures and no verdict (R17).

use crate::chart::{TableData, TableOptions, table};
use crate::format::{integer, money, percent};
use crate::i18n::{tr, trf, trn};
use crate::overview::{FanInputs, OverviewModel, page_surface};
use crate::panel::Panel;
use crate::projection::figures_and_disclaimer;
use crate::uncertainty::{DiagnosticsOut, ages_of};
use craft::egui::Ui;
use craft::ui::contract::{Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::sections::Section;
use retirecraft_charts::{ChartStyle, Line, Palette, Series};
use retirecraft_money::Style;
use retirecraft_ops::project::Output;

/// One tax year of the simulated paths.
#[derive(Clone, Debug, PartialEq)]
pub struct YearPaying {
    /// The tax year's label.
    pub label: String,
    /// Each person's age at its start, as "name age".
    pub ages: String,
    /// How many paths first ran short in it.
    pub first_short: u32,
    /// How many paths had run short by its end, in it or before: the sum of `first_short` up to it.
    pub ran_short: u32,
    /// How many paths had paid spending in every year up to its end.
    pub paying: u32,
}

/// The paths still paying, year by year, from the plan's first tax year to its last.
#[derive(Clone, Debug, PartialEq)]
pub struct StillPaying {
    /// The paths that ran.
    pub paths: u32,
    /// One entry a tax year of the single path, in order.
    pub years: Vec<YearPaying>,
}

impl StillPaying {
    /// The paths still paying after each tax year of `output`, from `diagnostics`' count of the paths that first ran
    /// short in each, out of `paths` that ran. `None` when the counts are not of these tax years, or add up to more
    /// than the paths that ran: nothing is then drawn that the run did not say.
    pub fn of(output: &Output, diagnostics: &DiagnosticsOut, paths: u32) -> Option<StillPaying> {
        let counted: u64 = diagnostics.depletion_by_tax_year.iter().map(|bin| u64::from(bin.paths)).sum();
        let mut ran_short = 0_u32;
        let mut years = Vec::with_capacity(output.periods.len());
        for period in &output.periods {
            let first_short: u32 = diagnostics
                .depletion_by_tax_year
                .iter()
                .filter(|bin| bin.tax_year == period.tax_year)
                .map(|bin| bin.paths)
                .sum();
            ran_short = ran_short.saturating_add(first_short);
            years.push(YearPaying {
                label: period.label.clone(),
                ages: ages_of(output, period.tax_year),
                first_short,
                ran_short,
                paying: paths.saturating_sub(ran_short),
            });
        }
        let seen = u64::from(ran_short);
        (!years.is_empty() && seen == counted && ran_short <= paths && paths > 0)
            .then_some(StillPaying { paths, years })
    }

    /// How many paths ran short at some point in the plan.
    pub fn failed(&self) -> u32 {
        self.years.last().map_or(0, |y| y.ran_short)
    }

    /// The share of paths that had paid spending in every year up to the end of year `index`, from 0 to 1.
    pub fn share(&self, index: usize) -> Option<f64> {
        self.years.get(index).map(|y| f64::from(y.paying) / f64::from(self.paths.max(1)))
    }

    /// [`StillPaying::share`] for every year.
    pub fn shares(&self) -> Vec<f64> {
        (0..self.years.len()).filter_map(|i| self.share(i)).collect()
    }

    /// What the readout says of year `index`: how many paths had run short by its end, and how many had paid spending
    /// in every year.
    pub fn readout(&self, index: usize) -> String {
        let Some(year) = self.years.get(index) else { return String::new() };
        trf(
            "By {year}, {short} of {paths} had run short; {paying} had paid spending in every year.",
            &[
                ("year", &year.label),
                ("short", &integer(u64::from(year.ran_short))),
                ("paths", &trn(u64::from(self.paths), "{n} path", "{n} paths")),
                ("paying", &integer(u64::from(year.paying))),
            ],
        )
    }
}

/// A share as a percentage for the axis, read from a tick that may sit a hair under a whole percent.
fn axis_label(share: f64) -> String {
    // A share under half a percent is 0%, not "less than 1%": an axis says where its zero is.
    percent(if share < 0.005 { 0.0 } else { (share + 1e-9).min(1.0) })
}

/// The chart's name: its visible heading, then what it shows in words, so a screen reader gets the picture's content
/// (rule 21).
fn summary(heading: &str, still: &StillPaying) -> String {
    let (first, last) = (still.years.first(), still.years.last());
    let start = still.share(0).map(percent).unwrap_or_default();
    let end = still.share(still.years.len().saturating_sub(1)).map(percent).unwrap_or_default();
    let text = trf(
        "Chart from tax year {first} to {last}, on a scale of 0 to 100%: the share of {paths} that had paid spending in every year so far is {start} after the first year and {end} after the last. {failed} ran short in all.",
        &[
            ("first", first.map_or("", |y| y.label.as_str())),
            ("last", last.map_or("", |y| y.label.as_str())),
            ("paths", &trn(u64::from(still.paths), "{n} simulated path", "{n} simulated paths")),
            ("start", &start),
            ("end", &end),
            ("failed", &integer(u64::from(still.failed()))),
        ],
    );
    trf("{heading}: {summary}", &[("heading", heading), ("summary", &text)])
}

/// The counts as a table: a row for each tax year.
fn counts_table(heading: &str, still: &StillPaying) -> TableData {
    let rows = still
        .years
        .iter()
        .enumerate()
        .map(|(i, y)| {
            vec![
                y.label.clone(),
                y.ages.clone(),
                integer(u64::from(y.first_short)),
                integer(u64::from(y.ran_short)),
                integer(u64::from(y.paying)),
                still.share(i).map(percent).unwrap_or_default(),
            ]
        })
        .collect();
    TableData {
        label: trf("{heading}, as a table", &[("heading", heading)]),
        headers: vec![
            tr("Tax year").to_owned(),
            tr("Ages").to_owned(),
            tr("Paths that first ran short").to_owned(),
            tr("Paths that had run short by its end").to_owned(),
            tr("Paths that had paid spending in every year").to_owned(),
            tr("Share still paying").to_owned(),
        ],
        rows,
    }
}

/// Why the chart is not shown, in words, when it is not (rule 15).
fn why_not(model: &OverviewModel, spending: bool, running: bool) -> &'static str {
    if !spending {
        tr("Not shown: the plan has no spending yet, so no simulated path can run short.")
    } else if model.gauge.is_none() {
        if running {
            tr("Not shown yet: the simulated paths are still running.")
        } else {
            tr("Not shown: this result has no simulated paths.")
        }
    } else if model.what_if {
        tr(
            "Not shown for a what-if result yet: what-if gives the share of paths that last, but not the tax year each path that ran short first did so in.",
        )
    } else {
        tr("Not shown: the run did not give the tax year each path that ran short first did so in.")
    }
}

/// "Paths still paying": its chart under the fan, its readout for the tax year the fan's slider is on, and "About this
/// chart", closed until the user opens it, which holds what the line is and the figures and disclaimer (#660). With
/// no path short there is a sentence and no line; when the result has no such figures, the reason.
///
/// `selected` is the fan's slider; `as_table` is the fan's "Show as table" toggle, which swaps this chart for its table
/// as well.
pub fn show(
    ui: &mut Ui,
    output: &Output,
    model: &OverviewModel,
    spending: bool,
    running: bool,
    selected: f64,
    as_table: bool,
) {
    let heading = tr("Paths still paying");
    Panel::new(heading).show(ui, |ui| {
        let still = model.still_paying.as_ref().filter(|_| spending);
        match still {
            None => {
                Text::new(why_not(model, spending, running)).shade(Shade::Muted).show(ui);
            }
            Some(still) if still.failed() == 0 => {
                Text::new(trf(
                    "None of the {paths} simulated paths ran short, so every one paid spending in every year.",
                    &[("paths", &integer(u64::from(still.paths)))],
                ))
                .show(ui);
            }
            Some(still) => chart(ui, output, heading, still, selected, as_table),
        }
        about(ui, output, still.is_some_and(|s| s.failed() > 0));
    });
}

/// The picture or its table, its key and the readout.
fn chart(ui: &mut Ui, output: &Output, heading: &'static str, still: &StillPaying, selected: f64, as_table: bool) {
    let last = still.years.len().saturating_sub(1);
    let index = (selected.round().max(0.0) as usize).min(last);
    if as_table {
        table(ui, &counts_table(heading, still), &TableOptions::full_height());
    } else {
        let labels: Vec<String> = still.years.iter().map(|y| y.label.clone()).collect();
        let shares = still.shares();
        let (currency, fan_inputs) = (output.currency.clone(), FanInputs::of(output));
        let surface = page_surface(ui);
        let patterns = crate::chart::patterns(ui);
        Picture::painter(summary(heading, still), ThumbAspect::new(6, 1), |cx: &ContentPainterCx<'_>, rect| {
            let tokens = cx.style_cx().tokens;
            // The fan's axis text sets where its plot starts, so this plot starts there too: a tax year is above its own.
            let fan_style = ChartStyle::on_surface(tokens, surface).with_patterns(patterns);
            let axis = |v: f64| money(&currency, v, Style::Compact);
            let gutter = fan_inputs
                .as_ref()
                .map_or(0.0, |f| f.fan().layout(&cx.painter, rect, &fan_style, &axis).plot.left() - rect.left());
            let style = ChartStyle::on_surface_in(tokens, surface, Palette::Accent).with_patterns(patterns);
            let series = [Series { label: heading, values: &shares }];
            Line::new(&labels, &series).without_legend().stepped().value_range(0.0, 1.0).gutter_at_least(gutter).paint(
                &cx.painter,
                rect,
                &style,
                &axis_label,
                Some(index),
            );
        })
        .extent(PictureSize::Fill)
        .show(ui);
        // What the mark is, in words, so colour is not the only signal (rule 21).
        Text::new(tr(
            "Line: the share of simulated paths that had paid spending in every year up to and including each tax year. Its scale is its own, 0 to 100%, and it is marked on the tax year the slider above is on.",
        ))
        .shade(Shade::Muted)
        .show(ui);
    }
    Text::new(still.readout(index)).show(ui);
}

/// The fold's header: "About this chart", then the tax year of the figures it holds, so it is said without opening the fold
/// (R18, #660).
pub fn about_title(output: &Output) -> String {
    let years: Vec<&str> = output.figures.years.iter().map(|y| y.label.as_str()).collect();
    match years.as_slice() {
        [] => tr("About this chart").to_owned(),
        [year] => trf("About this chart: figures for tax year {year}", &[("year", year)]),
        years => trf("About this chart: figures for tax years {years}", &[("years", &years.join(", "))]),
    }
}

/// "About this chart": what the line is, and the figures and disclaimer.
fn about(ui: &mut Ui, output: &Output, charted: bool) {
    Section::new(about_title(output)).id_salt("about_paths_still_paying").initially_open(false).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            if charted {
                Text::new(tr(
                    "A simulated path has paid spending in every year so far until the first tax year in which its spending and tax were not paid in full. The line starts at 100% and can only fall, for a path that has run short stays out of it. It ends at the share of paths that last, which the first figure of this screen gives. The fan above shows net worth, which can stay high after the money to pay spending has run out.",
                ))
                .show(ui);
                Text::new(tr("\"Show as table\" gives each tax year's counts in place of both charts."))
                    .show(ui);
            }
            figures_and_disclaimer(ui, &output.figures, &output.disclaimer);
        });
    });
}
