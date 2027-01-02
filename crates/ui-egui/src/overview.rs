//! The Overview screen (docs/07 §11.2): the share of simulated paths that last, as a gauge; the net-worth fan with its
//! readout, keyboard steps and "show as table"; key ages and dates; the top warnings; the assumptions used; and the
//! not-advice line (R17, R18).
//!
//! [`OverviewModel`] is the view model, plain Rust built from a `project` (or `what_if`) result and the facts quick
//! read-only operations give ([`Facts`]). The functions below it draw it. The run itself, the form and the commit path
//! are [`crate::projection::ProjectionScreen`]'s, which shows this screen.
//!
//! Everything here describes outcomes in numbers. Nothing ranks, recommends or says what to do (R17, §15.1).

use crate::chart::{TableData, TableOptions, table, table_toggle};
use crate::flat;
use crate::format::{LabelOut, basis, decimal, integer, label_text, money, month_text, percent, rate};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::screens::data::{
    Allocation, Assumptions, Birth, Correlation, DeterministicRate, HouseholdData, HouseholdResult, PersonRow, Shape,
    Source, TargetData, TargetsResult,
};
use crate::sentences::{self, Context, Raised, Said, said};
use crate::shell::results::{Month, OpWarning, read};
use crate::spendable::{self, FanControls, FanView, Spendable};
use crate::still_paying::StillPaying;
use crate::tile::{KeyFigure, key_figures};
use crate::uncertainty::{DiagnosticsOut, ages_of};
use craft::egui::Ui;
use craft::theme::Rgba;
use craft::ui::contract::{Bind, Gap, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ThumbAspect;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::runtime::env::Env;
use craft::ui::sections::Section;
use craft::ui::style::StyleCx;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{Band, ChartStyle, Fan, FanColours, FanReadout, Palette};
use retirecraft_money::Style;
use retirecraft_ops::pack_lists::LIST_TARGETS;
use retirecraft_ops::project::{Method, Output, PeriodOut};
use retirecraft_ops::warning::WarningTextOut;
use retirecraft_ops::{OpError, Session, households, queries};
use serde::Deserialize;
use serde_json::{Value, json};

/// How many warnings the Overview lists; the panel has the rest.
pub const TOP_WARNINGS: usize = 5;

// ---------------------------------------------------------------------------------------------------------------
// The typed results of the quick operations the screen reads (C2). `get_household`'s are the screens' own, in
// `screens::data`.
// ---------------------------------------------------------------------------------------------------------------

/// What a timeline entry marks, of the kinds the Overview lists: each the id of what it concerns. An entry of another
/// kind (an event, a move, a milestone, which `list_milestones` gives with its label) has none of them.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ItemOut {
    /// A person retires.
    #[serde(rename = "Retirement")]
    pub retirement: Option<String>,
    /// A person reaches the life expectancy the scenario sets.
    #[serde(rename = "Death")]
    pub death: Option<String>,
    /// An entitlement starts paying.
    #[serde(rename = "EntitlementStart")]
    pub entitlement_start: Option<String>,
    /// A debt is cleared.
    #[serde(rename = "DebtCleared")]
    pub debt_cleared: Option<String>,
}

/// One dated entry of `list_timeline`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EntryOut {
    /// The month.
    pub when: Month,
    /// What it marks. An entry of a kind with no data (none so far) reads as none of the kinds listed.
    #[serde(default, deserialize_with = "item")]
    pub item: ItemOut,
}

/// An entry's item: an object of one kind, read for the kinds the Overview lists; anything else is none of them.
fn item<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<ItemOut, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// `list_timeline`.
#[derive(Clone, Debug, Deserialize)]
pub struct TimelineOut {
    /// Every entry, in date order.
    pub entries: Vec<EntryOut>,
}

/// One milestone of `list_milestones`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MilestoneOut {
    /// The person.
    pub who: String,
    /// The pack's code.
    pub code: String,
    /// The month.
    pub when: Month,
    /// The pack's label.
    pub label: LabelOut,
}

/// `list_milestones`.
#[derive(Clone, Debug, Deserialize)]
pub struct MilestonesOut {
    /// The pack's milestones for each person.
    pub milestones: Vec<MilestoneOut>,
}

/// What the Overview reads besides the run: the household's people, accounts and assumptions, the scenario's timeline
/// and the pack's milestones. Each is a quick read-only operation, run on the window's thread (C3).
#[derive(Clone, Debug)]
pub struct Facts {
    /// The household as saved in the session.
    pub household: HouseholdData,
    /// The scenario's dated entries; empty when the timeline could not be read.
    pub timeline: Vec<EntryOut>,
    /// The pack's milestones; empty when they could not be read.
    pub milestones: Vec<MilestoneOut>,
    /// The pack's targets, for the warnings' sentences that name one; empty when they could not be read.
    pub targets: Vec<TargetData>,
    /// The texts of the warnings of the core and the household's pack; empty when they could not be read, and each
    /// warning is then said in its English message.
    pub texts: Vec<WarningTextOut>,
    /// The scenario the facts are of.
    pub scenario: String,
    /// Why the timeline or the milestones could not be read, each an error in words; empty when both were.
    pub unread: Vec<String>,
}

