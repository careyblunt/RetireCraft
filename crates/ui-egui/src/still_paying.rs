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
use craft::egui::{Rect, pos2};
use craft::ui::contract::{Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::sections::Section;
use retirecraft_charts::{ChartStyle, Line, Palette, Series, paint_bar};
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

    /// The most paths that first ran short in one tax year, and the year's index: the earliest of equals. `None` when none
    /// did.
    pub fn most(&self) -> Option<(usize, u32)> {
        let (at, year) = self.years.iter().enumerate().max_by_key(|(i, y)| (y.first_short, std::cmp::Reverse(*i)))?;
        (year.first_short > 0).then_some((at, year.first_short))
    }

    /// What the readout of the bars says of year `index`: how many paths first ran short in it, and the ages then.
    pub fn first_short_readout(&self, index: usize) -> String {
        let Some(year) = self.years.get(index) else { return String::new() };
        let when = if year.ages.is_empty() {
            year.label.clone()
        } else {
            trf("{year} ({ages})", &[("year", &year.label), ("ages", &year.ages)])
        };
        trn(u64::from(year.first_short), "{n} path first ran short in {when}.", "{n} paths first ran short in {when}.")
            .replace("{when}", &when)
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

/// Whether the bars and the line are two panels rather than one (TEMPORARY, for comparing screenshots).
fn separate() -> bool {
    std::env::var("RETIRECRAFT_TMP_LAYOUT").is_ok_and(|v| v == "separate")
}

/// The counts' axis text.
fn count_label(v: f64) -> String {
    integer(v.round().max(0.0) as u64)
}

/// Where the fan's plot starts, as room at the rect's left, so a chart under the fan starts its plot there too: a tax
/// year is then above its own.
fn fan_gutter(
    cx: &ContentPainterCx<'_>,
    rect: Rect,
    output: &Output,
    surface: craft::theme::Rgba,
    patterns: bool,
) -> f32 {
    let Some(inputs) = FanInputs::of(output) else { return 0.0 };
    let style = ChartStyle::on_surface(cx.style_cx().tokens, surface).with_patterns(patterns);
    let axis = |v: f64| money(&output.currency, v, Style::Compact);
    inputs.fan().layout(&cx.painter, rect, &style, &axis).plot.left() - rect.left()
}

/// "Paths still paying" and, above it, when the paths first ran short, both under the fan (#664, #665): the chart, its
/// readout for the tax year the fan's slider is on, and "About this chart", closed until the user opens it, which holds
/// what they are and the figures and disclaimer (#660). With no path short there is a sentence and nothing drawn; when
/// the result has no such figures, the reason.
///
/// `selected` is the fan's slider; `as_table` is the fan's "Show as table" toggle, which swaps these charts for their
/// table as well.
pub fn show(
    ui: &mut Ui,
    output: &Output,
    model: &OverviewModel,
    spending: bool,
    running: bool,
    selected: f64,
    as_table: bool,
) {
    let still = model.still_paying.as_ref().filter(|_| spending);
    let charted = still.filter(|s| s.failed() > 0);
    if separate()
        && let Some(still) = charted
    {
        let heading = tr("When paths first ran short");
        Panel::new(heading).show(ui, |ui| {
            let index = clamp(selected, still);
            if as_table {
                table(ui, &counts_table(heading, still), &TableOptions::full_height());
            } else {
                bars(ui, output, still, index, true);
                Text::new(tr("Bars: how many simulated paths first ran short in each tax year. Its scale is its own, and it is marked on the tax year the slider above is on.")).shade(Shade::Muted).show(ui);
            }
            Text::new(still.first_short_readout(index)).show(ui);
        });
    }
    let heading = if charted.is_some() && !separate() { tr("Paths that ran short") } else { tr("Paths still paying") };
    Panel::new(heading).show(ui, |ui| {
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
        about(ui, output, charted.is_some());
    });
}

fn clamp(selected: f64, still: &StillPaying) -> usize {
    (selected.round().max(0.0) as usize).min(still.years.len().saturating_sub(1))
}

/// The bars of how many paths first ran short in each tax year, on the fan's axis.
fn bars(ui: &mut Ui, output: &Output, still: &StillPaying, index: usize, labelled: bool) {
    let heading = tr("Paths that first ran short");
    let labels: Vec<String> = still.years.iter().map(|y| y.label.clone()).collect();
    let (first, last) = (labels.first().cloned().unwrap_or_default(), labels.last().cloned().unwrap_or_default());
    let most = still.most();
    let name = trf(
        "{heading}: bars from tax year {first} to {last}: the most paths first ran short in {year}, {n} of them. {failed} of {paths} ran short in all.",
        &[
            ("heading", heading),
            ("first", &first),
            ("last", &last),
            ("year", &most.and_then(|(i, _)| labels.get(i).cloned()).unwrap_or_default()),
            ("n", &integer(u64::from(most.map_or(0, |(_, n)| n)))),
            ("failed", &integer(u64::from(still.failed()))),
            ("paths", &trn(u64::from(still.paths), "{n} simulated path", "{n} simulated paths")),
        ],
    );
    let top = f64::from(most.map_or(0, |(_, n)| n)).max(5.0);
    let (surface, patterns) = (page_surface(ui), crate::chart::patterns(ui));
    Picture::painter(name, ThumbAspect::new(8, 1), |cx: &ContentPainterCx<'_>, rect| {
        let gutter = fan_gutter(cx, rect, output, surface, patterns);
        let style = ChartStyle::on_surface_in(cx.style_cx().tokens, surface, Palette::Accent).with_patterns(patterns);
        let series = [Series { label: heading, values: &[] }];
        let mut chart = Line::new(&labels, &series).without_legend().value_range(0.0, top).gutter_at_least(gutter);
        if !labelled {
            chart = chart.without_period_labels();
        }
        let layout = chart.paint(&cx.painter, rect, &style, &count_label, Some(index));
        let step = layout.plot.width() / (labels.len().saturating_sub(1).max(1) as f32);
        let width = (step * 0.6).clamp(2.0, style.bar_width);
        for (i, year) in still.years.iter().enumerate().filter(|(_, y)| y.first_short > 0) {
            let x = layout.x(i);
            let bar = Rect::from_min_max(
                pos2(x - width / 2.0, layout.y(f64::from(year.first_short))),
                pos2(x + width / 2.0, layout.y(0.0)),
            );
            paint_bar(&cx.painter, bar, &style, 0);
        }
    })
    .extent(PictureSize::Fill)
    .show(ui);
}

/// The picture or its table, its key and the readout.
fn chart(ui: &mut Ui, output: &Output, heading: &'static str, still: &StillPaying, selected: f64, as_table: bool) {
    let index = clamp(selected, still);
    let together = !separate();
    if as_table {
        table(ui, &counts_table(heading, still), &TableOptions::full_height());
    } else {
        if together {
            bars(ui, output, still, index, false);
        }
        let labels: Vec<String> = still.years.iter().map(|y| y.label.clone()).collect();
        let shares = still.shares();
        let (surface, patterns) = (page_surface(ui), crate::chart::patterns(ui));
        let name = summary(tr("Paths still paying"), still);
        Picture::painter(name, ThumbAspect::new(6, 1), |cx: &ContentPainterCx<'_>, rect| {
            let gutter = fan_gutter(cx, rect, output, surface, patterns);
            let tokens = cx.style_cx().tokens;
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
        // What each mark is, in words, so colour is not the only signal (rule 21).
        if together {
            Text::new(tr(
                "Bars: how many simulated paths first ran short in each tax year, on a scale of their own. Line: the share of simulated paths that had paid spending in every year up to and including each tax year, on a scale of 0 to 100%. Both are marked on the tax year the slider above is on.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        } else {
            Text::new(tr(
                "Line: the share of simulated paths that had paid spending in every year up to and including each tax year. Its scale is its own, 0 to 100%, and it is marked on the tax year the slider above is on.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
    }
    if together {
        Text::new(still.first_short_readout(index)).show(ui);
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

/// "About this chart": what the charts are, and the figures and disclaimer.
fn about(ui: &mut Ui, output: &Output, charted: bool) {
    Section::new(about_title(output)).id_salt("about_paths_still_paying").initially_open(false).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            if charted {
                Text::new(tr(
                    "A simulated path has paid spending in every year so far until the first tax year in which its spending and tax were not paid in full. Each bar is a tax year: its height is how many paths first ran short in it. The line starts at 100% and can only fall, for a path that has run short stays out of it; it ends at the share of paths that last, which the first figure of this screen gives. The fan above shows net worth, which can stay high after the money to pay spending has run out.",
                ))
                .show(ui);
                Text::new(tr("\"Show as table\" gives each tax year's counts in place of the charts.")).show(ui);
            }
            figures_and_disclaimer(ui, &output.figures, &output.disclaimer);
        });
    });
}
