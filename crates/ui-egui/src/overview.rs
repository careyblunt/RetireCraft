//! The Overview screen (docs/07 §11.2): the share of simulated paths that last, as a gauge; the net-worth fan with its
//! readout, keyboard steps and "show as table"; key ages and dates; the top warnings; the assumptions used; and the
//! not-advice line (R17, R18).
//!
//! [`OverviewModel`] is the view model, plain Rust built from a `project` (or `what_if`) result and the facts quick
//! read-only operations give ([`Facts`]). The functions below it draw it. The run itself, the form and the commit path
//! are [`crate::projection::ProjectionScreen`]'s, which shows this screen.
//!
//! Everything here describes outcomes in numbers. Nothing ranks, recommends or says what to do (R17, §15.1).

use crate::chart::{TableData, table, table_toggle};
use crate::format::{LabelOut, basis, decimal, integer, label_text, money, percent, rate};
use crate::i18n::{tr, trf, trn};
use crate::shell::results::{Month, read};
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Picture, PictureSize, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::primitives::ContentPainterCx;
use craft::ui::value_drag::Slider;
use retirecraft_charts::{Band, BandBar, ChartStyle, Fan, FanColours, FanReadout, Tier};
use retirecraft_money::Style;
use retirecraft_ops::project::{Method, Output, PeriodOut};
use retirecraft_ops::{OpError, Session, households, queries};
use serde::Deserialize;
use serde_json::{Value, json};

/// How many warnings the Overview lists; the panel has the rest.
pub const TOP_WARNINGS: usize = 5;

// ---------------------------------------------------------------------------------------------------------------
// The typed results of the quick operations the screen reads (C2).
// ---------------------------------------------------------------------------------------------------------------

/// A date of birth, as the household holds it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Birth {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
}

/// A person of `get_household`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PersonFacts {
    /// Their id.
    pub id: String,
    /// Their name.
    pub name: String,
    /// Their date of birth.
    pub birth: Birth,
}

/// Something of the household with an id and a name: an entitlement or a debt.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ItemFacts {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
}

/// The allocation an account's returns follow (docs/07 §7.5): one of the five tiers, or a fixed rate.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub enum Allocation {
    /// The most in stocks.
    VeryAggressive,
    /// More in stocks.
    Aggressive,
    /// Between.
    Moderate,
    /// More in bonds.
    Conservative,
    /// The most in bonds.
    VeryConservative,
    /// A fixed yearly rate, as a fraction, with no spread.
    FixedRate(f64),
}

impl Allocation {
    /// The card's line for it: its name, and its returns under `a`.
    fn line(self, a: &AssumptionsFacts) -> (String, String) {
        let tier = |name: &str, mean: f64, spread: f64| {
            (
                trf("{allocation} returns", &[("allocation", name)]),
                trf(
                    "{mean} a year on average, with a yearly spread of {spread}",
                    &[("mean", &rate(mean)), ("spread", &rate(spread))],
                ),
            )
        };
        let (r, v) = (&a.returns, &a.volatility);
        match self {
            Allocation::VeryAggressive => tier(tr("Very aggressive"), r.very_aggressive, v.very_aggressive),
            Allocation::Aggressive => tier(tr("Aggressive"), r.aggressive, v.aggressive),
            Allocation::Moderate => tier(tr("Moderate"), r.moderate, v.moderate),
            Allocation::Conservative => tier(tr("Conservative"), r.conservative, v.conservative),
            Allocation::VeryConservative => tier(tr("Very conservative"), r.very_conservative, v.very_conservative),
            Allocation::FixedRate(fixed) => {
                (tr("Fixed rate").to_owned(), trf("{rate} a year, with no spread", &[("rate", &rate(fixed))]))
            }
        }
    }
}

/// A rate for each allocation.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Rates {
    /// The very aggressive allocation's.
    pub very_aggressive: f64,
    /// The aggressive allocation's.
    pub aggressive: f64,
    /// The moderate allocation's.
    pub moderate: f64,
    /// The conservative allocation's.
    pub conservative: f64,
    /// The very conservative allocation's.
    pub very_conservative: f64,
}

