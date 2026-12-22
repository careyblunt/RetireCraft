//! What the Accounts and Home and debts view models share (docs/07 §11.7 C1, C4, C5): reading the household as the
//! screens are to show it, the series a chart of recorded amounts draws, a removal
//! waiting for its confirmation, and the words for a scenario's dates.
//!
//! **Reading in the what-if mode.** The mode holds edits instead of applying them (C4), so the session's household
//! lacks them. A screen that lists the household's items reads a copy instead: the household as the session has it,
//! held in a session of its own with no data folder, with the held edits applied in order through the same operations.
//! Nothing that copy does reaches the session, its journal or a file. A held edit the copy refuses is named, and the
//! edits before it stay applied.

use super::data::{
    Boundary, ChangeRow, EventEdge, HouseholdData, HouseholdResult, Kinds, OfHousehold, WarningItem, Who, args,
};
use crate::format::{month_text, rate_trimmed};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::sentences::{Context, Raised, Said, said};
use crate::shell::errors::error_text;
use crate::shell::model::HeldEdit;
use crate::shell::results::{Month, read};
use crate::shell::warnings::ShellWarning;
use crate::shell::{Committed, ShellModel};
use retirecraft_ops::edit::LIST_KINDS;
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ops::{OpError, Session};
use serde_json::Value;
use std::collections::BTreeMap;

/// The household as a screen shows it, and the session to read more from: the shell's own, or in the what-if mode a
/// copy with the held edits applied.
#[derive(Clone)]
pub struct Reading {
    /// The session reads and removal previews go to.
    pub session: Session,
    /// The household.
    pub household: HouseholdData,
    /// In the what-if mode: how many held edits the copy has applied, and the first it refused, in words.
    pub what_if: Option<Replayed>,
}

/// The held edits of the what-if mode, as the copy took them.
#[derive(Clone, Debug, PartialEq)]
pub struct Replayed {
    /// How many it applied.
    pub applied: usize,
    /// The first it refused, in words, with the stable code.
    pub refused: Option<String>,
}

/// What a screen's view model last read: the household and generation, so it reads again exactly when the shell's
/// generation moves on (C4: screens re-request lazily, when next shown).
pub type Stamp = (String, u64, Option<String>);

/// The stamp of what the shell shows now: the open household, the generation and the current scenario.
pub fn stamp(shell: &ShellModel) -> Option<Stamp> {
    Some((shell.household()?.to_owned(), shell.generation(), shell.scenario().map(str::to_owned)))
}

/// Reads the open household as the screens are to show it.
///
/// # Errors
/// No household is open, or the household does not read.
pub fn read_household(shell: &ShellModel) -> Result<Reading, OpError> {
    let id = shell.household().ok_or_else(|| OpError::BadArgs(tr("no household is open").to_owned()))?;
    let get = |session: &Session| {
        retirecraft_ops::call(session, GET_HOUSEHOLD, args(&OfHousehold { household: id })).and_then(read::<Value>)
    };
    let raw = get(shell.session())?;
    if !shell.what_if() {
        let mut household: HouseholdResult = read(raw)?;
        (household.household.role_names, household.household.annuity_tax_free_share) = pack_words(shell.session(), id);
        return Ok(Reading { session: shell.session().clone(), household: household.household, what_if: None });
    }
    let copy = Session::without_store();
    let stored = raw.get(HOUSEHOLD_KEY).cloned().unwrap_or(Value::Null);
    copy.hold(serde_json::from_value(stored).map_err(|e| OpError::Internal(e.to_string()))?)?;
    let replayed = replay(&copy, shell.what_if_edits());
    let mut household: HouseholdResult = read(get(&copy)?)?;
    (household.household.role_names, household.household.annuity_tax_free_share) = pack_words(&copy, id);
    Ok(Reading { session: copy, household: household.household, what_if: Some(replayed) })
}

/// The pack's names for its account roles and whether it lets an annuity take a tax-free share, from `list_kinds`;
/// none and false when they can't be read, so the screens use their neutral words and offer no share (the Accounts
/// screen says separately that the pack's kinds could not be read).
fn pack_words(session: &Session, household: &str) -> (Vec<super::data::RoleName>, bool) {
    retirecraft_ops::call(session, LIST_KINDS, args(&OfHousehold { household }))
        .and_then(read::<Kinds>)
        .map(|kinds| (kinds.role_names, kinds.annuity_tax_free_share))
        .unwrap_or_default()
}

