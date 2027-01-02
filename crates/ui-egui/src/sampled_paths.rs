//! Uncertainty's sample of simulated paths (#667): the accounts' balance of each sampled path by tax year, as thin
//! lines. A path that ran short is dashed and marked at the tax year it first did; one path can be focused, by the
//! keyboard's previous and next path or by a click, and is then drawn strong and read in full.
//!
//! The sample is what `monte_carlo` gives with `sample: true` (#662). It is a drawing of some paths, spread evenly by
//! end balance plus those that ran short, and is never read as a likelihood: the share of paths that last is the
//! Overview's figure (R17). Everything is worked out once, when the result lands ([`PathsModel::of`]); a frame only
//! draws.
//!
//! The chart draws the result's own basis (today's money or the money of each year). [`PathsModel::real`] says which;
//! a shared real/nominal switch passes the per-year deflators to [`PathsModel::rescaled`].

use crate::flat;
use crate::format::{basis, integer, money};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::uncertainty::Landed;
use craft::egui::{Pos2, Ui};
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ThumbAspect;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::sections::Section;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{ChartStyle, PathLine, Paths, PlotLayout};
use retirecraft_money::Style;
use retirecraft_ops::project::TaxYear;
use serde::Deserialize;
use std::cell::RefCell;

/// The sample of whole paths `monte_carlo` gives with `sample: true`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SampleOut {
    /// How many paths are in the sample for being spread evenly by end balance.
    pub even: u32,
    /// How many paths that ran short were added.
    pub ran_short: u32,
    /// How the sample was chosen, as one sentence.
    pub rule: String,
    /// The paths, lowest end balance first.
    pub paths: Vec<SamplePathOut>,
}

/// One sampled path.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SamplePathOut {
    /// Its rank among all the paths by end balance, 1 the lowest.
    pub rank: u32,
    /// The tax year it first ran short in; `None` when it lasted.
    #[serde(default)]
    pub ran_short: Option<TaxYear>,
    /// The accounts' balance at the end of each tax year.
    pub accounts: Vec<f64>,
    /// What the path has withdrawn from its accounts by the end of each tax year.
    pub withdrawn_so_far: Vec<f64>,
}

/// One sampled path, as the chart and its readout use it.
#[derive(Clone, Debug, PartialEq)]
pub struct SampledPath {
    /// Its rank among all the paths by end balance, 1 the lowest.
    pub rank: u32,
    /// The accounts' balance at the end of each tax year.
    pub accounts: Vec<f64>,
    /// What the path has withdrawn by the end of each tax year.
    pub withdrawn: Vec<f64>,
    /// The period it first ran short in; `None` when it lasted.
    pub short_at: Option<usize>,
}

/// The sample, ready to draw and read.
#[derive(Clone, Debug, PartialEq)]
pub struct PathsModel {
    /// The tax years' labels, one a period.
    pub labels: Vec<String>,
    /// The sampled paths, lowest end balance first.
    pub paths: Vec<SampledPath>,
    /// How the sample was chosen.
    pub rule: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amounts are in today's money.
    pub real: bool,
    /// All the paths that ran.
    pub total: u32,
    /// The paths that ran short, among all of them.
    pub failed: u32,
}

impl PathsModel {
    /// The model of a run that landed; `None` when the run has no sample: a what-if's, or one asked without it.
    pub fn of(landed: &Landed) -> Option<PathsModel> {
        let mc = landed.monte_carlo.as_ref()?;
        let r = &mc.result;
        let sample = r.sample.as_ref()?;
        let labels: Vec<String> = r.bands.iter().map(|b| b.band.label.clone()).collect();
        let period_of = |year: &TaxYear| r.bands.iter().position(|b| b.band.tax_year == year.tax_year);
        let paths = sample
            .paths
            .iter()
            .map(|p| SampledPath {
                rank: p.rank,
                accounts: p.accounts.clone(),
                withdrawn: p.withdrawn_so_far.clone(),
                short_at: p.ran_short.as_ref().and_then(period_of),
            })
            .collect();
        Some(PathsModel {
            labels,
            paths,
            rule: sample.rule.clone(),
            currency: mc.currency.clone(),
            real: r.real,
            total: r.paths,
            failed: r.paths.saturating_sub(r.succeeded),
        })
    }