impl Facts {
    /// Reads the facts of `scenario` of `household` through the operations.
    ///
    /// # Errors
    /// The household can't be read, or its result is not the shape the screen reads (C2). A timeline or milestones
    /// that can't be read leave theirs empty, with the reason in [`Facts::unread`].
    pub fn read(session: &Session, household: &str, scenario: &str) -> Result<Facts, OpError> {
        let got: HouseholdResult =
            read(retirecraft_ops::call(session, households::GET_HOUSEHOLD, json!({ "household": household }))?)?;
        let of = json!({ "household": household, "scenario": scenario });
        let mut unread = Vec::new();
        let timeline = retirecraft_ops::call(session, queries::LIST_TIMELINE, of.clone())
            .and_then(read::<TimelineOut>)
            .map(|t| t.entries)
            .unwrap_or_else(|e| {
                unread.push(trf("The timeline could not be read: {error}", &[("error", &e.to_string())]));
                Vec::new()
            });
        // A warning whose sentence names a target is said without it when they cannot be read, as in the panel.
        let targets = retirecraft_ops::call(session, LIST_TARGETS, of.clone())
            .and_then(read::<TargetsResult>)
            .map(|t| t.targets)
            .unwrap_or_default();
        let milestones = retirecraft_ops::call(session, queries::LIST_MILESTONES, of)
            .and_then(read::<MilestonesOut>)
            .map(|m| m.milestones)
            .unwrap_or_else(|e| {
                unread.push(trf("The pack's milestones could not be read: {error}", &[("error", &e.to_string())]));
                Vec::new()
            });
        let texts = sentences::read_texts(session, &got.household.jurisdiction.pack);
        Ok(Facts {
            household: got.household,
            timeline,
            milestones,
            targets,
            texts,
            scenario: scenario.to_owned(),
            unread,
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The view model.
// ---------------------------------------------------------------------------------------------------------------

/// The gauge: the share of simulated paths that last to the end of the plan (§7.7).
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    /// The share of paths in which every tax year's spending and tax were paid in full, from 0 to 1.
    pub success_rate: f64,
    /// The paths that ran.
    pub paths: u32,
    /// The seed they were drawn from.
    pub seed: u64,
    /// Of the paths that lasted, the share with a spending cut.
    pub cut_share: Option<f64>,
    /// Whether the scenario has a spending rule that can cut spending.
    pub spending_rule: bool,
}

/// The median of the simulated paths' net worth at the plan's end: the figure of a key-figure tile.
#[derive(Clone, Debug, PartialEq)]
pub struct MedianEnd {
    /// The median, in the result's money.
    pub amount: f64,
    /// The label of the plan's last tax year.
    pub tax_year: String,
    /// The currency's ISO 4217 code.
    pub currency: String,
    /// Whether the amount is in today's money.
    pub real: bool,
}

/// One key age or date.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyDate {
    /// The month.
    pub month: Month,
    /// What happens, in words.
    pub text: String,
    /// Each person's age then, as "name age", in household order.
    pub ages: String,
}

/// What the Overview shows, built from a result (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct OverviewModel {
    /// The share of paths that last; `None` until Monte Carlo has landed.
    pub gauge: Option<Gauge>,
    /// The median net worth at the plan's end, across the simulated paths; `None` until Monte Carlo has landed.
    pub median_end: Option<MedianEnd>,
    /// When the median of the paths that ran short first did so, as "age 79" or each person's age; `None` when no path
    /// ran short or `monte_carlo`'s diagnostics are not part of this result (a what-if, an edited draft, a run not landed).
    pub median_short_at: Option<String>,
    /// The share of paths that have paid spending in every year so far, year by year (#664); `None` under the same
    /// conditions as [`OverviewModel::median_short_at`], and when the run's counts are not those of the plan's tax years.
    pub still_paying: Option<StillPaying>,
    /// The accounts' balance across the simulated paths, which the fan of spendable money draws (#666); `None` until
    /// [`OverviewModel::with_spendable`] gives it, and for a what-if, whose run has none.
    pub spendable: Option<Spendable>,
    /// Whether the result is a what-if's: a copy of the household with the held edits.
    pub what_if: bool,
    /// Key ages and dates, in date order.
    pub key_dates: Vec<KeyDate>,
    /// Whether the dates from the timeline and the pack's milestones are left out, for they are of the household as
    /// saved and the result is not.
    pub timeline_left_out: bool,
    /// The run's warnings by code, the most pressing first, at most [`TOP_WARNINGS`]: each code's first warning in
    /// words, with when it first arose, how many times and its code in the details.
    pub warnings: Vec<Said>,
    /// How many warnings the run raised in all.
    pub warning_total: usize,
    /// The assumptions used, each a name and its value.
    pub assumptions: Vec<(String, String)>,
    /// Whether the card's lines below the simulated paths are the household's as saved while the result is a what-if.
    pub assumptions_as_saved: bool,
    /// What could not be read for the screen, each an error in words: the household, the timeline or the milestones.
    pub unread: Vec<String>,
}

/// A month from `YYYY-MM`.
pub(crate) fn month_of(text: &str) -> Option<Month> {
    let (year, month) = text.split_once('-')?;
    Some(Month { year: year.parse().ok()?, month: month.get(..2).unwrap_or(month).parse().ok()? })
}

/// A person's age in whole years in `month`: an age is reached in the month of the birthday, as the engine counts it.
fn age_in(birth: Birth, month: Month) -> i32 {
    month.year - birth.year - i32::from(month.month < birth.month)
}

/// Each person's age in `month`, as "name age", for everyone born by then and not past the life expectancy the
/// scenario sets (`ends`, each person's id and the month of the timeline's entry for it).
fn ages_at(people: &[PersonRow], ends: &[(&str, Month)], month: Month) -> String {
    let ages: Vec<String> = people
        .iter()
        .filter(|p| !ends.iter().any(|(id, end)| *id == p.id && *end < month))
        .map(|p| (p, age_in(p.birth, month)))
        .filter(|(_, age)| *age >= 0)
        .map(|(p, age)| trf("{person} {age}", &[("person", &p.name), ("age", &age.to_string())]))
        .collect();
    ages.join(", ")
}

/// Each person's age at a period's start, as "name age", from the result alone.
fn period_ages(output: &Output, period: &PeriodOut) -> String {
    let ages: Vec<String> = output
        .people
        .iter()
        .zip(&period.ages)
        .map(|(p, age)| trf("{person} {age}", &[("person", &p.name), ("age", &age.to_string())]))
        .collect();
    ages.join(", ")
}

/// When the median of the paths that ran short first did so: the age, at the start of the tax year, of the path in the
/// middle of those that ran short, ordered by when they did. With an even number of them, the earlier of the two in the
/// middle. A household of one is given "age 79"; of more, each person's age ([`ages_of`]). `None` when no path ran short.
fn median_first_short(output: &Output, diagnostics: &DiagnosticsOut) -> Option<String> {
    let failed: u64 = diagnostics.depletion_by_tax_year.iter().map(|bin| u64::from(bin.paths)).sum();
    if failed == 0 {
        return None;
    }
    // The middle path's place among them, counted from 1.
    let middle = failed.div_ceil(2);
    let mut seen = 0_u64;
    let bin = diagnostics.depletion_by_tax_year.iter().find(|bin| {
        seen += u64::from(bin.paths);
        seen >= middle
    })?;
    if output.people.len() > 1 {
        let ages = ages_of(output, bin.tax_year);
        return (!ages.is_empty()).then(|| trf("ages {ages}", &[("ages", &ages)]));
    }
    let period = output.periods.iter().find(|p| p.tax_year == bin.tax_year)?;
    period.ages.first().map(|age| trf("age {age}", &[("age", &age.to_string())]))
}

impl OverviewModel {
    /// This model with the accounts' balance of the run, for the fan of spendable money (#666). It is left out when it is
    /// not of `output`'s tax years, so nothing is drawn that the run did not say.
    #[must_use]
    pub fn with_spendable(mut self, output: &Output, spendable: Option<Spendable>) -> OverviewModel {
        self.spendable = spendable.filter(|s| !self.what_if && s.is_of(output));
        self
    }

