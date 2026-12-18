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

use super::accounts::AccountsModel;
use super::chart_view::{ChartRange, plan_ranges};
use super::common::{Group, Recorded, month_places};
use super::data::{HouseholdData, Role};
use super::timeline::age_at;
use crate::format::month_text;
use crate::i18n::{tr, trf};
use crate::shell::results::Month;
use retirecraft_ops::project::{Output, PeriodOut};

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
    /// Each projected period's first month, `YYYY-MM`, in the order of the projected periods.
    pub starts: Vec<String>,
    /// The plan's events within the projected periods: each event's name and the period it starts in.
    pub events: Vec<(String, usize)>,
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
    /// The projected period with the highest net worth, the first of any that tie: its label and amount (#533 N7).
    pub highest: Option<(String, f64)>,
}

/// The name of the property layer.
pub fn property_layer() -> &'static str {
    tr("Property")
}

/// The name of the debts layer.
pub fn debts_layer() -> &'static str {
    tr("Debts")
}

/// The month a period starting at `start` (`YYYY-MM`) ends at: a year on, where its amounts stand.
fn end_of(start: &str) -> Option<Month> {
    let month = crate::overview::month_of(start)?;
    Some(Month { year: month.year.checked_add(1)?, month: month.month })
}

impl NetWorthModel {
    /// The model of `output`, the single path of `scenario` of `household`, with the plan's dated events (each its name
    /// and the month it starts).
    pub fn of(output: &Output, household: &HouseholdData, scenario: &str, events: &[(String, Month)]) -> NetWorthModel {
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

        // The history: what was recorded up to the household's month, before the first projected period ends.
        let first_end = periods.first().and_then(|p| end_of(&p.start));
        let today = household.as_of;
        let kept = |m: Month| m <= today && first_end.is_none_or(|end| m < end);
        let mut groups: Vec<Group> = roles
            .iter()
            .map(|role| {
                let items = household
                    .accounts
                    .iter()
                    .filter(|a| a.role() == *role)
                    .map(|a| a.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, o.balance)).collect())
                    .collect();
                (AccountsModel::role_name(*role).to_owned(), items)
            })
            .collect();
        if property {
            let items = household
                .properties
                .iter()
                .map(|p| p.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, o.value)).collect())
                .collect();
            groups.push((property_layer().to_owned(), items));
        }
        if debts {
            let items = household
                .liabilities
                .iter()
                .map(|d| d.observations.iter().filter(|o| kept(o.as_of)).map(|o| (o.as_of, -o.balance)).collect())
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
        months.extend(periods.iter().filter_map(|p| end_of(&p.start)));
        let places = if months.len() == labels.len() { month_places(&months) } else { Vec::new() };
        let starts: Vec<String> = periods.iter().map(|p| p.start.clone()).collect();
        let start_months: Vec<Option<Month>> = starts.iter().map(|s| crate::overview::month_of(s)).collect();
        // The projected period a month falls in: the last that starts at or before it, none after the last one ends.
        let last_end = periods.last().and_then(|p| end_of(&p.start));
        let period_of = |month: Month| {
            if last_end.is_some_and(|end| month >= end) {
                return None;
            }
            start_months.iter().rposition(|s| s.is_some_and(|s| s <= month))
        };

        let events = events
            .iter()
            .filter_map(|(name, month)| period_of(*month).map(|at| (name.clone(), recorded + at)))
            .collect();

        let policy = household.scenarios.iter().find(|s| s.id == scenario);
        let last = labels.len().saturating_sub(1);
        let mut stages = Vec::new();
        let mut retirements = Vec::new();
        for person in &household.people {
            let Some(retires) = policy.and_then(|s| s.people.get(&person.id)).map(|p| p.retirement) else { continue };
            let working = trf("{person}: working", &[("person", &person.name)]);
            let retired = trf("{person}: retired", &[("person", &person.name)]);
            let before = start_months.first().copied().flatten().is_some_and(|first| retires < first);
            match period_of(retires) {
                // Retired before the plan starts.
                None if before => stages.push((retired, 0, last)),
                // Retiring after it ends.
                None => stages.push((working, 0, last)),
                Some(at) => {
                    let at = recorded + at;
                    stages.push((working, 0, at));
                    if at < last {
                        stages.push((retired, at + 1, last));
                    }
                    if let Some(p) = periods.get(at - recorded) {
                        retirements.push(AtRetirement {
                            person: person.name.clone(),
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

        let ages = household
            .people
            .iter()
            .enumerate()
            .map(|(i, person)| {
                let mut values: Vec<String> = history
                    .months
                    .iter()
                    .map(|m| age_at(person.birth, *m).map(|a| a.to_string()).unwrap_or_default())
                    .collect();
                values.extend(periods.iter().map(|p| p.ages.get(i).map(u16::to_string).unwrap_or_default()));
                (person.name.clone(), values)
            })
            .collect();

        // The ranges start at today: the history is not the plan's.
        let ranges = plan_ranges(Some(household), scenario, &starts.iter().map(String::as_str).collect::<Vec<_>>())
            .into_iter()
            .map(|r| ChartRange { first: r.first + recorded, last: r.last + recorded, ..r })
            .collect();

        let now = history.months.last().and_then(|month| {
            let at = recorded - 1;
            let found: Vec<f64> =
                series.iter().filter_map(|(_, v)| v.get(at).copied()).filter(|v| v.is_finite()).collect();
            (!found.is_empty()).then(|| (*month, found.iter().sum()))
        });
        let end = periods.last().map(|p| {
            let ages = household
                .people
                .iter()
                .zip(&p.ages)
                .filter(|(person, age)| {
                    policy
                        .and_then(|s| s.people.get(&person.id))
                        .is_none_or(|policy| **age <= u16::from(policy.life_expectancy_age))
                })
                .map(|(person, age)| trf("{person} {age}", &[("person", &person.name), ("age", &age.to_string())]))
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

        NetWorthModel {
            currency: output.currency.clone(),
            real: output.real,
            labels,
            series,
            places,
            recorded,
            starts,
            events,
            stages,
            ages,
            ranges,
            now,
            retirements,
            end,
            highest,
        }
    }

    /// The month `now` was recorded in, as the region writes it.
    pub fn now_month(&self) -> Option<String> {
        self.now.map(|(m, _)| month_text(m))
    }
}