    /// The same sample with every amount of period `i` multiplied by `scale[i]` and said to be in today's money or not
    /// as `real` says: for the shared real/nominal switch, which holds the per-year deflators (a real amount times its
    /// year's deflator is nominal). A period with no scale keeps its amount.
    #[must_use]
    pub fn rescaled(&self, real: bool, scale: &[f64]) -> PathsModel {
        let by = |values: &[f64]| -> Vec<f64> {
            values
                .iter()
                .enumerate()
                .map(|(i, v)| v * scale.get(i).copied().filter(|s| *s > 0.0).unwrap_or(1.0))
                .collect()
        };
        let paths = self
            .paths
            .iter()
            .map(|p| SampledPath { accounts: by(&p.accounts), withdrawn: by(&p.withdrawn), ..p.clone() })
            .collect();
        PathsModel { paths, real, ..self.clone() }
    }

    /// The last period's index.
    pub fn last_period(&self) -> usize {
        self.labels.len().saturating_sub(1)
    }

    /// The chart's lines, borrowing the paths' values.
    pub fn lines(&self) -> Vec<PathLine<'_>> {
        self.paths.iter().map(|p| PathLine { values: &p.accounts, short_at: p.short_at }).collect()
    }

    /// How many of the paths drawn ran short.
    pub fn drawn_short(&self) -> usize {
        self.paths.iter().filter(|p| p.short_at.is_some()).count()
    }

    /// How many of the paths drawn hold nothing at the end of `period`: a balance that rounds to zero.
    pub fn at_zero(&self, period: usize) -> usize {
        self.paths.iter().filter(|p| p.accounts.get(period).is_some_and(|v| *v < 0.5)).count()
    }

    fn label(&self, period: usize) -> &str {
        self.labels.get(period).map_or("", String::as_str)
    }

    /// The summary of the sample at `period`, for when no path is focused. Counts of the paths drawn, not a likelihood.
    pub fn summary(&self, period: usize) -> String {
        let drawn = trn(self.paths.len() as u64, "{n} path drawn", "{n} paths drawn");
        let zero = integer(self.at_zero(period) as u64);
        let year = self.label(period);
        if self.failed == 0 {
            return trf(
                "Of the {drawn}, {zero} are at zero in {year}. No simulated path ran short.",
                &[("drawn", &drawn), ("zero", &zero), ("year", year)],
            );
        }
        let failed = trn(u64::from(self.failed), "{n} path that ran short", "{n} paths that ran short");
        trf(
            "Of the {drawn}, {zero} are at zero in {year}; of the {failed}, {short} are drawn.",
            &[
                ("drawn", &drawn),
                ("zero", &zero),
                ("year", year),
                ("failed", &failed),
                ("short", &integer(self.drawn_short() as u64)),
            ],
        )
    }

    /// The readout of path `path` at `period`: its rank, its balance and what it has withdrawn so far, and the tax year
    /// it first ran short in, if it did.
    pub fn readout(&self, path: usize, period: usize) -> String {
        let Some(p) = self.paths.get(path) else { return self.summary(period) };
        let cur = |v: Option<&f64>| money(&self.currency, v.copied().unwrap_or(0.0), Style::NoMinor);
        let short = match p.short_at {
            Some(at) => trf("It first ran short in {year}.", &[("year", self.label(at))]),
            None => tr("It did not run short.").to_owned(),
        };
        trf(
            "Path ranked {rank} of {total} by end balance, counting from the lowest. In {year}: balance {balance}, {withdrawn} withdrawn so far. {short}",
            &[
                ("rank", &integer(u64::from(p.rank))),
                ("total", &integer(u64::from(self.total))),
                ("year", self.label(period)),
                ("balance", &cur(p.accounts.get(period))),
                ("withdrawn", &cur(p.withdrawn.get(period))),
                ("short", &short),
            ],
        )
    }
}

/// Which path is focused and which tax year is read: the screen's own state, which a result that lands resets.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PathsState {
    /// The focused path, as its place in the sample; `None` for no path.
    pub focus: Option<usize>,
    /// The tax year read, as a period's index, in the slider's own number.
    pub year: f64,
}

