//! Overview's fan of spendable money (#666, epic #669): the accounts' balance across the simulated paths, without the
//! home or debts, so a path that runs out of money reaches 0 and the lower bands show it. The bands are the middle 50%,
//! 80% and 96% of paths (the 25th to 75th, 10th to 90th and 2nd to 98th percentiles) with their median, and a readout
//! of the 2nd, 10th, median, 90th and 98th percentile of the tax year the slider is on, and how many paths are at zero.
//!
//! The figures are `monte_carlo`'s own (`bands[].accounts`, `at_zero` and `deflator_end`), so the CLI and MCP hold the
//! same numbers. [`Spendable`] is the model, plain Rust; [`FanControls`] is the view's own state, the choice of fan and
//! of basis; [`show_chart`] draws. The fan of net worth stays behind the choice of fan, as the Orchestrator ruled, and the
//! real and nominal switch is the shared [`BasisSwitch`]: it scales each year's figures by that year's `deflator_end`,
//! with no run. It states figures and no verdict (R17).

use crate::basis_switch::{BasisSwitch, scale};
use crate::chart::{TableData, TableOptions, table};
use crate::format::{basis, integer, money};
use crate::i18n::{tr, trf, trn};
use crate::overview::{FanInputs, OverviewModel, page_surface};
use crate::uncertainty::{AccountBandsOut, MonteCarloResultOut};
use craft::egui::Ui;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::layout_components::Row;
use craft::ui::list::ThumbAspect;
use craft::ui::pickers::Select;
use craft::ui::primitives::ContentPainterCx;
use retirecraft_charts::{Band, ChartStyle, FanColours, Palette};
use retirecraft_money::Style;
use retirecraft_ops::project::Output;

/// What the Overview's fan shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FanView {
    /// The accounts' balance: spendable money, without the home or debts.
    #[default]
    Spendable,
    /// Net worth: accounts, property and debts, with the plan's single path.
    NetWorth,
}

/// One tax year of the accounts' balance across the paths, in the basis the run held.
#[derive(Clone, Debug, PartialEq)]
pub struct YearSpendable {
    /// The tax year's label.
    pub label: String,
    /// The percentiles, in the run's money.
    pub accounts: AccountBandsOut,
    /// How many paths have less than half a currency unit in accounts at the year's end.
    pub at_zero: u32,
    /// The prices at the year's end relative to the plan's start: a real figure times this is nominal.
    pub deflator_end: f64,
}

/// The accounts' balance across the simulated paths, year by year.
#[derive(Clone, Debug, PartialEq)]
pub struct Spendable {
    /// The paths that ran.
    pub paths: u32,
    /// Whether the run's figures are in today's money: the basis the plan was in.
    pub run_real: bool,
    /// One entry a tax year, in order.
    pub years: Vec<YearSpendable>,
}

/// One tax year's figures in the basis asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    /// The 2nd percentile.
    pub p2: f64,
    /// The 10th percentile.
    pub p10: f64,
    /// The 25th percentile.
    pub p25: f64,
    /// The median.
    pub p50: f64,
    /// The 75th percentile.
    pub p75: f64,
    /// The 90th percentile.
    pub p90: f64,
    /// The 98th percentile.
    pub p98: f64,
    /// How many paths are at zero.
    pub at_zero: u32,
}

impl Spendable {
    /// The accounts' balance of `result`'s bands. `None` when there are none, or a year's figures are not numbers or its
    /// deflator is not positive: nothing is then drawn that the run did not say.
    pub fn of(result: &MonteCarloResultOut) -> Option<Spendable> {
        let years: Vec<YearSpendable> = result
            .bands
            .iter()
            .map(|b| YearSpendable {
                label: b.band.label.clone(),
                accounts: b.accounts,
                at_zero: b.at_zero,
                deflator_end: b.deflator_end,
            })
            .collect();
        let sound = |y: &YearSpendable| {
            let a = &y.accounts;
            y.deflator_end.is_finite()
                && y.deflator_end > 0.0
                && [a.p2, a.p10, a.p25, a.p50, a.p75, a.p90, a.p98].iter().all(|v| v.is_finite())
        };
        (!years.is_empty() && years.iter().all(sound) && result.paths > 0).then_some(Spendable {
            paths: result.paths,
            run_real: result.real,
            years,
        })
    }

    /// Whether these are the tax years of `output`, one for one.
    pub fn is_of(&self, output: &Output) -> bool {
        self.years.len() == output.periods.len()
            && self.years.iter().zip(&output.periods).all(|(y, p)| y.label == p.label)
    }

    /// Year `index`'s figures in today's money (`real`) or the money of each year.
    pub fn figures(&self, index: usize, real: bool) -> Option<Figures> {
        let year = self.years.get(index)?;
        let k = scale(self.run_real, real, year.deflator_end);
        let a = &year.accounts;
        Some(Figures {
            p2: a.p2 * k,
            p10: a.p10 * k,
            p25: a.p25 * k,
            p50: a.p50 * k,
            p75: a.p75 * k,
            p90: a.p90 * k,
            p98: a.p98 * k,
            at_zero: year.at_zero,
        })
    }