    /// The Overview of `output`. `facts` add the timeline's dates and the assumptions, or say why they could not be
    /// read; `edited` says the result is not of the household as saved (a what-if, or a draft), so the timeline's
    /// dates, which are, are left out.
    pub fn of(output: &Output, facts: Option<&Result<Facts, String>>, edited: bool) -> OverviewModel {
        OverviewModel::with_diagnostics(output, facts, edited, None)
    }

    /// [`OverviewModel::of`], with `monte_carlo`'s diagnostics of the same run, which say when the paths that ran short
    /// first did. They are left out for a result that is not of the household as saved, whose run has none.
    pub fn with_diagnostics(
        output: &Output,
        facts: Option<&Result<Facts, String>>,
        edited: bool,
        diagnostics: Option<&DiagnosticsOut>,
    ) -> OverviewModel {
        let (facts, unread) = match facts {
            Some(Ok(facts)) => (Some(facts), facts.unread.clone()),
            Some(Err(error)) => {
                (None, vec![trf("The household's details could not be read: {error}", &[("error", error)])])
            }
            None => (None, Vec::new()),
        };
        let gauge = match (&output.method, &output.monte_carlo) {
            (Method::MonteCarlo, Some(mc)) => Some(Gauge {
                success_rate: mc.success_rate.clamp(0.0, 1.0),
                paths: mc.paths,
                seed: mc.seed,
                cut_share: mc.cut_share,
                spending_rule: mc.spending_rule,
            }),
            _ => None,
        };
        let median_end = match (&output.method, &output.monte_carlo) {
            (Method::MonteCarlo, Some(mc)) => mc.bands.last().map(|band| MedianEnd {
                amount: band.p50,
                tax_year: band.label.clone(),
                currency: output.currency.clone(),
                real: output.real,
            }),
            _ => None,
        };
        let median_short_at = diagnostics.and_then(|d| median_first_short(output, d));
        let still_paying = match (&gauge, diagnostics) {
            (Some(gauge), Some(d)) => StillPaying::of(output, d, gauge.paths),
            _ => None,
        };
        let mut context = Context::of_output(output);
        if let Some(facts) = facts {
            context.add_names(&facts.household);
            context.add_targets(&facts.targets);
            context.add_texts(facts.texts.clone());
        }
        let (warnings, warning_total) = top_warnings(output, &context);
        let facts = facts.filter(|f| f.scenario == output.scenario.id);
        OverviewModel {
            gauge,
            median_end,
            median_short_at,
            still_paying,
            spendable: None,
            what_if: edited,
            key_dates: key_dates(output, facts, edited),
            timeline_left_out: edited || facts.is_none(),
            warnings,
            warning_total,
            assumptions: assumptions(output, facts),
            assumptions_as_saved: edited && facts.is_some(),
            unread,
        }
    }
}

/// The run's warnings by code: `depleted` first, then the rest in the order they arose. Each is said as its first
/// warning is, its names and amounts from `context`.
fn top_warnings(output: &Output, context: &Context) -> (Vec<Said>, usize) {
    // Each code's first warning and how many times the run raised the code.
    let mut by_code: Vec<(&OpWarning, usize)> = Vec::new();
    for warning in &output.warnings {
        match by_code.iter_mut().find(|(first, _)| first.code == warning.code) {
            Some((_, count)) => *count += 1,
            None => by_code.push((warning, 1)),
        }
    }
    by_code.sort_by_key(|(first, _)| first.code != "depleted");
    by_code.truncate(TOP_WARNINGS);
    let top = by_code.into_iter().map(|(first, count)| top_warning(first, count, context)).collect();
    (top, output.warnings.len())
}

/// A code's line on the Overview: its first warning's sentence, with when it first arose and how many times in the
/// details.
fn top_warning(first: &OpWarning, count: usize, context: &Context) -> Said {
    let mut concerns = Vec::new();
    match first.tax_year.as_ref().map(|y| &y.label) {
        Some(year) if first.code == "depleted" => {
            concerns.push(trf("on the single path, from tax year {year}", &[("year", year)]));
        }
        Some(year) => concerns.push(trf("from tax year {year}", &[("year", year)])),
        None => {}
    }
    concerns.push(trn(u64::try_from(count).unwrap_or(u64::MAX), "{n} time", "{n} times"));
    let data = first.data.clone().unwrap_or(Value::Null);
    let raised = Raised { code: &first.code, data: &data, account: first.account.as_deref(), context };
    said(&raised, Some(&first.message), concerns)
}

/// The key ages and dates, in date order: the first shortfall on the single path, and, for a result of the household
/// as saved, each retirement, entitlement start, debt paid off, life expectancy and pack milestone.
fn key_dates(output: &Output, facts: Option<&Facts>, edited: bool) -> Vec<KeyDate> {
    let mut dates: Vec<KeyDate> = Vec::new();
    let of_period = |label: &str| output.periods.iter().find(|p| p.label == label);
    if let Some(year) = &output.summary.first_shortfall
        && let Some(period) = of_period(&year.label)
        && let Some(month) = month_of(&period.start)
    {
        dates.push(KeyDate {
            month,
            text: trf(
                "On the single path at the plan's assumptions, spending can't be paid in full from tax year {year}.",
                &[("year", &year.label)],
            ),
            ages: period_ages(output, period),
        });
    }
    match facts.filter(|_| !edited) {
        Some(facts) => {
            let people = &facts.household.people;
            let household = &facts.household;
            let entitlement = |id: &str| {
                let found = household.entitlements.iter().find(|i| i.id == id);
                found.map_or_else(|| id.to_owned(), |i| i.name.clone())
            };
            let debt = |id: &str| {
                let found = household.liabilities.iter().find(|i| i.id == id);
                found.map_or_else(|| id.to_owned(), |i| i.name.clone())
            };
            let person =
                |id: &str| people.iter().find(|p| p.id == id).map_or_else(|| id.to_owned(), |p| p.name.clone());
            let ends: Vec<(&str, Month)> =
                facts.timeline.iter().filter_map(|e| e.item.death.as_deref().map(|id| (id, e.when))).collect();
            let ages_at = |month: Month| ages_at(people, &ends, month);
            for entry in &facts.timeline {
                let i = &entry.item;
                let text = if let Some(id) = &i.retirement {
                    trf("{person} retires.", &[("person", &person(id))])
                } else if let Some(id) = &i.death {
                    trf("{person} reaches the life expectancy the plan assumes.", &[("person", &person(id))])
                } else if let Some(id) = &i.entitlement_start {
                    trf("{entitlement} starts paying.", &[("entitlement", &entitlement(id))])
                } else if let Some(id) = &i.debt_cleared {
                    trf("{debt} is paid off.", &[("debt", &debt(id))])
                } else {
                    continue;
                };
                dates.push(KeyDate { month: entry.when, text, ages: ages_at(entry.when) });
            }
            for milestone in &facts.milestones {
                let mut text = label_text(&milestone.label, &output.currency);
                if people.len() > 1 {
                    text = trf("{person}: {milestone}", &[("person", &person(&milestone.who)), ("milestone", &text)]);
                }
                dates.push(KeyDate { month: milestone.when, text, ages: ages_at(milestone.when) });
            }
        }
        None => {
            if let Some(period) = output.periods.last()
                && let Some(month) = month_of(&period.start)
            {
                dates.push(KeyDate {
                    month,
                    text: trf("The plan ends in tax year {year}.", &[("year", &period.label)]),
                    ages: period_ages(output, period),
                });
            }
        }
    }
    dates.sort_by_key(|d| d.month);
    // A date before the plan starts is past: left out, as the rest of the screen speaks of what is ahead.
    if let Some(start) = output.periods.first().and_then(|p| month_of(&p.start)) {
        dates.retain(|d| d.month >= start);
    }
    dates
}

/// What the run leaves out when anyone has pay: the pack's warning that tax on pay is not taken off, said in the
/// pack's own words, or `None` when the run raised none (#608; modelling it is #609). Results' assumptions and Cash and
/// tax say it, so a reader of either sees it without the warnings panel and past the Overview's top warnings.
pub fn pay_tax_line(warnings: &[OpWarning]) -> Option<String> {
    warnings.iter().find(|w| w.code.ends_with(".pay_tax_not_modelled")).map(|w| tr_text(&w.message))
}

/// The assumptions the result rests on: what the amounts are in, the simulated paths, and the scenario's inflation and
/// returns.
fn assumptions(output: &Output, facts: Option<&Facts>) -> Vec<(String, String)> {
    let mut lines = vec![(tr("Amounts").to_owned(), basis(output.real).to_owned())];
    if let Some(line) = pay_tax_line(&output.warnings) {
        lines.push((tr("Tax on pay").to_owned(), line));
    }
    if let Some(mc) = &output.monte_carlo {
        lines.push((
            tr("Simulated paths").to_owned(),
            trf(
                "{paths}, drawn from seed {seed}",
                &[("paths", &integer(u64::from(mc.paths))), ("seed", &mc.seed.to_string())],
            ),
        ));
    }
    let Some(facts) = facts else { return lines };
    let Some(scenario) = facts.household.scenarios.iter().find(|s| s.id == facts.scenario) else { return lines };
    let a = &scenario.assumptions;
    let inflation = a.inflation.map(|r| trf("{rate} a year", &[("rate", &rate(r))]));
    lines.push((tr("Inflation").to_owned(), sourced(inflation, &a.sources.inflation)));
    let mut used: Vec<Allocation> = Vec::new();
    for account in &facts.household.accounts {
        if !used.contains(&account.allocation) {
            used.push(account.allocation);
        }
    }
    for allocation in used {
        lines.push(allocation_line(allocation, a));
    }
    let shape = match a.shape {
        Shape::LogNormal => tr("log-normal"),
        Shape::Normal => tr("normal"),
    };
    lines.push((tr("Shape of yearly returns").to_owned(), shape.to_owned()));
    let rate_kind = match a.deterministic_rate {
        DeterministicRate::Median => tr("the compound (geometric) average return"),
        DeterministicRate::Arithmetic => tr("the simple (arithmetic) average return"),
    };
    lines.push((tr("The single path grows at").to_owned(), rate_kind.to_owned()));
    let correlation = a.correlation.as_ref().map(|c| match c {
        Correlation::Uniform(c) => decimal(*c, 2),
        Correlation::Matrix(_) => tr("a value for each pair, from the household's file").to_owned(),
    });
    lines.push((tr("Correlation between allocations").to_owned(), sourced(correlation, &a.sources.correlation)));
    lines
}

/// The card's line for an allocation (docs/07 §7.5): its name, and its returns under `a`, each with where it came from
/// or "not entered" (§11.8); a fixed rate has no spread.
fn allocation_line(allocation: Allocation, a: &Assumptions) -> (String, String) {
    let tier = |name: &str, mean: Option<f64>, spread: Option<f64>, sources: (&Source, &Source)| {
        let mean = part(mean.map(|m| trf("{rate} a year", &[("rate", &rate(m))])), sources.0);
        let spread = part(spread.map(rate), sources.1);
        (
            trf("{allocation} returns", &[("allocation", name)]),
            trf("mean {mean}; yearly spread {spread}", &[("mean", &mean), ("spread", &spread)]),
        )
    };
    let (r, v, rs, vs) = (&a.returns, &a.volatility, &a.sources.returns, &a.sources.volatility);
    match allocation {
        Allocation::VeryAggressive => tier(
            tr("Very aggressive"),
            r.very_aggressive,
            v.very_aggressive,
            (&rs.very_aggressive, &vs.very_aggressive),
        ),
        Allocation::Aggressive => tier(tr("Aggressive"), r.aggressive, v.aggressive, (&rs.aggressive, &vs.aggressive)),
        Allocation::Moderate => tier(tr("Moderate"), r.moderate, v.moderate, (&rs.moderate, &vs.moderate)),
        Allocation::Conservative => {
            tier(tr("Conservative"), r.conservative, v.conservative, (&rs.conservative, &vs.conservative))
        }
        Allocation::VeryConservative => tier(
            tr("Very conservative"),
            r.very_conservative,
            v.very_conservative,
            (&rs.very_conservative, &vs.very_conservative),
        ),
        Allocation::FixedRate(fixed) => {
            (tr("Fixed rate").to_owned(), trf("{rate} a year, with no spread", &[("rate", &rate(fixed))]))
        }
    }
}

/// Where an assumption's figure came from, in words (§11.8).
fn source_words(source: &Source) -> String {
    match source {
        Source::Cited { source, figures_year, .. } => trf(
            "cited: source {source}, figures for {year}",
            &[("source", source), ("year", &figures_year.to_string())],
        ),
        Source::Entered => tr("your own figure").to_owned(),
        Source::NotEntered => tr("not entered").to_owned(),
    }
}

/// A whole line's value with where it came from, or "Not entered".
fn sourced(value: Option<String>, source: &Source) -> String {
    with_source(value, source, tr("Not entered"))
}

/// A part of a line with where it came from, or "not entered" within the sentence.
fn part(value: Option<String>, source: &Source) -> String {
    with_source(value, source, tr("not entered"))
}

fn with_source(value: Option<String>, source: &Source, none: &str) -> String {
    match value {
        Some(value) => trf("{value} ({source})", &[("value", &value), ("source", &source_words(source))]),
        None => none.to_owned(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The view.
// ---------------------------------------------------------------------------------------------------------------

/// The gauge's numbers in words: the share of paths that last and, with a spending rule, how often it cut spending.
pub fn gauge_text(gauge: &Gauge) -> String {
    let mut text = trf(
        "{share} of {paths} simulated paths last to the end of the plan.",
        &[("share", &percent(gauge.success_rate)), ("paths", &integer(u64::from(gauge.paths)))],
    );
    // With a spending rule, even no cut is a finding; without one, "0% cut" would only puzzle.
    if let Some(cut) = gauge.cut_share.filter(|share| gauge.spending_rule || *share > 0.0) {
        text.push(' ');
        text.push_str(&trf(
            "In {share} of those, the plan's spending rule cut spending at least once.",
            &[("share", &percent(cut))],
        ));
    }
    text
}

/// The colour of the surface `ui`'s content is drawn on, which a chart's colours are picked against. Since #403 that is
/// the content's chrome surface, not the window's background (craft-libs CL-21); a panel has no fill of its own, so the
/// page's surface shows through it. Read from the env, so it follows wherever the chart is shown.
pub fn page_surface(ui: &Ui) -> Rgba {
    let env = Env::of(ui);
    let kind = env.view().surface();
    Rgba::from(StyleCx::of_env(ui.ctx(), &env).surface(kind).fill)
}

/// The key-figure tiles of the Overview (#561): the share of simulated paths that last, and the median net worth at the
/// plan's end. Each is a figure with one line saying what it means, and neither says whether it is enough (R17).
/// `spending`: whether the plan has spending, without which the share of paths that last is not given (#392).
pub fn key_figure_tiles(model: &OverviewModel, spending: bool) -> Vec<KeyFigure> {
    let mut tiles = Vec::new();
    if let (Some(gauge), true) = (&model.gauge, spending) {
        // The paths that ran short are counted from the share, which is the paths that lasted over the paths that ran.
        let lasted = (gauge.success_rate * f64::from(gauge.paths)).round().clamp(0.0, f64::from(gauge.paths));
        let short = u64::from(gauge.paths).saturating_sub(lasted as u64);
        let (short_text, paths) = (integer(short), integer(u64::from(gauge.paths)));
        let line = if short == 0 {
            trf("None of the {paths} simulated paths ran short.", &[("paths", &paths)])
        } else {
            match &model.median_short_at {
                Some(at) => trf(
                    "{short} of {paths} simulated paths ran short; the median of them first did so at {at}.",
                    &[("short", &short_text), ("paths", &paths), ("at", at)],
                ),
                None => trf(
                    "{short} of {paths} simulated paths ran short. When they first did so is not shown for this result.",
                    &[("short", &short_text), ("paths", &paths)],
                ),
            }
        };
        tiles.push(KeyFigure::new(tr("Simulated paths that last"), percent(gauge.success_rate), line));
    }
    if let Some(end) = &model.median_end {
        let line = trf(
            "Half of the simulated paths end tax year {year} with more than this and half with less, {basis}.",
            &[("year", &end.tax_year), ("basis", basis(end.real))],
        );
        tiles.push(KeyFigure::new(
            tr("Median net worth at the plan's end"),
            money(&end.currency, end.amount, Style::NoMinor),
            line,
        ));
    }
    tiles
}

/// The row of key figures at the top of the Overview, or what stands in its place while the simulated paths run or when
/// the result has none (rule 15). Paths that last are said here once; the fan below does not repeat them.
pub fn show_key_figures(ui: &mut Ui, model: &OverviewModel, spending: bool, running: bool) {
    let tiles = key_figure_tiles(model, spending);
    if tiles.is_empty() {
        let text = if running {
            tr("The simulated paths are still running.")
        } else {
            tr("This result has no simulated paths, so it gives no share of paths that last.")
        };
        Text::new(text).shade(Shade::Muted).show(ui);
        return;
    }
    key_figures(ui, "overview", &tiles);
}

/// What a screen reader hears for one period, and what the year slider says: the single path's figures, then where
/// the simulated paths are that year.
pub fn point_text(output: &Output, readout: &FanReadout<'_>) -> String {
    let Some(period) = output.periods.get(readout.index) else { return String::new() };
    let cur = |v: f64| money(&output.currency, v, Style::NoMinor);
    let ages: Vec<String> = period.ages.iter().map(u16::to_string).collect();
    let mut text = trf(
        "Tax year {year}, age {age}. One path at the plan's assumptions: net worth {net_worth}, income {income}, spending {spending}, tax {tax}.",
        &[
            ("year", &period.label),
            ("age", &ages.join(", ")),
            ("net_worth", &cur(period.net_worth)),
            ("income", &cur(period.income)),
            ("spending", &cur(period.expenses)),
            ("tax", &cur(period.taxes)),
        ],
    );
    if period.shortfall > 0.0 {
        text.push(' ');
        text.push_str(&trf("Shortfall {amount}.", &[("amount", &cur(period.shortfall))]));
    }
    let outer = readout.bands.first();
    if let (Some(p10), Some(p50), Some(p90)) = (outer.and_then(|b| b.low), readout.median, outer.and_then(|b| b.high)) {
        text.push(' ');
        text.push_str(&trf(
            "Simulated paths: net worth {p10} at the 10th percentile, {p50} at the median, {p90} at the 90th.",
            &[("p10", &cur(p10)), ("p50", &cur(p50)), ("p90", &cur(p90))],
        ));
    }
    text
}

/// The chart's name: its visible heading, then what it shows in words, so a screen reader gets the picture's content
/// (rule 21).
fn chart_summary(heading: &str, output: &Output, fan: &Fan<'_>) -> String {
    let summary = fan.summary();
    let (first, last) = (summary.first_period.unwrap_or_default(), summary.last_period.unwrap_or_default());
    let cur = |v: Option<f64>| v.map(|v| money(&output.currency, v, Style::NoMinor)).unwrap_or_default();
    let text = match (summary.bands.first(), &summary.median) {
        (Some(outer), Some(median)) => trf(
            "Chart from tax year {first} to {last}: bands for the middle 80% and middle 50% of simulated paths, their median, and one path at the plan's assumptions. In tax year {last}, the 10th percentile is {p10}, the median {p50} and the 90th percentile {p90}.",
            &[
                ("first", first),
                ("last", last),
                ("p10", &cur(outer.low.last)),
                ("p50", &cur(median.last)),
                ("p90", &cur(outer.high.last)),
            ],
        ),
        _ => {
            let line = summary.line.unwrap_or_default();
            trf(
                "Chart of one path at the plan's assumptions, from tax year {first} to {last}: {start} at the start and {end} at the end.",
                &[("first", first), ("last", last), ("start", &cur(line.first)), ("end", &cur(line.last))],
            )
        }
    };
    trf("{heading}: {summary}", &[("heading", heading), ("summary", &text)])
}

/// The fan's numbers as a table: a row for each tax year.
fn fan_table(heading: &str, output: &Output, fan: &Fan<'_>) -> TableData {
    let table = fan.table();
    let cur = |v: Option<f64>| v.map(|v| money(&output.currency, v, Style::NoMinor)).unwrap_or_default();
    let mut headers = vec![tr("Tax year").to_owned(), tr("Ages").to_owned()];
    if table.bands >= 2 && table.has_median {
        for h in
            [tr("10th percentile"), tr("25th percentile"), tr("Median"), tr("75th percentile"), tr("90th percentile")]
        {
            headers.push(h.to_owned());
        }
    }
    headers.push(tr("Single path").to_owned());
    let rows = table
        .rows
        .iter()
        .map(|row| {
            let ages = output.periods.get(row.index).map(|p| period_ages(output, p)).unwrap_or_default();
            let mut cells = vec![row.period.to_owned(), ages];
            if table.bands >= 2 && table.has_median {
                let (outer, inner) = (row.bands.first(), row.bands.get(1));
                cells.push(cur(outer.and_then(|b| b.low)));
                cells.push(cur(inner.and_then(|b| b.low)));
                cells.push(cur(row.median));
                cells.push(cur(inner.and_then(|b| b.high)));
                cells.push(cur(outer.and_then(|b| b.high)));
            }
            cells.push(cur(row.line));
            cells
        })
        .collect();
    TableData { label: trf("{heading}, as a table", &[("heading", heading)]), headers, rows }
}

/// The view's own state the Overview's fan reads and changes.
pub struct FanState<'a> {
    /// Which fan, and which basis.
    pub controls: &'a mut FanControls,
    /// The tax year the slider is on.
    pub selected: &'a mut f64,
    /// Whether the fan shows as a table.
    pub as_table: &'a mut bool,
    /// Whether a run is going: its simulated paths are not in yet.
    pub running: bool,
}

/// The Overview's fan: its heading, the choice of fan and of basis, the chart or its table, the key, the toggle, and the
/// year slider that steps along the tax years and speaks each one (§11.4, C9). It shows spendable money, the accounts'
/// balance, unless the user chose net worth or the result has no accounts bands (a what-if's, which says so).
/// `spending`: whether the plan has spending; without it, the line that says whether it is paid in full is left out
/// (#392).
///
/// `inputs` is what `controls.inputs` gives for this result, which the charts under the fan draw their axis from too.
/// `also` is said with each year on the slider's value, after the fan's own sentence: the readout of a chart under the
/// fan that the slider moves, so a screen reader hears it change (rule 21).
pub fn show_fan(
    ui: &mut Ui,
    output: &Output,
    model: &OverviewModel,
    inputs: Option<&FanInputs>,
    spending: bool,
    state: FanState<'_>,
    also: &dyn Fn(usize) -> String,
) {
    let FanState { controls, selected, as_table, running } = state;
    let Some(inputs) = inputs else {
        Text::new(tr("The projection has no tax years.")).show(ui);
        return;
    };
    // While a run goes its paths are not in yet, but the choice of fan and its heading stay, and say so: a rerun must
    // not look like the user's choice was dropped.
    let waiting = running && !model.what_if && model.spendable.is_none();
    let switchable = model.spendable.is_some() || waiting;
    let view = if switchable { controls.view } else { FanView::NetWorth };
    match (view, model.spendable.as_ref()) {
        (FanView::Spendable, Some(spendable)) => {
            let heading = spendable::heading();
            Panel::new(heading).show(ui, |ui| {
                // The two switches share a line while they fit, and wrap together when they do not.
                let mut real = controls.basis.real(output.real);
                Row::new().wrap(true).gap(Gap::Section).show(ui, |ui, _| {
                    controls.view = spendable::view_switch(ui, FanView::Spendable, &mut controls.refocus);
                    real = controls.basis.show(ui, output.real);
                });
                let inputs = FanInputs::of_spendable(spendable, real);
                let last = output.periods.len().saturating_sub(1);
                let index = (selected.round().max(0.0) as usize).min(last);
                spendable::show_chart(ui, output, spendable, &inputs, real, index, *as_table);
                table_toggle(ui, as_table);
                let current = spendable::point_text(output, spendable, real, index);
                year_slider(ui, selected, last, &current, also(index));
                Text::new(current).show(ui);
            });
        }
        (FanView::Spendable, None) => {
            Panel::new(spendable::heading()).show(ui, |ui| {
                controls.view = spendable::view_switch(ui, FanView::Spendable, &mut controls.refocus);
                Text::new(tr("Spendable money shows when the simulated paths finish.")).shade(Shade::Muted).show(ui);
            });
        }
        _ => {
            let heading = trf("Net worth, {basis}", &[("basis", basis(output.real))]);
            Panel::new(heading.clone()).show(ui, |ui| {
                if switchable {
                    controls.view = spendable::view_switch(ui, FanView::NetWorth, &mut controls.refocus);
                } else if let Some(why) = spendable_unavailable(model) {
                    Text::new(why).shade(Shade::Muted).show(ui);
                }
                fan_body(ui, output, inputs, spending, selected, as_table, also);
            });
        }
    }
}

/// Why the fan of spendable money is not shown, in words, when there is a fan of net worth in its place (rule 15).
fn spendable_unavailable(model: &OverviewModel) -> Option<&'static str> {
    if model.what_if {
        Some(tr(
            "Spendable money is not shown for a what-if result yet: what-if gives net worth's bands, not the accounts' balance.",
        ))
    } else if model.gauge.is_some() {
        Some(tr("Spendable money is not shown: the run did not give the accounts' balance for these tax years."))
    } else {
        None
    }
}

/// The slider that steps along the tax years and speaks each one: the fan's own sentence, then `also`.
fn year_slider(ui: &mut Ui, selected: &mut f64, last: usize, current: &str, also: String) {
    let top = last as f64;
    Field::new(tr("Tax year")).show(ui, |ui, _| {
        let spoken = if also.is_empty() {
            current.to_owned()
        } else {
            trf("{fan} {more}", &[("fan", current), ("more", &also)])
        };
        Slider::new(Bind::bound(selected), 0.0..=top).step(1.0).value_text(spoken).show(ui);
    });
}

/// What a fan is drawn from, owned: the tax years' labels, the single path if it has one, the bands of the simulated
/// paths (the outer one first) and their median. The charts under the fan build it again to draw on the same axis.
pub struct FanInputs {
    labels: Vec<String>,
    path: Option<Vec<f64>>,
    pub(crate) bands: Vec<Band>,
    median: Vec<f64>,
}

impl FanInputs {
    /// A fan's inputs from its parts.
    pub(crate) fn new(labels: Vec<String>, path: Option<Vec<f64>>, bands: Vec<Band>, median: Vec<f64>) -> FanInputs {
        FanInputs { labels, path, bands, median }
    }

    /// The inputs of `output`'s fan of net worth; `None` when it has no tax years.
    pub(crate) fn of(output: &Output) -> Option<FanInputs> {
        let labels: Vec<String> = output.periods.iter().map(|p| p.label.clone()).collect();
        if labels.is_empty() {
            return None;
        }
        let path = output.periods.iter().map(|p| p.net_worth).collect();
        let bands_out = output.monte_carlo.as_ref().map_or(&[][..], |mc| mc.bands.as_slice());
        let bands: Vec<Band> = if bands_out.is_empty() {
            Vec::new()
        } else {
            vec![
                Band {
                    low: bands_out.iter().map(|b| b.p10).collect(),
                    high: bands_out.iter().map(|b| b.p90).collect(),
                },
                Band {
                    low: bands_out.iter().map(|b| b.p25).collect(),
                    high: bands_out.iter().map(|b| b.p75).collect(),
                },
            ]
        };
        let median = bands_out.iter().map(|b| b.p50).collect();
        Some(FanInputs { labels, path: Some(path), bands, median })
    }

    /// The fan drawn from them.
    pub(crate) fn fan(&self) -> Fan<'_> {
        let fan = Fan::new(&self.labels);
        let fan = match &self.path {
            Some(path) => fan.line(path),
            None => fan,
        };
        if self.bands.is_empty() { fan } else { fan.bands(&self.bands).median(&self.median) }
    }
}

/// What the net-worth fan's panel holds under its title: the chart or its table, the key, the toggle, the year slider and
/// the lines that sum up the single path.
fn fan_body(
    ui: &mut Ui,
    output: &Output,
    inputs: &FanInputs,
    spending: bool,
    selected: &mut f64,
    as_table: &mut bool,
    also: &dyn Fn(usize) -> String,
) {
    let (fan, bands) = (&inputs.fan(), inputs.bands.as_slice());
    let heading = &trf("Net worth, {basis}", &[("basis", basis(output.real))]);
    let last = output.periods.len().saturating_sub(1);
    let index = (selected.round().max(0.0) as usize).min(last);
    if *as_table {
        table(ui, &fan_table(heading, output, fan), &TableOptions::full_height());
    } else {
        let currency = output.currency.clone();
        let axis = move |v: f64| money(&currency, v, Style::Compact);
        let surface = page_surface(ui);
        let patterns = crate::chart::patterns(ui);
        Picture::painter(
            chart_summary(heading, output, fan),
            ThumbAspect::new(3, 1),
            |cx: &ContentPainterCx<'_>, rect| {
                // The lines are picked to hold 3:1 on the surface behind the chart, in the accent's purple (#411).
                let style = ChartStyle::on_surface(cx.style_cx().tokens, surface).with_patterns(patterns);
                let colours = FanColours::on_surface_in(cx.style_cx().tokens, surface, Palette::Accent);
                fan.paint(&cx.painter, rect, &style, &colours, &axis, Some(index));
            },
        )
        .extent(PictureSize::Fill)
        .show(ui);
        // What each mark is, in words, so colour is not the only signal (rule 21).
        let key = if bands.is_empty() {
            tr("The line is the one path at the plan's own assumptions.")
        } else {
            tr(
                "Shaded bands: the outer band holds the middle 80% of simulated paths, the inner band the middle 50%. Solid line: their median. Dashed line: one path at the plan's own assumptions.",
            )
        };
        Text::new(key).shade(Shade::Muted).show(ui);
    }
    table_toggle(ui, as_table);