/// A move of the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// To the next path, the one with the next higher end balance; from none, the first.
    Next,
    /// To the previous path; from none, the last.
    Previous,
    /// To no path.
    Clear,
    /// To path `.0`, read at period `.1`: a click on the chart.
    Pick(usize, usize),
}

/// What a move did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// The focus is on this path now.
    To(usize),
    /// The focus was on the first path and stays: there is no earlier one.
    AtFirst,
    /// The focus was on the last path and stays: there is no later one.
    AtLast,
    /// No path is focused now.
    Cleared,
}

impl PathsState {
    /// The period read, within `model`'s periods.
    pub fn period(&self, model: &PathsModel) -> usize {
        (self.year.round().max(0.0) as usize).min(model.last_period())
    }

    /// Makes `step` over a sample of `count` paths. The focus stops at both ends.
    pub fn apply(&mut self, step: Step, count: usize) -> Moved {
        let last = count.saturating_sub(1);
        let moved = match (step, self.focus) {
            (_, _) if count == 0 => Moved::Cleared,
            (Step::Clear, _) => Moved::Cleared,
            (Step::Next, None) => Moved::To(0),
            (Step::Previous, None) => Moved::To(last),
            (Step::Next, Some(i)) if i >= last => Moved::AtLast,
            (Step::Next, Some(i)) => Moved::To(i + 1),
            (Step::Previous, Some(0)) => Moved::AtFirst,
            (Step::Previous, Some(i)) => Moved::To(i.min(last + 1) - 1),
            (Step::Pick(path, period), _) => {
                self.year = period as f64;
                Moved::To(path.min(last))
            }
        };
        match moved {
            Moved::To(i) => self.focus = Some(i),
            Moved::Cleared => self.focus = None,
            Moved::AtFirst | Moved::AtLast => {}
        }
        moved
    }

    /// What is read now: the focused path's readout, or the year's summary.
    pub fn readout(&self, model: &PathsModel) -> String {
        let period = self.period(model);
        match self.focus {
            Some(path) => model.readout(path, period),
            None => model.summary(period),
        }
    }

    /// What a move says, for the live region: where the focus went, or why it did not.
    pub fn said(&self, moved: Moved, model: &PathsModel) -> String {
        match moved {
            Moved::To(_) | Moved::Cleared => self.readout(model),
            Moved::AtFirst => {
                tr("This is the first path drawn, the one with the lowest end balance. There is no earlier path.")
                    .to_owned()
            }
            Moved::AtLast => {
                tr("This is the last path drawn, the one with the highest end balance. There is no later path.")
                    .to_owned()
            }
        }
    }
}

/// What a screen without a sample says instead of the chart (rule 15).
fn without_sample(ui: &mut Ui, what_if: bool) {
    let text = if what_if {
        tr(
            "Not shown for a what-if result yet: what-if gives the share of paths that last and the spread, but not the simulated paths themselves.",
        )
    } else {
        tr("This result has no sample of simulated paths to draw.")
    };
    Text::new(text).shade(Shade::Muted).show(ui);
}

/// The panel of the sampled paths: the chart, the keys to move between paths, the readout and how the sample was chosen.
pub fn show(ui: &mut Ui, model: Option<&PathsModel>, what_if: bool, state: &mut PathsState) {
    let Some(model) = model else {
        outline::heading(ui, tr("Simulated paths, one by one"));
        without_sample(ui, what_if);
        return;
    };
    let heading =
        trf("Simulated paths, one by one: the accounts' balance by tax year, {basis}", &[("basis", basis(model.real))]);
    Panel::new(heading.clone()).show(ui, |ui| body(ui, &heading, model, state));
}