    /// Every year's figures in the basis asked for.
    pub fn all(&self, real: bool) -> Vec<Figures> {
        (0..self.years.len()).filter_map(|i| self.figures(i, real)).collect()
    }

    /// The fan's bands, the outer first (the 2nd to 98th percentile, the 10th to 90th, the 25th to 75th), and the median.
    pub fn bands(&self, real: bool) -> (Vec<Band>, Vec<f64>) {
        let all = self.all(real);
        let band = |low: fn(&Figures) -> f64, high: fn(&Figures) -> f64| Band {
            low: all.iter().map(low).collect(),
            high: all.iter().map(high).collect(),
        };
        let bands = vec![band(|f| f.p2, |f| f.p98), band(|f| f.p10, |f| f.p90), band(|f| f.p25, |f| f.p75)];
        (bands, all.iter().map(|f| f.p50).collect())
    }
}

impl FanInputs {
    /// The fan of `spendable` in today's money (`real`) or the money of each year: its bands and median, and no single
    /// path.
    pub(crate) fn of_spendable(spendable: &Spendable, real: bool) -> FanInputs {
        let (bands, median) = spendable.bands(real);
        FanInputs::new(spendable.years.iter().map(|y| y.label.clone()).collect(), None, bands, median)
    }
}

/// The view's own state of the Overview's fan: which fan, and which basis. Not the household's, so a choice changes
/// nothing saved.
#[derive(Clone, Debug, Default)]
pub struct FanControls {
    /// The fan the user chose; spendable money until they choose net worth.
    pub view: FanView,
    /// The basis of the spendable fan's amounts, the plan's own until a pick. It is shared with the other Results tabs.
    pub basis: BasisSwitch,
    /// The choice of fan was just changed, and the chart under it with it: the switch takes the focus back on the next
    /// frame, for the panel's title, which its id comes from, is now another.
    pub refocus: bool,
}

impl FanControls {
    /// The fan in force: the user's choice, or net worth where spendable money is not available.
    pub fn view_in_force(&self, model: &OverviewModel) -> FanView {
        if model.spendable.is_some() { self.view } else { FanView::NetWorth }
    }

    /// What the fan in force is drawn from, for it and for the charts under it that share its axis.
    pub fn inputs(&self, output: &Output, model: &OverviewModel) -> Option<FanInputs> {
        match (self.view_in_force(model), model.spendable.as_ref()) {
            (FanView::Spendable, Some(s)) => Some(FanInputs::of_spendable(s, self.basis.real(output.real))),
            _ => FanInputs::of(output),
        }
    }
}

/// The fan's heading while it shows spendable money.
pub fn heading() -> &'static str {
    tr("Spendable money: accounts, without your home or debts")
}

/// The choice of fan, its label beside it in a row of its own, and a pick said in the live region. Returns the pick.
///
/// A pick changes the panel's title, and with it the id of the switch, so `refocus` is set and the switch asks for the
/// focus in the next real frame, where it is drawn again.
pub fn view_switch(ui: &mut Ui, now: FanView, refocus: &mut bool) -> FanView {
    let entries = [
        Entry::new(FanView::Spendable, tr("Spendable money").to_owned()),
        Entry::new(FanView::NetWorth, tr("Net worth").to_owned()),
    ];
    let mut picked = now;
    let mut id = None;
    Row::new().gap(Gap::Item).show(ui, |ui, _| {
        Text::new(tr("Chart shows:")).show(ui);
        let select = Select::new(tr("Chart shows").to_owned(), Bind::bound(&mut picked), &entries)
            .description(tr(
                "Spendable money is the accounts' balance alone. Net worth also counts property and debts, and has the plan's single path.",
            ))
            .show(ui);
        id = Some(select.response);
    });
    if let Some(response) = id
        && crate::pass::take_flag(ui.ctx(), refocus)
    {
        response.request_focus();
    }
    if picked != now {
        *refocus = true;
        let said = match picked {
            FanView::Spendable => tr("Showing spendable money."),
            FanView::NetWorth => tr("Showing net worth."),
        };
        crate::pass::announce(ui.ctx(), || [said]);
    }
    picked
}

/// "{zero} of {n} paths are at zero", the count of paths with no money left in accounts at a tax year's end, agreeing
/// in number with the paths.
fn zero_text(at_zero: u32, paths: u32) -> String {
    let said = trn(u64::from(paths), "{zero} of {n} path is at zero.", "{zero} of {n} paths are at zero.");
    craft::i18n::fmt(&said, &[("zero", &integer(u64::from(at_zero)))])
}

