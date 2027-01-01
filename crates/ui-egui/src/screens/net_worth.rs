//! The Net worth destination's view model (docs/07 §11.2 "Net worth", #537, epic #533 N1–N7): net worth by kind of
//! wealth, from the household's recorded history to the plan's end. Plain Rust: no egui.
//!
//! **What it reads.** The single path of the projection the Overview shows (`project`'s periods, each with every
//! account's balance, property's value and debt's balance at its end, #534), and the household as the screens show it
//! (the what-if copy in the what-if mode): its recorded balances, values and debts for the history, each account's
//! role, each person's retirement in the plan and their birth for their ages. Nothing is worked out that the two do
//! not give: a part with no record before today has no history, and a month before an item's first record has no
//! amount for it.
//!
//! **The periods.** First each month something was recorded in, up to the household's month and before the first
//! projected period ends; then each projected period, placed at its end, where its amounts stand. The places are
//! months since the first ([`month_places`]), so the history is spaced by date and the years after it are too.
//!
//! **The layers.** The accounts by role, as the Accounts hub groups them, then property, then debts, drawn below zero.

use super::chart_view::{ChartRange, person_names, plan_ranges};
use super::common::{Group, Recorded, Start, month_places};
use super::data::{Birth, HouseholdData, PersonRow, Role};
use super::net_worth_accounts::AccountsOnly;
use super::timeline::age_at;
use crate::format::{basis, decimal, money, month_text};
use crate::i18n::{tr, trf};
use crate::shell::results::Month;
use crate::tile::KeyFigure;
use retirecraft_money::Style;
use retirecraft_ops::project::{MilestoneKind, Output, PeriodOut};

/// The net worth at a person's retirement: in the projected period they retire in (#533 N3).
#[derive(Clone, Debug, PartialEq)]
pub struct AtRetirement {
    /// The person's name.
    pub person: String,
    /// The month they retire.
    pub month: Month,
    /// Their age that month, when their birth gives one.
    pub age: Option<u32>,
    /// The period they retire in, as an index into the chart's periods.
    pub period: usize,
    /// That period's label.
    pub label: String,
    /// Net worth at that period's end, as the projection gives it.
    pub amount: f64,
}

/// The net worth at the plan's end (#533 N3).
#[derive(Clone, Debug, PartialEq)]
pub struct AtEnd {
    /// The last period's label.
    pub label: String,
    /// Each person alive at its start, by the plan's life expectancy, with their age then, as "name age".
    pub ages: Vec<String>,
    /// Net worth at its end.
    pub amount: f64,
}

/// One of the plan's events, with the month it starts: what the chart is given to mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Dated {
    /// The event's id, which opens it on Events.
    pub id: String,
    /// Its name, as the Events hub names it.
    pub name: String,
    /// The month it starts.
    pub month: Month,
}

/// One of the plan's events marked on the chart, at the period it starts in (#541).
#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    /// The event's id, which opens it on Events.
    pub id: String,
    /// Its name, as the Events hub names it.
    pub name: String,
    /// The period it starts in, as an index into the chart's periods.
    pub period: usize,
}