/// The shape of the yearly returns' distribution.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Shape {
    /// Normal.
    Normal,
    /// Log-normal, matched to the same mean and spread.
    LogNormal,
}

/// The rate the single path grows at.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum DeterministicRate {
    /// The compound (geometric) average.
    Median,
    /// The simple (arithmetic) average.
    Arithmetic,
}

/// The correlation between the allocations' yearly returns.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum Correlation {
    /// One value for every pair.
    Uniform(f64),
    /// A value for each pair.
    Matrix(Vec<Vec<f64>>),
}

/// An account of `get_household`: what the card needs of it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AccountFacts {
    /// Its id.
    pub id: String,
    /// The allocation its returns follow.
    pub allocation: Allocation,
}

/// A scenario's assumptions (docs/07 §5.3, §7.5), as `get_household` gives them.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AssumptionsFacts {
    /// Yearly inflation.
    pub inflation: f64,
    /// The mean yearly return of each allocation.
    pub returns: Rates,
    /// The spread of each allocation's yearly return.
    pub volatility: Rates,
    /// The shape of the yearly returns.
    pub shape: Shape,
    /// The rate the single path grows at.
    pub deterministic_rate: DeterministicRate,
    /// The correlation between the allocations.
    pub correlation: Correlation,
}

/// A scenario of `get_household`: what the card needs of it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ScenarioFacts {
    /// Its id.
    pub id: String,
    /// Its assumptions.
    pub assumptions: AssumptionsFacts,
}

/// The household of `get_household`: what the Overview needs of it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct HouseholdFacts {
    /// The people, in household order.
    pub people: Vec<PersonFacts>,
    /// The accounts.
    #[serde(default)]
    pub accounts: Vec<AccountFacts>,
    /// The entitlements.
    #[serde(default)]
    pub entitlements: Vec<ItemFacts>,
    /// The debts.
    #[serde(default)]
    pub liabilities: Vec<ItemFacts>,
    /// The scenarios.
    pub scenarios: Vec<ScenarioFacts>,
}

/// `get_household`.
#[derive(Clone, Debug, Deserialize)]
pub struct Got {
    /// The household as the session holds it.
    pub household: HouseholdFacts,
}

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
    pub household: HouseholdFacts,
    /// The scenario's dated entries; empty when the timeline could not be read.
    pub timeline: Vec<EntryOut>,
    /// The pack's milestones; empty when they could not be read.
    pub milestones: Vec<MilestoneOut>,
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
        let got: Got =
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
        let milestones = retirecraft_ops::call(session, queries::LIST_MILESTONES, of)
            .and_then(read::<MilestonesOut>)
            .map(|m| m.milestones)
            .unwrap_or_else(|e| {
                unread.push(trf("The pack's milestones could not be read: {error}", &[("error", &e.to_string())]));
                Vec::new()
            });
        Ok(Facts { household: got.household, timeline, milestones, scenario: scenario.to_owned(), unread })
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

/// One warning code of the run, as the Overview lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct TopWarning {
    /// The stable code.
    pub code: String,
    /// The first tax year it arose in, if it names one.
    pub from: Option<String>,
    /// How many times the run raised it.
    pub count: usize,
}