/// The key of the household in `get_household`'s result.
const HOUSEHOLD_KEY: &str = "household";

/// Applies `edits` in order to the copy in `session`, stopping at the first it refuses.
fn replay(session: &Session, edits: &[HeldEdit]) -> Replayed {
    let mut applied = 0;
    for (index, edit) in edits.iter().enumerate() {
        match retirecraft_ops::call(session, &edit.op, edit.args.clone()) {
            Ok(_) => applied += 1,
            Err(error) => {
                let refused = trf(
                    "What-if edit {n} ({op}) can't be applied, so this screen shows the edits before it: {reason} ({code})",
                    &[
                        ("n", &(index + 1).to_string()),
                        ("op", &edit.op),
                        ("reason", &tr_text(&error.to_string())),
                        ("code", error.code()),
                    ],
                );
                return Replayed { applied, refused: Some(refused) };
            }
        }
    }
    Replayed { applied, refused: None }
}

/// Sends an edit through the shell's one command path (C4, C5) and says what came of it, in words, for the screen to
/// announce: applied, or held by the what-if mode. A refusal is toasted by the shell; it comes back as `Err` with the
/// error's words, and the caller is to read its copy again, since the trial on the copy may have changed it.
///
/// The what-if mode holds an edit without trying it, so in that mode the edit is first tried on `reading`'s copy, which
/// has the held edits applied. One the copy refuses is not held: it comes back as `Err`, as in the normal mode, rather
/// than being held and then refused at every later replay (rule 15).
///
/// # Errors
/// The operation's refusal or failure, in words with its stable code.
pub fn commit(
    shell: &mut ShellModel,
    reading: Option<&Reading>,
    op: &str,
    args: Value,
    done: &str,
) -> Result<Outcome, String> {
    if shell.what_if()
        && let Some(copy) = reading.filter(|r| r.what_if.is_some()).map(|r| &r.session)
        && let Err(error) = retirecraft_ops::call(copy, op, args.clone())
    {
        shell.refused(&error);
        return Err(error_text(&error));
    }
    match shell.command(op, args) {
        Ok(Committed::Applied { warnings, fresh, .. }) => {
            let context = shell.screen_warning_context();
            Ok(Outcome { said: done.to_owned(), warnings, fresh, context })
        }
        Ok(Committed::Held(n)) => Ok(Outcome {
            said: trf("{done} Held as what-if edit {n}, not saved.", &[("done", done), ("n", &n.to_string())]),
            warnings: Vec::new(),
            fresh: Vec::new(),
            context: Context::default(),
        }),
        Err(error) => Err(error_text(&error)),
    }
}

/// What a committed edit came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// What to announce.
    pub said: String,
    /// The warnings its result carried.
    pub warnings: Vec<WarningItem>,
    /// Those of them the household's edit before did not return: the ones to announce.
    pub fresh: Vec<WarningItem>,
    /// What their sentences name, as the shell read it after the edit ([`ShellModel::screen_warning_context`]).
    pub context: Context,
}

impl Outcome {
    /// What to announce, in order: what the edit did, then each new warning in words, away from the focus as the
    /// notices at the top of the page are (rule 21).
    pub fn announcements(&self) -> Vec<String> {
        let warnings = self.fresh.iter().map(|w| warning_said(w, &self.context));
        std::iter::once(self.said.clone()).chain(warnings).collect()
    }
}

/// An ops warning as the shell's store keeps it.
pub fn shell_warning(warning: &WarningItem) -> ShellWarning {
    ShellWarning {
        code: warning.code.clone(),
        issue: false,
        tax_year: None,
        person: None,
        account: warning.account.clone(),
        path: warning.path.clone(),
        data: warning.data.clone().unwrap_or(Value::Null),
        message: Some(warning.message.clone()),
    }
}

/// What the sentences of a screen's warnings name: what the shell read for them ([`ShellModel::screen_warning_context`]),
/// with the currency and names of the household the screen read.
pub fn warning_context(shell: &mut ShellModel, reading: Option<&Reading>) -> Context {
    let mut context = shell.screen_warning_context();
    if let Some(reading) = reading {
        context.currency = Some(reading.household.currency.clone());
        context.add_names(&reading.household);
    }
    context
}