    let current = fan.readout(index).map(|r| point_text(output, &r)).unwrap_or_default();
    year_slider(ui, selected, last, &current, also(index));
    Text::new(current).show(ui);
    if spending && output.summary.first_shortfall.is_none() {
        Text::new(tr("On the single path at the plan's assumptions, spending is paid in full in every tax year."))
            .show(ui);
    }
}

/// The key ages and dates, each with its month as the region writes it (C6) and the ages then.
pub fn show_key_dates(ui: &mut Ui, model: &OverviewModel) {
    outline::heading(ui, tr("Key ages and dates"));
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for date in &model.key_dates {
            let line = if date.ages.is_empty() {
                trf("{month}: {what}", &[("month", &month_text(date.month)), ("what", &date.text)])
            } else {
                trf(
                    "{month} ({ages}): {what}",
                    &[("month", &month_text(date.month)), ("ages", &date.ages), ("what", &date.text)],
                )
            };
            Text::new(line).show(ui);
        }
    });
    if model.timeline_left_out && model.what_if {
        let text = tr(
            "Retirements, entitlements and the pack's milestones are not listed for this result yet: their dates are read from the household as saved, and this result is not of it.",
        );
        Text::new(text).shade(Shade::Muted).show(ui);
    }
    for error in &model.unread {
        Text::new(error.clone()).shade(Shade::Muted).show(ui);
    }
}