/// What the Overview shows, built from a result (C1).
#[derive(Clone, Debug, PartialEq)]
pub struct OverviewModel {
    /// The share of paths that last; `None` until Monte Carlo has landed.
    pub gauge: Option<Gauge>,
    /// Whether the result is a what-if's: a copy of the household with the held edits.
    pub what_if: bool,
    /// Key ages and dates, in date order.
    pub key_dates: Vec<KeyDate>,
    /// Whether the dates from the timeline and the pack's milestones are left out, for they are of the household as
    /// saved and the result is not.
    pub timeline_left_out: bool,
    /// The run's warnings by code, the most pressing first, at most [`TOP_WARNINGS`].
    pub warnings: Vec<TopWarning>,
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
fn month_of(text: &str) -> Option<Month> {
    let (year, month) = text.split_once('-')?;
    Some(Month { year: year.parse().ok()?, month: month.get(..2).unwrap_or(month).parse().ok()? })
}

/// A person's age in whole years in `month`: an age is reached in the month of the birthday, as the engine counts it.
fn age_in(birth: Birth, month: Month) -> i32 {
    month.year - birth.year - i32::from(month.month < birth.month)
}

/// Each person's age in `month`, as "name age", for everyone born by then and not past the life expectancy the
/// scenario sets (`ends`, each person's id and the month of the timeline's entry for it).
fn ages_at(people: &[PersonFacts], ends: &[(&str, Month)], month: Month) -> String {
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

impl OverviewModel {
    /// The Overview of `output`. `facts` add the timeline's dates and the assumptions, or say why they could not be
    /// read; `edited` says the result is not of the household as saved (a what-if, or a draft), so the timeline's
    /// dates, which are, are left out.
    pub fn of(output: &Output, facts: Option<&Result<Facts, String>>, edited: bool) -> OverviewModel {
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
        let (warnings, warning_total) = top_warnings(output);
        let facts = facts.filter(|f| f.scenario == output.scenario.id);
        OverviewModel {
            gauge,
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

/// The run's warnings by code: `depleted` first, then the rest in the order they arose.
fn top_warnings(output: &Output) -> (Vec<TopWarning>, usize) {
    let mut by_code: Vec<TopWarning> = Vec::new();
    for warning in &output.warnings {
        match by_code.iter_mut().find(|w| w.code == warning.code) {
            Some(seen) => seen.count += 1,
            None => by_code.push(TopWarning {
                code: warning.code.clone(),
                from: warning.tax_year.as_ref().map(|y| y.label.clone()),
                count: 1,
            }),
        }
    }
    by_code.sort_by_key(|w| w.code != "depleted");
    by_code.truncate(TOP_WARNINGS);
    (by_code, output.warnings.len())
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
                "On the single path at the scenario's assumptions, spending can't be paid in full from tax year {year}.",
                &[("year", &year.label)],
            ),
            ages: period_ages(output, period),
        });
    }
    match facts.filter(|_| !edited) {
        Some(facts) => {
            let people = &facts.household.people;
            let name = |id: &str, items: &[ItemFacts]| {
                items.iter().find(|i| i.id == id).map_or_else(|| id.to_owned(), |i| i.name.clone())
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
                    trf("{person} reaches the life expectancy the scenario assumes.", &[("person", &person(id))])
                } else if let Some(id) = &i.entitlement_start {
                    trf("{entitlement} starts paying.", &[("entitlement", &name(id, &facts.household.entitlements))])
                } else if let Some(id) = &i.debt_cleared {
                    trf("{debt} is paid off.", &[("debt", &name(id, &facts.household.liabilities))])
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
    dates
}

/// The assumptions the result rests on: what the amounts are in, the simulated paths, and the scenario's inflation and
/// returns.
fn assumptions(output: &Output, facts: Option<&Facts>) -> Vec<(String, String)> {
    let mut lines = vec![(tr("Amounts").to_owned(), basis(output.real).to_owned())];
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
    lines.push((tr("Inflation").to_owned(), trf("{rate} a year", &[("rate", &rate(a.inflation))])));
    let mut used: Vec<Allocation> = Vec::new();
    for account in &facts.household.accounts {
        if !used.contains(&account.allocation) {
            used.push(account.allocation);
        }
    }
    for allocation in used {
        lines.push(allocation.line(a));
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
    let correlation = match &a.correlation {
        Correlation::Uniform(c) => decimal(*c, 2),
        Correlation::Matrix(_) => tr("a value for each pair, from the household's file").to_owned(),
    };
    lines.push((tr("Correlation between allocations").to_owned(), correlation));
    lines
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
            "In {share} of those, the scenario's spending rule cut spending at least once.",
            &[("share", &percent(cut))],
        ));
    }
    text
}

/// The gauge: a bar filled as far as the share of paths that last, with the share in words beside it. Colour is not the
/// only signal: the share is written out and the bar has a scale.
pub fn show_gauge(ui: &mut Ui, gauge: Option<&Gauge>, running: bool) {
    Text::new(tr("Simulated paths that last")).role(TypeRole::Heading).show(ui);
    let Some(gauge) = gauge else {
        let text = if running {
            tr("The simulated paths are still running.")
        } else {
            tr("This result has no simulated paths, so it gives no share of paths that last.")
        };
        Text::new(text).shade(Shade::Muted).show(ui);
        return;
    };
    let text = gauge_text(gauge);
    let label = tr("Paths that last");
    let share = gauge.success_rate * 100.0;
    Picture::painter(
        // The name starts with the heading the reader sees above it (rule 21), then the share.
        trf("Simulated paths that last: {text}", &[("text", &text)]),
        ThumbAspect::new(10, 1),
        move |cx: &ContentPainterCx<'_>, rect| {
            let style = ChartStyle::from_tokens(cx.style_cx().tokens);
            let tiers = [Tier { label, from: 0.0, to: 100.0 }];
            let axis = |v: f64| trf("{n}%", &[("n", &format!("{v:.0}"))]);
            BandBar::new(&tiers, share).paint(&cx.painter, rect, &style, &axis, None);
        },
    )
    .extent(PictureSize::Fill)
    .show(ui);
    Text::new(text).role(TypeRole::BodyStrong).show(ui);
}

/// What a screen reader hears for one period, and what the year slider says: the single path's figures, then where
/// the simulated paths are that year.
pub fn point_text(output: &Output, readout: &FanReadout<'_>) -> String {
    let Some(period) = output.periods.get(readout.index) else { return String::new() };
    let cur = |v: f64| money(&output.currency, v, Style::NoMinor);
    let ages: Vec<String> = period.ages.iter().map(u16::to_string).collect();
    let mut text = trf(
        "Tax year {year}, age {age}. One path at the scenario's assumptions: net worth {net_worth}, income {income}, spending {spending}, tax {tax}.",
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
            "Chart from tax year {first} to {last}: bands for the middle 80% and middle 50% of simulated paths, their median, and one path at the scenario's assumptions. In tax year {last}, the 10th percentile is {p10}, the median {p50} and the 90th percentile {p90}.",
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
                "Chart of one path at the scenario's assumptions, from tax year {first} to {last}: {start} at the start and {end} at the end.",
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

/// The net-worth fan: its heading, the chart or its table, the key, the toggle, and the year slider that steps along
/// the tax years and speaks each one (§11.4, C9).
pub fn show_fan(ui: &mut Ui, output: &Output, selected: &mut f64, as_table: &mut bool) {
    let labels: Vec<String> = output.periods.iter().map(|p| p.label.clone()).collect();
    if labels.is_empty() {
        Text::new(tr("The projection has no tax years.")).show(ui);
        return;
    }
    let path: Vec<f64> = output.periods.iter().map(|p| p.net_worth).collect();
    let bands_out = output.monte_carlo.as_ref().map_or(&[][..], |mc| mc.bands.as_slice());
    // The outer band first: the middle 80% of paths, then the middle 50%.
    let bands: Vec<Band> = if bands_out.is_empty() {
        Vec::new()
    } else {
        vec![
            Band { low: bands_out.iter().map(|b| b.p10).collect(), high: bands_out.iter().map(|b| b.p90).collect() },
            Band { low: bands_out.iter().map(|b| b.p25).collect(), high: bands_out.iter().map(|b| b.p75).collect() },
        ]
    };
    let median: Vec<f64> = bands_out.iter().map(|b| b.p50).collect();
    let mut fan = Fan::new(&labels).line(&path);
    if !bands.is_empty() {
        fan = fan.bands(&bands).median(&median);
    }
    let heading = trf("Net worth, {basis}", &[("basis", basis(output.real))]);
    Text::new(heading.clone()).role(TypeRole::Heading).show(ui);

    let index = (selected.round().max(0.0) as usize).min(labels.len().saturating_sub(1));
    if *as_table {
        table(ui, &fan_table(&heading, output, &fan));
    } else {
        let currency = output.currency.clone();
        let axis = move |v: f64| money(&currency, v, Style::Compact);
        Picture::painter(
            chart_summary(&heading, output, &fan),
            ThumbAspect::new(3, 1),
            |cx: &ContentPainterCx<'_>, rect| {
                // The shell body draws on the window's background, so the lines are picked to hold 3:1 there.
                let style = ChartStyle::from_tokens(cx.style_cx().tokens);
                let colours = FanColours::from_tokens(cx.style_cx().tokens);
                fan.paint(&cx.painter, rect, &style, &colours, &axis, Some(index));
            },
        )
        .extent(PictureSize::Fill)
        .show(ui);
        // What each mark is, in words, so colour is not the only signal (rule 21).
        let key = if bands.is_empty() {
            tr("The line is the one path at the scenario's own assumptions.")
        } else {
            tr(
                "Shaded bands: the outer band holds the middle 80% of simulated paths, the inner band the middle 50%. Solid line: their median. Dashed line: one path at the scenario's own assumptions.",
            )
        };
        Text::new(key).shade(Shade::Muted).show(ui);
    }
    table_toggle(ui, as_table);

    let current = fan.readout(index).map(|r| point_text(output, &r)).unwrap_or_default();
    let top = labels.len().saturating_sub(1) as f64;
    Field::new(tr("Tax year")).show(ui, |ui, _| {
        Slider::new(Bind::bound(selected), 0.0..=top).step(1.0).value_text(current.clone()).show(ui);
    });
    Text::new(current).show(ui);
    if output.summary.first_shortfall.is_none() {
        Text::new(tr("On the single path at the scenario's assumptions, spending is paid in full in every tax year."))
            .show(ui);
    }
    Text::new(trf(
        "Tax over the whole plan on the single path: {amount}.",
        &[("amount", &money(&output.currency, output.summary.total_tax, Style::NoMinor))],
    ))
    .show(ui);
}

/// The key ages and dates, each with its month (ISO until dates are formatted for the locale, C6) and the ages then.
pub fn show_key_dates(ui: &mut Ui, model: &OverviewModel) {
    Text::new(tr("Key ages and dates")).role(TypeRole::Heading).show(ui);
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for date in &model.key_dates {
            let line = if date.ages.is_empty() {
                trf("{month}: {what}", &[("month", &date.month.iso()), ("what", &date.text)])
            } else {
                trf(
                    "{month} ({ages}): {what}",
                    &[("month", &date.month.iso()), ("ages", &date.ages), ("what", &date.text)],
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

/// The run's top warnings by code, until the catalogue's sentences exist (gap 34), and a button to the panel with them
/// all. `total` is how many the panel lists: in the shell, the scenario's projection and Uncertainty runs together.
/// Returns whether the button was pressed.
pub fn show_top_warnings(ui: &mut Ui, model: &OverviewModel, total: usize) -> bool {
    Text::new(tr("Top warnings")).role(TypeRole::Heading).show(ui);
    if model.warnings.is_empty() {
        Text::new(tr("The run raised no warnings.")).shade(Shade::Muted).show(ui);
    }
    if total == 0 {
        return false;
    }
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        for warning in &model.warnings {
            let count = u64::try_from(warning.count).unwrap_or(u64::MAX);
            let times = trn(count, "{n} time", "{n} times");
            let text = match &warning.from {
                Some(year) if warning.code == "depleted" => trf(
                    "{code}: on the single path the savings run out from tax year {year}, {times}",
                    &[("code", &warning.code), ("year", year), ("times", &times)],
                ),
                Some(year) => trf(
                    "{code}: from tax year {year}, {times}",
                    &[("code", &warning.code), ("year", year), ("times", &times)],
                ),
                None => trf("{code}: {times}", &[("code", &warning.code), ("times", &times)]),
            };
            Text::new(text).show(ui);
        }
    });
    let all = trf("Show all warnings ({n})", &[("n", &integer(u64::try_from(total).unwrap_or(u64::MAX)))]);
    let description = tr(
        "Opens the warnings panel, with every warning of this scenario's runs: the projection and the simulated paths on Uncertainty.",
    );
    Button::new(all).description(description).show(ui).clicks > 0
}

/// The assumptions the result rests on, each as "name: value".
pub fn show_assumptions(ui: &mut Ui, model: &OverviewModel) {
    Text::new(tr("Assumptions used")).role(TypeRole::Heading).show(ui);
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
}