/// What a screen reader hears for one tax year, and what the year slider says: the percentiles of the accounts' balance
/// and how many paths are at zero.
pub fn point_text(output: &Output, spendable: &Spendable, real: bool, index: usize) -> String {
    let (Some(period), Some(f)) = (output.periods.get(index), spendable.figures(index, real)) else {
        return String::new();
    };
    let cur = |v: f64| money(&output.currency, v, Style::NoMinor);
    let ages: Vec<String> = period.ages.iter().map(u16::to_string).collect();
    trf(
        "Tax year {year}, age {age}. Spendable money {basis}, across the simulated paths: {p2} at the 2nd percentile, {p10} at the 10th, {p50} at the median, {p90} at the 90th, {p98} at the 98th. {zero}",
        &[
            ("year", &period.label),
            ("age", &ages.join(", ")),
            ("basis", basis(real)),
            ("p2", &cur(f.p2)),
            ("p10", &cur(f.p10)),
            ("p50", &cur(f.p50)),
            ("p90", &cur(f.p90)),
            ("p98", &cur(f.p98)),
            ("zero", &zero_text(f.at_zero, spendable.paths)),
        ],
    )
}

/// The chart's name: its visible heading, then what it shows in words (rule 21).
fn summary(output: &Output, spendable: &Spendable, real: bool) -> String {
    let (first, last) = (spendable.years.first(), spendable.years.last());
    let end = spendable.years.len().checked_sub(1).and_then(|i| spendable.figures(i, real));
    let cur = |v: Option<f64>| v.map(|v| money(&output.currency, v, Style::NoMinor)).unwrap_or_default();
    let text = trf(
        "Chart from tax year {first} to {last}, {basis}: bands for the middle 96%, 80% and 50% of simulated paths, and their median. In tax year {last}, the 2nd percentile is {p2}, the 10th {p10}, the median {p50}, the 90th {p90} and the 98th {p98}. {zero}",
        &[
            ("first", first.map_or("", |y| y.label.as_str())),
            ("last", last.map_or("", |y| y.label.as_str())),
            ("basis", basis(real)),
            ("p2", &cur(end.map(|f| f.p2))),
            ("p10", &cur(end.map(|f| f.p10))),
            ("p50", &cur(end.map(|f| f.p50))),
            ("p90", &cur(end.map(|f| f.p90))),
            ("p98", &cur(end.map(|f| f.p98))),
            ("zero", &end.map(|f| zero_text(f.at_zero, spendable.paths)).unwrap_or_default()),
        ],
    );
    trf("{heading}: {summary}", &[("heading", heading()), ("summary", &text)])
}

/// The figures as a table: a row for each tax year.
fn figures_table(output: &Output, spendable: &Spendable, real: bool) -> TableData {
    let cur = |v: f64| money(&output.currency, v, Style::NoMinor);
    let headers = [
        tr("Tax year"),
        tr("Ages"),
        tr("2nd percentile"),
        tr("10th percentile"),
        tr("25th percentile"),
        tr("Median"),
        tr("75th percentile"),
        tr("90th percentile"),
        tr("98th percentile"),
        tr("Paths at zero"),
    ]
    .map(str::to_owned)
    .to_vec();
    let rows = spendable
        .years
        .iter()
        .enumerate()
        .filter_map(|(i, year)| {
            let f = spendable.figures(i, real)?;
            let ages = output.periods.get(i).map(|p| ages_of_period(output, p)).unwrap_or_default();
            Some(vec![
                year.label.clone(),
                ages,
                cur(f.p2),
                cur(f.p10),
                cur(f.p25),
                cur(f.p50),
                cur(f.p75),
                cur(f.p90),
                cur(f.p98),
                integer(u64::from(f.at_zero)),
            ])
        })
        .collect();
    TableData {
        label: trf("{heading}, {basis}, as a table", &[("heading", heading()), ("basis", basis(real))]),
        headers,
        rows,
    }
}

fn ages_of_period(output: &Output, period: &retirecraft_ops::project::PeriodOut) -> String {
    output
        .people
        .iter()
        .zip(&period.ages)
        .map(|(p, age)| trf("{person} {age}", &[("person", &p.name), ("age", &age.to_string())]))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The picture or its table, and what each mark is in words.
pub fn show_chart(
    ui: &mut Ui,
    output: &Output,
    spendable: &Spendable,
    inputs: &FanInputs,
    real: bool,
    index: usize,
    as_table: bool,
) {
    if as_table {
        table(ui, &figures_table(output, spendable, real), &TableOptions::full_height());
        return;
    }
    let fan = inputs.fan();
    let currency = output.currency.clone();
    let axis = move |v: f64| money(&currency, v, Style::Compact);
    let (surface, patterns) = (page_surface(ui), crate::chart::patterns(ui));
    Picture::painter(summary(output, spendable, real), ThumbAspect::new(3, 1), |cx: &ContentPainterCx<'_>, rect| {
        let tokens = cx.style_cx().tokens;
        let style = ChartStyle::on_surface(tokens, surface).with_patterns(patterns);
        let colours = FanColours::on_surface_with_bands(tokens, surface, Palette::Accent, 3);
        fan.paint(&cx.painter, rect, &style, &colours, &axis, Some(index));
    })
    .extent(PictureSize::Fill)
    .show(ui);
    // What each mark is, in words, so colour is not the only signal (rule 21).
    Text::new(tr(
        "Shaded bands, from the outside in: the middle 96%, 80% and 50% of simulated paths. Solid line: their median. A path with nothing left in accounts is at 0.",
    ))
    .shade(Shade::Muted)
    .show(ui);
}