/// The run's top warnings by code, each as its first warning's sentence with when it first arose, its count and its
/// code in the details line under it ([`sentences::said`]), and a button to the panel with them all. `total` is how
/// many the panel lists: in the shell, the scenario's projection and Uncertainty runs together.
/// Returns whether the button was pressed.
pub fn show_top_warnings(ui: &mut Ui, model: &OverviewModel, total: usize) -> bool {
    outline::heading(ui, tr("Top warnings"));
    if model.warnings.is_empty() {
        Text::new(tr("The run raised no warnings.")).shade(Shade::Muted).show(ui);
    }
    if total == 0 {
        return false;
    }
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for warning in &model.warnings {
            sentences::show(ui, warning);
        }
    });
    let all = trf("Show all warnings ({n})", &[("n", &integer(u64::try_from(total).unwrap_or(u64::MAX)))]);
    let description = tr(
        "Opens the warnings panel, with every warning of this plan's runs: the projection and the simulated paths on Uncertainty.",
    );
    flat::icon_button(all, flat::WARNINGS).description(description).show(ui).clicks > 0
}

/// Where the open state of "Assumptions used" is kept across runs: one key for the section, whichever screen shows it.
pub const ASSUMPTIONS_OPEN: SaveKey = SaveKey::new("retirecraft.assumptions_used_open");

/// The assumptions the result rests on, each as "name: value", in a section folded away until it is opened (#344): the
/// reader's reference, there when needed. It starts closed, and stays as the user leaves it, across screens and runs.
pub fn show_assumptions(ui: &mut Ui, model: &OverviewModel) {
    Section::new(tr("Assumptions used"))
        .id_salt("assumptions_used")
        .initially_open(false)
        .remember(ASSUMPTIONS_OPEN)
        .show(ui, |ui, _| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for (name, value) in &model.assumptions {
                    Text::new(trf("{name}: {value}", &[("name", name), ("value", value)])).show(ui);
                }
            });
            if model.assumptions_as_saved {
                Text::new(tr(
                    "Every line after the simulated paths is read from the household as saved: inflation, the returns of the accounts' allocations, their shape, the single path's rate and the correlation. A what-if edit to any of them is not shown on this card.",
                ))
                .shade(Shade::Muted)
                .show(ui);
            }
        });
}