/// A new warning of an edit as it is announced: "Warning:" and its sentence. Its details line is not read out.
pub fn warning_said(warning: &WarningItem, context: &Context) -> String {
    trf("Warning: {warning}", &[("warning", &warning_text(warning, context).sentence)])
}

/// A warning in words ([`said`]): its sentence from the catalogue, its names and amounts from `context`, or else its
/// English message. Its code is never shown. Where in the household it points is the panel's to say, not a screen's.
pub fn warning_text(warning: &WarningItem, context: &Context) -> Said {
    let data = warning.data.clone().unwrap_or(Value::Null);
    let raised = Raised { code: &warning.code, data: &data, account: warning.account.as_deref(), context };
    said(&raised, Some(&warning.message), Vec::new())
}

/// A removal waiting for its confirmation (C5): what the operation's preview said it would do.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingRemoval {
    /// The removal operation.
    pub op: &'static str,
    /// The item's id.
    pub id: String,
    /// The item's name.
    pub name: String,
    /// What else the removal changes, in words.
    pub changes: Vec<String>,
    /// What the preview warns of, in words.
    pub warnings: Vec<Said>,
    /// Which question this is, counted by the screen: each asks afresh, whatever became of the one before.
    pub serial: u64,
}

impl PendingRemoval {
    /// The pending removal a preview describes.
    pub fn of(
        op: &'static str,
        id: &str,
        name: &str,
        changes: &[ChangeRow],
        warnings: &[WarningItem],
        scenarios: &BTreeMap<String, String>,
    ) -> Self {
        let changes = changes
            .iter()
            .map(|c| {
                let text = trf("{item}: {change}", &[("item", &tr_text(&c.item)), ("change", &tr_text(&c.change))]);
                match &c.scenario {
                    Some(id) => {
                        let scenario = scenarios.get(id).cloned().unwrap_or_else(|| id.clone());
                        trf("In {scenario}, {text}", &[("scenario", &scenario), ("text", &text)])
                    }
                    None => text,
                }
            })
            .collect();
        PendingRemoval {
            op,
            id: id.to_owned(),
            name: name.to_owned(),
            changes,
            // A removal's preview warns in the operations' own words, which the catalogue has no sentences for.
            warnings: warnings.iter().map(|w| warning_text(w, &Context::default())).collect(),
            serial: 0,
        }
    }
}

/// What one item recorded: an amount at each month it has one.
pub type Amounts = Vec<(Month, f64)>;

/// One item's name and what it recorded.
pub type Named = (String, Amounts);

/// A named group of items' recorded amounts, which a chart shows as one series.
pub type Group = (String, Vec<Named>);

/// Recorded amounts as series over the months they were recorded in, for a chart of balances or values over time (#538):
/// the months are spaced by date ([`Recorded::places`]), and an item first recorded after the first month is said to
/// start there ([`Recorded::starts`]) rather than drawn as growth. No amount is made up for a month before an item's
/// first record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recorded {
    /// The months anything was recorded in, oldest first.
    pub months: Vec<Month>,
    /// Each series: its name, and its value at each month, `NaN` before any of its items has one.
    pub series: Vec<(String, Vec<f64>)>,
    /// Each item first recorded after the first month, in the order of its month. Its series rises there because the
    /// item is first counted, not because anything grew; or, when no other item of its group was recorded before it,
    /// its series starts there.
    pub starts: Vec<Start>,
}

/// An item first recorded after a chart's first month (#538).
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    /// The item's name.
    pub name: String,
    /// The month it was first recorded, as an index into [`Recorded::months`].
    pub period: usize,
    /// The name of the group, and series, it counts in.
    pub group: String,
    /// Whether its group's series starts there, no other item of the group recorded before it: nothing rises.
    pub opens: bool,
}