/// What the Net worth destination draws, as plain data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetWorthModel {
    /// The currency of the amounts.
    pub currency: String,
    /// Whether the projected amounts are in today's money.
    pub real: bool,
    /// Each period's label: a recorded month as the region writes it, then each projected period's tax year.
    pub labels: Vec<String>,
    /// Each layer, in the legend's order: its name and its amount at each period, `NaN` where nothing is recorded.
    /// Debts are below zero.
    pub series: Vec<(String, Vec<f64>)>,
    /// Where each period falls on the axis: months since the first.
    pub places: Vec<f64>,
    /// How many of the periods are recorded: the first projected period's index, where "Today" stands.
    pub recorded: usize,
    /// Each item first recorded after the history's first month, at the recorded month it starts in (#538).
    pub first_recorded: Vec<Start>,
    /// Each projected period's first month, `YYYY-MM`, in the order of the projected periods.
    pub starts: Vec<String>,
    /// The plan's events within the projected periods, each with the period it starts in.
    pub events: Vec<Marked>,
    /// Each person's stages: a name, and the first and last period of it.
    pub stages: Vec<(String, usize, usize)>,
    /// Each person's name and their age at each period, as text; empty where it is not known.
    pub ages: Vec<(String, Vec<String>)>,
    /// The years the chart can be narrowed to besides the whole plan: from today to each person's retirement, and the
    /// next ten years.
    pub ranges: Vec<ChartRange>,
    /// The latest recorded net worth and its month: the sum of the parts recorded by then, each at its latest amount.
    pub now: Option<(Month, f64)>,
    /// Net worth at each person's retirement, in household order, for those who retire within the projected periods.
    pub retirements: Vec<AtRetirement>,
    /// Net worth at the plan's end.
    pub end: Option<AtEnd>,
    /// Each person's id and the name the screen gives them (an empty name is "Person n", a shared one "(n)"), in
    /// household order: how the key figures name the people of `project`'s milestones.
    pub people: Vec<(String, String)>,
    /// The projected period with the highest net worth, the first of any that tie: its label and amount (#533 N7).
    pub highest: Option<(String, f64)>,
    /// The "Accounts only" view of the plan's single path (#663).
    pub accounts_only: AccountsOnly,
}

/// The name of the property layer.
pub fn property_layer() -> &'static str {
    tr("Property")
}

/// The name of the debts layer.
pub fn debts_layer() -> &'static str {
    tr("Debts")
}

/// The month a year on from `month`: where the last projected period ends.
fn year_on(month: Month) -> Option<Month> {
    Some(Month { year: month.year.checked_add(1)?, month: month.month })
}

/// The month a person born in `birth` reaches `age`: the month of that birthday, where the plan's life expectancy ends
/// their part in it.
fn month_reaching(birth: Birth, age: u8) -> Option<Month> {
    Some(Month { year: birth.year.checked_add(i32::from(age))?, month: birth.month })
}

impl NetWorthModel {
    /// The model of `output`, the single path of `scenario` of `household`, with the plan's dated events.
    pub fn of(output: &Output, household: &HouseholdData, scenario: &str, events: &[Dated]) -> NetWorthModel {
        NetWorthModel::with_life(output, household, scenario, events, &[])
    }