fn body(ui: &mut Ui, heading: &str, model: &PathsModel, state: &mut PathsState) {
    if model.paths.is_empty() || model.labels.is_empty() {
        Text::new(tr("No simulated path was drawn.")).show(ui);
        return;
    }
    let period = state.period(model);
    let readout = state.readout(model);
    let lines = model.lines();
    let layout: RefCell<Option<PlotLayout>> = RefCell::new(None);
    let currency = model.currency.clone();
    let axis = move |v: f64| money(&currency, v, Style::Compact);
    let patterns = crate::chart::patterns(ui);
    let chart = Paths::new(&model.labels, &lines).focused(state.focus);
    let picture = Picture::painter(
        trf("{heading}: {readout}", &[("heading", heading), ("readout", &readout)]),
        ThumbAspect::new(3, 1),
        |cx: &ContentPainterCx<'_>, rect| {
            let style = ChartStyle::from_tokens(cx.style_cx().tokens).with_patterns(patterns);
            *layout.borrow_mut() = Some(chart.paint(&cx.painter, rect, &style, &axis, Some(period)));
        },
    )
    .extent(PictureSize::Fill)
    .show(ui);
    // A click on the chart focuses the path nearest it, at the tax year under it.
    let ctx = ui.ctx().clone();
    let clicked = pass::real(&ctx)
        .then(|| ui.input(|i| i.pointer.primary_clicked().then(|| i.pointer.interact_pos())).flatten())
        .flatten()
        .filter(|at: &Pos2| picture.rect.contains(*at));
    let picked = clicked.and_then(|at| {
        let layout = layout.borrow();
        let layout = layout.as_ref().filter(|l| l.plot.contains(at))?;
        chart.nearest(layout, at)
    });

    Text::new(tr(
        "Each line is one simulated path. Dashed lines with a square are paths that ran short, the square at the tax year they first did; the path in focus is the heavy line.",
    ))
    .shade(Shade::Muted)
    .show(ui);

    let mut step = picked.map(|(path, period)| Step::Pick(path, period));
    Row::new().wrap(true).gap(Gap::Tight).show(ui, |ui, _| {
        let buttons = [
            (
                Step::Previous,
                tr("Previous path"),
                tr("Focuses the path with the next lower end balance among those drawn."),
            ),
            (Step::Next, tr("Next path"), tr("Focuses the path with the next higher end balance among those drawn.")),
        ];
        for (which, label, description) in buttons {
            if flat::button(label).description(description).show(ui).clicks > 0 {
                step = Some(which);
            }
        }
        let none = flat::button(tr("Show no path in focus"))
            .description(tr("Draws every path alike and reads the sample as a whole."))
            .enabled(state.focus.is_some());
        if none.show(ui).clicks > 0 {
            step = Some(Step::Clear);
        }
    });
    if let Some(step) = step {
        let moved = state.apply(step, model.paths.len());
        let said = state.said(moved, model);
        pass::announce(ui.ctx(), || [said]);
    }

    let readout = state.readout(model);
    let top = model.last_period() as f64;
    Field::new(tr("Tax year read on the paths")).show(ui, |ui, _| {
        Slider::new(Bind::bound(&mut state.year), 0.0..=top).step(1.0).value_text(readout.clone()).show(ui);
    });
    Text::new(readout).show(ui);
    Text::new(tr_text(&model.rule)).shade(Shade::Muted).show(ui);
    about(ui, model);
}

/// What the chart shows and how it was drawn, in a fold that opens only when the user opens it and starts closed.
fn about(ui: &mut Ui, model: &PathsModel) {
    Section::new(tr("About the simulated paths")).id_salt("about_paths").initially_open(false).show(ui, |ui, _| {
        Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
            Text::new(tr(
                "Each line is the balance of the accounts, summed, at the end of each tax year on one simulated path. Net worth without property and debts is what it adds up to.",
            ))
            .show(ui);
            Text::new(trf(
                "The paths are a sample, not all of them: {rule} The lines show how different paths can go, not how likely each is. The share of paths that last is on the Overview.",
                &[("rule", &tr_text(&model.rule))],
            ))
            .show(ui);
            Text::new(tr(
                "A path ran short in the first tax year in which its spending and tax were not paid in full. A path can run short while a locked account still holds money, so a dashed line need not reach zero.",
            ))
            .show(ui);
            Text::new(tr(
                "Withdrawals are the gross amounts taken from the accounts, including required withdrawals that are reinvested and one-time outflows, added up from the start of the plan.",
            ))
            .show(ui);
        });
    });
}
