//! What the Income hub's "Income by year" view shows (docs/07 §11.2 "Income", #539, epic #533 I1, R8): the plan's
//! income in each tax year, source by source, piled a bar a tax year, with the year's spending and tax as a line over
//! the bars, as the projection works them out. Plain Rust: no egui.
//!
//! The figures are the single path's own: `explain_year`'s `income.by_stream`, `spending.total` and `tax.total` of each
//! tax year, read by the shell's Cash flow run ([`super::cash_flow::CashFlowRun`]), which Cash flow, Withdrawals and
//! Expenses read too, so nothing runs twice and nothing is worked out on screen (AGENTS.md rule 15). Withdrawals from
//! accounts are not income here: Cash flow shows them.
//!
//! Each line is named as the Income hub names its source: an income by its own name, an entitlement by its own, an
//! annuity purchase by [`IncomeModel::purchase_name`], a survivor's continuation of one, an annuity's guaranteed period
//! and its survivor's share after the name of what they continue, and an event's income by the event's name. A part
//! the country's rules add to an entitlement, such as a deferral's increase, keeps the projection's name, after the
//! entitlement. Names that come out alike are told apart by "(n)", as elsewhere, so each layer has a name of its own.

use super::cash_flow::Landed;
use super::income::IncomeModel;
use crate::i18n::trf;
use std::collections::{BTreeMap, BTreeSet};

/// The prefix of the id of a survivor's continuation of a stream, before the stream's own id.
const SURVIVOR: &str = "survivor-";
/// The prefix of the id of an annuity bought in the run, before `<account>.<index>`.
const ANNUITY: &str = "annuity.";
/// The suffix of the id of an annuity's payments after its owner's death within its guaranteed period.
const GUARANTEE: &str = ".guarantee";
/// The suffix of the id of an annuity's survivor's share.
const SURVIVOR_SHARE: &str = ".survivor";

/// The plan's income in each tax year, as the "Income by year" view charts it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IncomeByYear {
    /// Each tax year of the single path, by the pack's label, as Cash flow labels it.
    pub labels: Vec<String>,
    /// Each source that pays anything: its name, unique among them, and its income in each tax year.
    pub series: Vec<(String, Vec<f64>)>,
    /// The year's income in all, as the run gives it.
    pub totals: Vec<f64>,
    /// The year's spending plus its tax, as the run gives them: the line over the bars.
    pub outgoings: Vec<f64>,
    /// Each person, by name, with their age at the start of each tax year.
    pub ages: Vec<(String, Vec<String>)>,
    /// Whether the amounts are in today's money, rather than in the money of each year.
    pub real: bool,
    /// Each income or entitlement that shares its id with an event, in words with why: the projection adds their
    /// income up as one line, charted under the income's name.
    pub merged: Vec<String>,
}

/// Where a line goes among the layers: the order the Income hub lists its sources in (entitlements, incomes, annuity
/// purchases), each continuation after what it continues, then events' income, then anything else in the order it
/// first pays.
type Place = (u8, usize, u8);

impl IncomeModel {
    /// The name the Income hub gives the source of the income line `id`, which the projection names `name`, and where
    /// it goes among the layers. The id is matched as it is first: only one that matches nothing is taken as a
    /// continuation of what it names.
    fn income_line(&self, id: &str, name: &str, first: usize) -> (String, Place) {
        let entitlements = self.entitlements();
        let streams = self.streams();
        let own = |id: &str| {
            if let Some(at) = entitlements.iter().position(|e| e.id == id) {
                return entitlements.get(at).map(|e| (e.name.clone(), (0, at, 0)));
            }
            streams.iter().position(|s| s.id == id).and_then(|at| streams.get(at).map(|s| (s.name.clone(), (1, at, 0))))
        };
        if let Some(found) = own(id) {
            return found;
        }
        if let Some((of, (group, at, _))) = id.strip_prefix(SURVIVOR).and_then(own) {
            return (trf("{income}, survivor's share", &[("income", &of)]), (group, at, 1));
        }
        // A part the country's rules add to an entitlement, such as a deferral's increase (`<entitlement>.<part>`):
        // under the name the projection gives it, after the entitlement.
        if let Some((_, (group, at, _))) = id.rsplit_once('.').and_then(|(of, _)| own(of)) {
            return (name.to_owned(), (group, at, 2));
        }
        if let Some(found) = self.annuity_line(id) {
            return found;
        }
        let events = self.events();
        let event = events
            .iter()
            .position(|(event, _)| event == id || id.strip_prefix(event.as_str()).is_some_and(|n| n.starts_with('.')));
        if let Some((at, (_, event))) = event.and_then(|at| events.get(at).map(|e| (at, e))) {
            return (event.clone(), (3, at, 0));
        }
        (name.to_owned(), (4, first, 0))
    }