impl Recorded {
    /// The series of `groups`, each a name and the named observations of each of its items. At each month an item
    /// counts at its latest amount recorded on or before it, and a group is the sum of its items that have one.
    pub fn of(groups: Vec<Group>) -> Recorded {
        let mut months: Vec<Month> = groups
            .iter()
            .flat_map(|(_, items)| items.iter().flat_map(|(_, amounts)| amounts.iter().map(|(m, _)| *m)))
            .collect();
        months.sort();
        months.dedup();
        let mut starts = Vec::new();
        for (group, items) in &groups {
            let firsts: Vec<Option<Month>> =
                items.iter().map(|(_, amounts)| amounts.iter().map(|(m, _)| *m).min()).collect();
            let opening = firsts.iter().flatten().min().copied();
            for ((name, _), first) in items.iter().zip(&firsts) {
                let Some(first) = *first else { continue };
                if let Some(period) = months.iter().position(|m| *m == first).filter(|at| *at > 0) {
                    let opens = opening == Some(first);
                    starts.push(Start { name: name.clone(), period, group: group.clone(), opens });
                }
            }
        }
        starts.sort_by_key(|s| s.period);
        let series = groups
            .into_iter()
            .map(|(name, items)| {
                let values = months
                    .iter()
                    .map(|month| {
                        let found: Vec<f64> =
                            items.iter().filter_map(|(_, amounts)| at_or_before(amounts, *month)).collect();
                        if found.is_empty() { f64::NAN } else { found.iter().sum() }
                    })
                    .collect();
                (name, values)
            })
            .collect();
        Recorded { months, series, starts }
    }

    /// The months as labels.
    pub fn labels(&self) -> Vec<String> {
        self.months.iter().map(|m| month_text(*m)).collect()
    }

    /// Where each month falls on the chart's axis, so the months are spaced by date ([`month_places`]).
    pub fn places(&self) -> Vec<f64> {
        month_places(&self.months)
    }
}

/// Where each of `months` falls on a chart's axis of time: the months since the first, so two months two years apart
/// lie twelve times as far apart as two a month apart. The one place every chart of dated months takes it from.
pub fn month_places(months: &[Month]) -> Vec<f64> {
    let count = |m: &Month| i64::from(m.year) * 12 + i64::from(m.month);
    let Some(first) = months.first().map(count) else { return Vec::new() };
    months.iter().map(|m| (count(m) - first) as f64).collect()
}

/// The amount recorded latest on or before `month`.
fn at_or_before(observations: &[(Month, f64)], month: Month) -> Option<f64> {
    observations.iter().filter(|(m, _)| *m <= month).max_by_key(|(m, _)| *m).map(|(_, v)| *v)
}

/// One dated item of a timeline chart: a point, or a bar when it has an end. Times are years on the chart's axis.
#[derive(Clone, Debug, PartialEq)]
pub struct Dated {
    /// What it is, in words.
    pub label: String,
    /// When it happens or starts.
    pub start: f64,
    /// When it ends; `None` for a point.
    pub end: Option<f64>,
    /// When, in words: what a readout and the table say.
    pub when: String,
}

impl Dated {
    /// A point named `label` at `start`, `when` in words.
    pub fn point(label: &str, start: f64, when: String) -> Dated {
        Dated { label: label.to_owned(), start, end: None, when }
    }
}

/// One row of a timeline chart: its name and its items.
#[derive(Clone, Debug, PartialEq)]
pub struct DatedRow {
    /// The row's name.
    pub label: String,
    /// Its items.
    pub items: Vec<Dated>,
}

/// An id for a new item from its name, that none of `taken` is: lower case letters, digits and dashes, with `-2`,
/// `-3`, … added while it is taken. A name with none of those gets a number alone.
pub fn new_id(name: &str, taken: &[&str]) -> String {
    let mut base = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
        } else if !base.ends_with('-') && !base.is_empty() {
            base.push('-');
        }
    }
    let base = base.trim_end_matches('-').to_owned();
    (1..=u32::MAX)
        .map(|n| match (base.is_empty(), n) {
            (true, n) => n.to_string(),
            (false, 1) => base.clone(),
            (false, n) => format!("{base}-{n}"),
        })
        .find(|id| !taken.contains(&id.as_str()))
        .unwrap_or_default()
}

/// A point in a scenario's plan in words, people named by `people`; one this build cannot read is said to be set in the
/// scenario.
pub fn boundary_text(boundary: &Value, people: &BTreeMap<String, String>) -> String {
    match serde_json::from_value::<Boundary>(boundary.clone()) {
        Ok(boundary) => boundary_words(&boundary, &Names::with_people(people.clone())),
        Err(_) => tr("a point set in the scenario").to_owned(),
    }
}