    /// [`NetWorthModel::of`], with `life`, the plan's dated life events (an event's `id` opens it on Events; another
    /// mark's is empty), which the "Accounts only" view marks (#663).
    pub fn with_life(
        output: &Output,
        household: &HouseholdData,
        scenario: &str,
        events: &[Dated],
        life: &[Dated],
    ) -> NetWorthModel {
        let periods = &output.periods;
        let role_of = |id: &str| household.accounts.iter().find(|a| a.id == id).map_or(Role::Other, |a| a.role());
        // The roles with an account, in the Accounts hub's order; then property and debts when there are any.
        let roles: Vec<Role> = Role::ALL
            .iter()
            .copied()
            .filter(|role| {
                household.accounts.iter().any(|a| a.role() == *role)
                    || periods.iter().flat_map(|p| &p.accounts).any(|a| role_of(&a.id) == *role)
            })
            .collect();
        let property = !household.properties.is_empty() || periods.iter().any(|p| !p.properties.is_empty());
        let debts = !household.liabilities.is_empty() || periods.iter().any(|p| !p.debts.is_empty());

        // Each projected period's first month, and its end: the next period's start, a year on for the last. The first
        // is a part year when the plan starts within a tax year (#549 review).
        let starts: Vec<String> = periods.iter().map(|p| p.start.clone()).collect();
        let start_months: Vec<Option<Month>> = starts.iter().map(|s| crate::overview::month_of(s)).collect();
        let ends: Vec<Option<Month>> = (0..periods.len())
            .map(|k| match start_months.get(k + 1) {
                Some(next) => *next,
                None => start_months.get(k).copied().flatten().and_then(year_on),
            })
            .collect();

        // The history: what was recorded up to the household's month, before the first projected period ends.
        let first_end = ends.first().copied().flatten();
        let today = household.as_of;
        let kept = |m: Month| m <= today && first_end.is_none_or(|end| m < end);
        let mut groups: Vec<Group> = roles
            .iter()
            .map(|role| {
                let items = household
                    .accounts
                    .iter()
                    .filter(|a| a.role() == *role)
                    .map(|a| {
                        let amounts = a.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, o.balance));
                        (a.name.clone(), amounts.collect())
                    })
                    .collect();
                (household.role_name(*role), items)
            })
            .collect();
        if property {
            let items = household
                .properties
                .iter()
                .map(|p| {
                    let amounts = p.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, o.value));
                    (p.name.clone(), amounts.collect())
                })
                .collect();
            groups.push((property_layer().to_owned(), items));
        }
        if debts {
            let items = household
                .liabilities
                .iter()
                .map(|d| {
                    let amounts = d.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, -o.balance));
                    (d.name.clone(), amounts.collect())
                })
                .collect();
            groups.push((debts_layer().to_owned(), items));
        }
        let history = Recorded::of(groups);
        let recorded = history.months.len();

        // Each layer's projected amounts, appended to its history.
        let projected = |p: &PeriodOut, layer: usize| -> f64 {
            match roles.get(layer) {
                Some(role) => p.accounts.iter().filter(|a| role_of(&a.id) == *role).map(|a| a.amount).sum(),
                None if property && layer == roles.len() => p.properties.iter().map(|x| x.amount).sum(),
                None => -p.debts.iter().map(|x| x.amount).sum::<f64>(),
            }
        };
        let series: Vec<(String, Vec<f64>)> = history
            .series
            .iter()
            .enumerate()
            .map(|(layer, (name, values))| {
                let mut values = values.clone();
                values.extend(periods.iter().map(|p| projected(p, layer)));
                (name.clone(), values)
            })
            .collect();
        let mut labels = history.labels();
        labels.extend(periods.iter().map(|p| p.label.clone()));
        let mut months = history.months.clone();
        months.extend(ends.iter().flatten());
        let places = if months.len() == labels.len() { month_places(&months) } else { Vec::new() };
        // The projected period a month falls in: the last that starts at or before it, none after the last one ends.
        let last_end = ends.last().copied().flatten();
        let period_of = |month: Month| {
            if last_end.is_some_and(|end| month >= end) {
                return None;
            }
            start_months.iter().rposition(|s| s.is_some_and(|s| s <= month))
        };
        // Each period's first month on the chart: a recorded month, then each projected period's start.
        let firsts: Vec<Option<Month>> =
            history.months.iter().map(|m| Some(*m)).chain(start_months.iter().copied()).collect();

        let events = events
            .iter()
            .filter_map(|e| {
                let at = period_of(e.month)?;
                Some(Marked { id: e.id.clone(), name: e.name.clone(), period: recorded + at })
            })
            .collect();

        let policy = household.scenarios.iter().find(|s| s.id == scenario);
        let names: Vec<&str> = household.people.iter().map(|p| p.name.as_str()).collect();
        let names = person_names(&names);
        let last = labels.len().saturating_sub(1);
        // Each person's last period on the chart: the one their life expectancy ends in, none when it ends before the
        // chart starts. Their age and stages stop there (#549 review).
        let death = |person: &PersonRow| {
            let policy = policy.and_then(|s| s.people.get(&person.id))?;
            month_reaching(person.birth, policy.life_expectancy_age)
        };
        let lasts: Vec<Option<usize>> = household
            .people
            .iter()
            .map(|person| match death(person) {
                Some(death) => firsts.iter().rposition(|m| m.is_some_and(|m| m <= death)),
                None => Some(last),
            })
            .collect();
        let mut stages = Vec::new();
        let mut retirements = Vec::new();
        for ((person, name), stop) in household.people.iter().zip(&names).zip(&lasts) {
            let Some(retires) = policy.and_then(|s| s.people.get(&person.id)).map(|p| p.retirement) else { continue };
            let Some(stop) = *stop else { continue };
            let working = trf("{person}: working", &[("person", name)]);
            let retired = trf("{person}: retired", &[("person", name)]);
            let before = start_months.first().copied().flatten().is_some_and(|first| retires < first);
            match period_of(retires) {
                // Retired before the plan starts.
                None if before => stages.push((retired, 0, stop)),
                // Retiring after it ends.
                None => stages.push((working, 0, stop)),
                Some(at) => {
                    let at = recorded + at;
                    stages.push((working, 0, at.min(stop)));
                    if at < stop {
                        stages.push((retired, at + 1, stop));
                    }
                    if let Some(p) = periods.get(at - recorded).filter(|_| at <= stop) {
                        retirements.push(AtRetirement {
                            person: name.clone(),
                            month: retires,
                            age: age_at(person.birth, retires),
                            period: at,
                            label: p.label.clone(),
                            amount: p.net_worth,
                        });
                    }
                }
            }
        }

        let ages: Vec<(String, Vec<String>)> = household
            .people
            .iter()
            .zip(&names)
            .zip(&lasts)
            .enumerate()
            .map(|(i, ((person, name), stop))| {
                let mut values: Vec<String> = history
                    .months
                    .iter()
                    .map(|m| age_at(person.birth, *m).map(|a| a.to_string()).unwrap_or_default())
                    .collect();
                values.extend(periods.iter().map(|p| p.ages.get(i).map(u16::to_string).unwrap_or_default()));
                // Nothing after the period their life expectancy ends in.
                for (at, value) in values.iter_mut().enumerate() {
                    if stop.is_none_or(|stop| at > stop) {
                        value.clear();
                    }
                }
                (name.clone(), values)
            })
            .collect();

        // The ranges start at today: the history is not the plan's.
        let plan = plan_ranges(Some(household), scenario, &starts.iter().map(String::as_str).collect::<Vec<_>>());
        let ranges = plan
            .iter()
            .cloned()
            .map(|r| ChartRange { first: r.first + recorded, last: r.last + recorded, ..r })
            .collect();
        // The accounts alone are the projected periods only: no history, and the ages and ranges counted from the first.
        let deaths: Vec<(String, Option<Month>)> =
            household.people.iter().zip(&names).map(|(person, name)| (name.clone(), death(person))).collect();
        let projected_ages: Vec<(String, Vec<String>)> = ages
            .iter()
            .map(|(name, values)| (name.clone(), values.get(recorded..).unwrap_or_default().to_vec()))
            .collect();
        let accounts_only = AccountsOnly::of(output, &deaths, (&start_months, last_end), projected_ages, plan, life);

        let now = history.months.last().and_then(|month| {
            let at = recorded - 1;
            let found: Vec<f64> =
                series.iter().filter_map(|(_, v)| v.get(at).copied()).filter(|v| v.is_finite()).collect();
            (!found.is_empty()).then(|| (*month, found.iter().sum()))
        });
        let end = periods.last().map(|p| {
            let start = start_months.last().copied().flatten();
            // Each person whose life expectancy has not ended before the last period starts.
            let ages = household
                .people
                .iter()
                .zip(&names)
                .zip(&p.ages)
                .filter(|((person, _), _)| match (death(person), start) {
                    (Some(death), Some(start)) => death >= start,
                    _ => true,
                })
                .map(|((_, name), age)| trf("{person} {age}", &[("person", name), ("age", &age.to_string())]))
                .collect();
            AtEnd { label: p.label.clone(), ages, amount: p.net_worth }
        });
        let highest = periods
            .iter()
            .fold(None::<&PeriodOut>, |best, p| match best {
                Some(b) if b.net_worth >= p.net_worth => Some(b),
                _ => Some(p),
            })
            .map(|p| (p.label.clone(), p.net_worth));

        let people = household.people.iter().zip(&names).map(|(p, name)| (p.id.clone(), name.clone())).collect();
        NetWorthModel {
            currency: output.currency.clone(),
            real: output.real,
            labels,
            series,
            places,
            recorded,
            first_recorded: history.starts,
            starts,
            events,
            stages,
            ages,
            ranges,
            now,
            retirements,
            end,
            people,
            highest,
            accounts_only,
        }
    }

    /// The month `now` was recorded in, as the region writes it.
    pub fn now_month(&self) -> Option<String> {
        self.now.map(|(m, _)| month_text(m))
    }

    /// The events marked at period `index`, in the order they were given.
    pub fn events_at(&self, index: usize) -> impl Iterator<Item = &Marked> {
        self.events.iter().filter(move |e| e.period == index)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The key figures (#640, epic #562).
// ---------------------------------------------------------------------------------------------------------------

/// The most milestones that get a tile each: with more, they share one tile with a list (#640).
pub const MOST_MILESTONE_TILES: usize = 3;

/// One milestone of the plan: what it is, its tax year and the net worth at it.
struct Point {
    /// What it is; `None` for now.
    kind: Option<MilestoneKind>,
    /// The short label: "Net worth now", "Net worth at Ellis's retirement", "Net worth at the plan's end".
    label: String,
    /// The tax year it falls in; `None` for now, which is as recorded.
    year: Option<String>,
    /// Net worth, in whole units of the chart's money.
    amount: String,
    /// What the figure is, as one sentence.
    line: String,
}

/// The milestones: now, when the history has one, then `project`'s summary's, in tax-year order.
fn points(model: &NetWorthModel, output: &Output) -> Vec<Point> {
    let (currency, basis) = (output.currency.as_str(), basis(output.real));
    let ends = output.summary.at_milestones.iter().find(|m| m.kind == MilestoneKind::End).map(|m| &m.tax_year);
    let mut points = Vec::new();
    if let Some((month, total)) = model.now {
        points.push(Point {
            kind: None,
            label: tr("Net worth now").to_owned(),
            year: None,
            amount: money(&model.currency, total, Style::NoMinor),
            line: trf("As recorded in {month}, in the money of that month.", &[("month", &month_text(month))]),
        });
    }
    for milestone in &output.summary.at_milestones {
        // The first death in the plan's last tax year is the plan's end, which has its own.
        if milestone.kind == MilestoneKind::FirstDeath && ends.is_some_and(|end| *end == milestone.tax_year) {
            continue;
        }
        // A person the chart does not name is not named here either: the entry is left out.
        let person = match &milestone.person {
            Some(p) => match model.people.iter().find(|(id, _)| *id == p.id) {
                Some((_, name)) => name.clone(),
                None => continue,
            },
            None => String::new(),
        };
        let year = milestone.tax_year.label.as_str();
        let amount = money(currency, milestone.net_worth, Style::NoMinor);
        let (label, line) = match milestone.kind {
            MilestoneKind::Retirement => {
                let age = model.retirements.iter().find(|r| r.person == person).and_then(|r| r.age);
                let line = match age {
                    Some(age) => trf(
                        "At the end of tax year {year}, the year {person} retires in, at age {age}, {basis}.",
                        &[("year", year), ("person", &person), ("age", &age.to_string()), ("basis", basis)],
                    ),
                    None => trf(
                        "At the end of tax year {year}, the year {person} retires in, {basis}.",
                        &[("year", year), ("person", &person), ("basis", basis)],
                    ),
                };
                (trf("Net worth at {person}'s retirement", &[("person", &person)]), line)
            }
            MilestoneKind::FirstDeath => (
                trf("Net worth at {person}'s assumed death", &[("person", &person)]),
                trf(
                    "At the end of tax year {year}, the year of the first assumed death on this path, {basis}.",
                    &[("year", year), ("basis", basis)],
                ),
            ),
            MilestoneKind::End => (
                tr("Net worth at the plan's end").to_owned(),
                trf(
                    "At the end of tax year {year}, the last year of the plan, {basis}.",
                    &[("year", year), ("basis", basis)],
                ),
            ),
        };
        points.push(Point { kind: Some(milestone.kind), label, year: Some(year.to_owned()), amount, line });
    }
    points
}

/// The key figures over the chart (#640): when the money lasts until, the years of spending the accounts cover at
/// retirement, and net worth at the plan's milestones. Each is `project`'s own summary figure (#638), so the CLI and
/// MCP give the same numbers, in the chart's money and whole units. A figure with nothing to show says why in a
/// sentence, never a blank or a dash. None says whether it is enough (R17).
///
/// With more than [`MOST_MILESTONE_TILES`] milestones the plan's end is one tile whose line lists the others with
/// their tax years; otherwise each has a tile.
pub fn key_figure_tiles(model: &NetWorthModel, output: &Output) -> Vec<KeyFigure> {
    let summary = &output.summary;
    let lasts = match &summary.first_shortfall {
        Some(year) => KeyFigure::new(
            tr("Money lasts until"),
            trf("Tax year {year}", &[("year", &year.label)]),
            tr("On this path, this is the first tax year with spending that can't be paid."),
        ),
        None => KeyFigure::new(
            tr("Money lasts until"),
            tr("End of plan"),
            trf(
                "Spending is paid in every year of the plan, tax years {first} to {last}.",
                &[("first", &summary.first.label), ("last", &summary.last.label)],
            ),
        ),
    };
    let cover = match summary.retirement_cover_years {
        Some(years) => KeyFigure::new(
            tr("Years of spending covered at retirement"),
            trf("{years} years", &[("years", &decimal(years, 1))]),
            tr(
                "Accounts only are counted, not property or debts: the accounts when everyone has retired, over that year's spending.",
            ),
        ),
        None => KeyFigure::new(
            tr("Years of spending covered at retirement"),
            tr("Not worked out"),
            tr(
                "It needs a full tax year in the plan in which everyone has retired and spending is above zero, and this plan has none.",
            ),
        ),
    };
    let mut tiles = vec![lasts, cover];
    let points = points(model, output);
    if points.is_empty() {
        tiles.push(KeyFigure::new(
            tr("Net worth at milestones"),
            tr("Nothing to show"),
            tr("This plan has no retirement, assumed death or end within it, and nothing is recorded yet."),
        ));
    } else if let (true, Some(end)) =
        (points.len() > MOST_MILESTONE_TILES, points.iter().find(|p| p.kind == Some(MilestoneKind::End)))
    {
        // One tile: the plan's end is its figure, and its line lists the other milestones, each with its tax year.
        let others: Vec<String> = points
            .iter()
            .filter(|p| p.kind != Some(MilestoneKind::End))
            .map(|p| match &p.year {
                Some(year) => {
                    trf("{label} ({year}): {amount}", &[("label", &p.label), ("year", year), ("amount", &p.amount)])
                }
                None => trf("{label}: {amount}", &[("label", &p.label), ("amount", &p.amount)]),
            })
            .collect();
        let year = end.year.clone().unwrap_or_default();
        let basis_line = match model.now_month() {
            Some(month) => trf(
                "Now as recorded in {month}; the rest at the end of each tax year, {basis}.",
                &[("month", &month), ("basis", basis(output.real))],
            ),
            None => trf("Each at the end of a tax year, {basis}.", &[("basis", basis(output.real))]),
        };
        let head = trf("At the end of tax year {year}, the last year of the plan. Also:", &[("year", &year)]);
        let line = std::iter::once(head.clone())
            .chain(others.iter().cloned())
            .chain(std::iter::once(basis_line.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        let said = trf(
            "{label}: {amount}. {head} {others}. {basis}",
            &[
                ("label", &end.label),
                ("amount", &end.amount),
                ("head", &head),
                ("others", &others.join("; ")),
                ("basis", &basis_line),
            ],
        );
        tiles.push(KeyFigure::new(end.label.clone(), end.amount.clone(), line).named(said));
    } else {
        tiles.extend(points.iter().map(|p| KeyFigure::new(p.label.clone(), p.amount.clone(), p.line.clone())));
    }
    tiles
}