    /// The name and place of an annuity bought in the run, by its id `annuity.<account>.<index>`, with a suffix for its
    /// guaranteed period or its survivor's share; `None` when no purchase of the plan has it.
    fn annuity_line(&self, id: &str) -> Option<(String, Place)> {
        let rest = id.strip_prefix(ANNUITY)?;
        let (rest, part) = match (rest.strip_suffix(GUARANTEE), rest.strip_suffix(SURVIVOR_SHARE)) {
            (Some(rest), _) => (rest, 1),
            (None, Some(rest)) => (rest, 2),
            (None, None) => (rest, 0),
        };
        let (from, index) = rest.rsplit_once('.')?;
        let index: usize = index.parse().ok()?;
        self.annuities().get(index).filter(|a| a.from == from)?;
        let name = self.purchase_name(index);
        let name = match part {
            1 => trf("{annuity}, guaranteed period", &[("annuity", &name)]),
            2 => trf("{annuity}, survivor's share", &[("annuity", &name)]),
            _ => name,
        };
        Some((name, (2, index, part)))
    }

    /// The plan's income in each tax year of `landed`, a Cash flow run, by source.
    pub fn income_by_year(&self, landed: &Landed) -> IncomeByYear {
        let output = &landed.output;
        // Each line that pays anything, by id, in the order it first pays.
        let mut ids: Vec<(String, String)> = Vec::new();
        for line in landed.years.iter().flat_map(|y| &y.income.by_stream) {
            if line.amount != 0.0 && !ids.iter().any(|(id, _)| *id == line.id) {
                ids.push((line.id.clone(), line.name.clone()));
            }
        }
        let mut lines: Vec<(Place, String, String)> = ids
            .iter()
            .enumerate()
            .map(|(first, (id, name))| {
                let (name, place) = self.income_line(id, name, first);
                (place, name, id.clone())
            })
            .collect();
        lines.sort_by_key(|(place, _, _)| *place);
        let names = told_apart(lines.iter().map(|(_, name, _)| name.as_str()).collect());
        // An income or an entitlement whose id is one an event's income is written under (`<event>` or `<event>.<n>`):
        // the projection adds the two up as one line, which can't be told apart here.
        let events = self.events();
        let of_event =
            |id: &str, event: &str| event == id || id.strip_prefix(event).is_some_and(|n| n.starts_with('.'));
        let merged = lines
            .iter()
            .filter(|(place, _, _)| place.0 < 2)
            .filter_map(|(_, name, id)| {
                let (_, event) = events.iter().find(|(event, _)| of_event(id, event))?;
                Some(trf(
                    "{income}: it has the same id as the event {event}, so the projection adds the event's income to it, and this chart shows the two as one. To chart them apart, remove the event and add it again under another name.",
                    &[("income", name), ("event", event)],
                ))
            })
            .collect();
        let series = lines
            .iter()
            .zip(names)
            .map(|((_, _, id), name)| {
                let values = landed
                    .years
                    .iter()
                    .map(|y| y.income.by_stream.iter().filter(|l| l.id == *id).fold(0.0, |sum, l| sum + l.amount))
                    .collect();
                (name, values)
            })
            .collect();
        let ages = output
            .people
            .iter()
            .enumerate()
            .map(|(at, person)| {
                let ages =
                    output.periods.iter().map(|p| p.ages.get(at).map(u16::to_string).unwrap_or_default()).collect();
                (person.name.clone(), ages)
            })
            .collect();
        IncomeByYear {
            labels: landed.years.iter().map(|y| y.tax_year.label.clone()).collect(),
            series,
            totals: landed.years.iter().map(|y| y.income.total).collect(),
            outgoings: landed.years.iter().map(|y| y.spending.total + y.tax.total).collect(),
            ages,
            real: output.real,
            merged,
        }
    }
}

/// `names`, each one that another has too told apart by its place among them, "(n)", as elsewhere. A number that
/// would make a name some other layer already has is passed over, so every name is unique.
fn told_apart(names: Vec<&str>) -> Vec<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for name in &names {
        *count.entry(name).or_default() += 1;
    }
    let mut taken: BTreeSet<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    names
        .iter()
        .map(|name| {
            if count.get(name).copied().unwrap_or(0) < 2 {
                return (*name).to_owned();
            }
            let n = seen.entry(name).or_default();
            loop {
                *n += 1;
                let told = trf("{name} ({n})", &[("name", name), ("n", &n.to_string())]);
                if taken.insert(told.clone()) {
                    return told;
                }
            }
        })
        .collect()
}