/// The names a point in a plan is written with, by id: people and dependants, debts, events and the pack's milestones
/// (by person and code). An id with no name is written as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// People and dependants.
    pub people: BTreeMap<String, String>,
    /// Debts.
    pub debts: BTreeMap<String, String>,
    /// Events.
    pub events: BTreeMap<String, String>,
    /// The pack's milestones, by person and code, in words.
    pub milestones: BTreeMap<(String, String), String>,
}

impl Names {
    fn of(map: &BTreeMap<String, String>, id: &str) -> String {
        map.get(id).cloned().unwrap_or_else(|| id.to_owned())
    }

    /// The names of `people` alone: a debt, an event or a milestone is written by its id.
    pub fn with_people(people: BTreeMap<String, String>) -> Names {
        Names { people, ..Names::default() }
    }

    /// A person's or dependant's name.
    pub fn person(&self, id: &str) -> String {
        Names::of(&self.people, id)
    }
}

/// A point in a scenario's plan in words, with the names in `names`.
pub fn boundary_words(boundary: &Boundary, names: &Names) -> String {
    let name = |id: &str| names.person(id);
    match boundary {
        Boundary::PlanStart => tr("the start of the plan").to_owned(),
        Boundary::PlanEnd => tr("the end of the plan").to_owned(),
        Boundary::Date(month) => month_text(*month),
        Boundary::AtRetirement(who) => trf("{person}'s retirement", &[("person", &name(who))]),
        Boundary::AtDeath(who) => trf("{person}'s death", &[("person", &name(who))]),
        Boundary::AtAge(Who::Person(who) | Who::Dependant(who), age) => {
            trf("{person} at age {age}", &[("person", &name(who)), ("age", &age.to_string())])
        }
        Boundary::BeforeDeath { who, months } => {
            trf("{months} months before {person}'s death", &[("months", &months.to_string()), ("person", &name(who))])
        }
        Boundary::Milestone { who, code } => match names.milestones.get(&(who.clone(), code.clone())) {
            Some(label) => trf("{person}: {milestone}", &[("person", &name(who)), ("milestone", label)]),
            None => trf("{person}'s milestone {code}", &[("person", &name(who)), ("code", code)]),
        },
        Boundary::DebtCleared(debt) => {
            trf("when the debt {debt} is cleared", &[("debt", &Names::of(&names.debts, debt))])
        }
        Boundary::Event { id, edge, offset_months } => {
            let event = Names::of(&names.events, id);
            let edge = match edge {
                EventEdge::Start => trf("the start of {event}", &[("event", &event)]),
                EventEdge::End => trf("the end of {event}", &[("event", &event)]),
            };
            let months = trn(u64::from(offset_months.unsigned_abs()), "{n} month", "{n} months");
            match offset_months.cmp(&0) {
                std::cmp::Ordering::Equal => edge,
                std::cmp::Ordering::Greater => trf("{months} after {edge}", &[("months", &months), ("edge", &edge)]),
                std::cmp::Ordering::Less => trf("{months} before {edge}", &[("months", &months), ("edge", &edge)]),
            }
        }
    }
}

/// The names of the household's people, by id.
pub fn people_names(household: &HouseholdData) -> BTreeMap<String, String> {
    household.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect()
}

/// The names of the household's scenarios, by id.
pub fn scenario_names(household: &HouseholdData) -> BTreeMap<String, String> {
    household.scenarios.iter().map(|s| (s.id.clone(), s.name.clone())).collect()
}

/// Owners and their shares in words: a name alone for one owner, else each name with its share.
pub fn owners_text(owners: &[(String, f64)], people: &BTreeMap<String, String>) -> String {
    let name = |id: &str| people.get(id).cloned().unwrap_or_else(|| id.to_owned());
    match owners {
        [(one, _)] => name(one),
        many => many
            .iter()
            .map(|(id, share)| trf("{person} ({share})", &[("person", &name(id)), ("share", &rate_trimmed(*share, 0))]))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// The owners a new item gets from a choice of owner: one person in full, or every person in equal shares when
/// `owner` is `None`.
pub fn owners_of(owner: Option<&str>, household: &HouseholdData) -> Vec<(String, f64)> {
    match owner {
        Some(id) => vec![(id.to_owned(), 1.0)],
        None => {
            let n = household.people.len().max(1) as f64;
            household.people.iter().map(|p| (p.id.clone(), 1.0 / n)).collect()
        }
    }
}
