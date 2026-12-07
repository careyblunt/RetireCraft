//! The removal cascade (docs/07 §5.2, §9.4). Removing a person, a dependant, an account, an entitlement, a debt, a
//! property, a stream or an event also takes out what refers to it, in the same write, so no scenario is left unable to
//! project. [`remove`] does both the preview and the removal: it changes the household it is given and lists what it
//! changed, so a preview (run on a copy) and the confirmed removal cannot differ.
//!
//! What a reference becomes:
//! - a boundary that names the removed item (`AtRetirement(sam)`, a milestone of a removed person, `DebtCleared`, an
//!   event anchor) does not remove the thing it times: a stream, event, contribution, move, annuity purchase,
//!   conversion, stress test, drawdown phase or override keeps its timing, fixed at the month the boundary resolves to
//!   today in the scenario it belongs to (the preview says "fixed at YYYY-MM"). A shared event is read in the first
//!   scenario, and each other scenario whose month differs gets an override that keeps its own. The months come from
//!   the household as it is when the edit runs ([`Dates`]), never from an earlier read. If a month cannot be worked
//!   out, or a scenario cannot be prepared, the removal is refused (`invalid_plan`, with that scenario's issues): nothing
//!   is deleted to get round it. The one exception is an optional timing, the surplus rule's start, a withdrawal-rate
//!   measure's end and an override's start or end: it is cleared when no month can be found for it;
//! - an item is removed only when the removed thing is its subject: a stream owned by a removed person, an annuity
//!   purchase from a removed account, a conversion from or to it, an effect that needs it, an event left with no
//!   effects. Removing a stream or an event removes what is the subject of it in turn, in the scenario it belonged to;
//! - an optional reference is cleared: an event's `about` and an effect's `counterparty`, the account an outgoing
//!   payment leaves from (it then leaves through the drawdown order), an annuity's survivor, the person or the account a
//!   conversion or a phase names, a drawdown stack entry for the account, the reinvest account;
//! - a policy of the removed person, account or entitlement is dropped;
//! - a shared event that scales a removed stream is switched off in that stream's scenario, since the other scenarios
//!   may still have a stream of that id;
//! - a co-owner's share of a debt or a property passes to the other owners in proportion.
//!
//! What the cascade does not touch: an account or an entitlement owned by a removed person, and a debt or a property
//! that person owns alone. They have no owner left, so the removal is refused (`invalid_plan`) until they are removed
//! or given to someone else.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

use retirecraft_core::Issue;
use retirecraft_core::YearMonth;
use retirecraft_core::model::drawdown::{DrawdownPolicy, PhaseRule, PhaseStart, StackSource};
use retirecraft_core::model::event::{Effect, Event, EventEnd, EventOverride};
use retirecraft_core::model::household::{Household, Scenario, apply_override};
use retirecraft_core::model::policy::ConversionRule;
use retirecraft_core::model::stream::{StreamBoundary, StreamDirection, Who};
use retirecraft_core::returns::StressStart;
use retirecraft_core::spending::{GuardrailMeasure, SpendingRule};
use serde::Serialize;

use crate::error::OpError;
use crate::queries::{Figs, Need, Prepared, prepare_in};
use crate::scenarios::no_scenario;

/// What is being removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Person(String),
    Dependant(String),
    Account(String),
    Entitlement(String),
    Liability(String),
    Property(String),
    /// A stream of one scenario.
    Stream {
        scenario: String,
        id: String,
    },
    /// A shared event (`scenario` is `None`) or an event of one scenario.
    Event {
        scenario: Option<String>,
        id: String,
    },
    /// A property that an event removed with the event would have bought: in one scenario, or (`None`) in the shared
    /// events and every scenario that does not buy it itself.
    PlannedProperty {
        scope: Option<String>,
        id: String,
    },
    /// A loan that an event removed with the event would have started; scoped as [`Target::PlannedProperty`].
    PlannedLoan {
        scope: Option<String>,
        id: String,
    },
}

impl Target {
    pub(crate) fn what(&self) -> &'static str {
        match self {
            Target::Person(_) => "person",
            Target::Dependant(_) => "dependant",
            Target::Account(_) => "account",
            Target::Entitlement(_) => "entitlement",
            Target::Liability(_) | Target::PlannedLoan { .. } => "debt",
            Target::Property(_) | Target::PlannedProperty { .. } => "property",
            Target::Stream { .. } => "stream",
            Target::Event { .. } => "event",
        }
    }

    pub(crate) fn id(&self) -> &str {
        match self {
            Target::Person(id)
            | Target::Dependant(id)
            | Target::Account(id)
            | Target::Entitlement(id)
            | Target::Liability(id)
            | Target::Property(id)
            | Target::Stream { id, .. }
            | Target::Event { id, .. }
            | Target::PlannedProperty { id, .. }
            | Target::PlannedLoan { id, .. } => id,
        }
    }

    /// Whether a boundary is anchored to the removed item.
    fn boundary(&self, b: &StreamBoundary) -> bool {
        match (self, b) {
            (
                Target::Person(p),
                StreamBoundary::AtRetirement(id)
                | StreamBoundary::AtDeath(id)
                | StreamBoundary::BeforeDeath { who: id, .. }
                | StreamBoundary::Milestone { who: id, .. },
            ) => p == id,
            (Target::Person(p), StreamBoundary::AtAge(Who::Person(id), _)) => p == id,
            (Target::Dependant(d), StreamBoundary::AtAge(Who::Dependant(id), _)) => d == id,
            (_, StreamBoundary::DebtCleared(id)) => self.liability(id),
            (Target::Event { id: e, .. }, StreamBoundary::Event { id, .. }) => e == id,
            _ => false,
        }
    }

    fn who(&self, w: &Who) -> bool {
        match (self, w) {
            (Target::Person(p), Who::Person(id)) | (Target::Dependant(p), Who::Dependant(id)) => p == id,
            _ => false,
        }
    }

    fn person(&self, id: &str) -> bool {
        matches!(self, Target::Person(p) if p == id)
    }

    fn account(&self, id: &str) -> bool {
        matches!(self, Target::Account(a) if a == id)
    }

    fn liability(&self, id: &str) -> bool {
        matches!(self, Target::Liability(l) | Target::PlannedLoan { id: l, .. } if l == id)
    }

    fn property(&self, id: &str) -> bool {
        matches!(self, Target::Property(p) | Target::PlannedProperty { id: p, .. } if p == id)
    }

    /// The one scenario a target is confined to, if it is.
    fn only(&self) -> Option<&str> {
        match self {
            Target::Stream { scenario, .. } | Target::Event { scenario: Some(scenario), .. } => Some(scenario),
            Target::PlannedProperty { scope: Some(scope), .. } | Target::PlannedLoan { scope: Some(scope), .. } => {
                Some(scope)
            }
            _ => None,
        }
    }
}

/// One thing the removal changes besides the item itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The scenario it is in; `None` for the household's own.
    pub scenario: Option<String>,
    /// What changes, such as `stream "pay"`.
    pub item: String,
    /// How, and why.
    pub change: String,
}

/// What a month lookup came to.
enum Month {
    Found(YearMonth),
    /// The scenario cannot be prepared: its issues.
    Unprepared(Vec<Issue>),
    /// The scenario is fine but the boundary has no month.
    NotFound(Issue),
}

/// The months boundaries resolve to, in each scenario, for fixing a boundary that names a removed item. Built from the
/// household the edit is given, before the edit changes it, so the months are those of that very state; a scenario is
/// prepared when a boundary first needs it.
pub(crate) struct Dates<'a> {
    household: Household,
    figs: &'a Result<Figs, OpError>,
    prepared: RefCell<BTreeMap<String, Result<Prepared, Vec<Issue>>>>,
    refused: RefCell<Vec<Issue>>,
}

fn issues_of(e: &OpError) -> Vec<Issue> {
    match e {
        OpError::Invalid(issues) => issues.clone(),
        other => vec![Issue {
            code: "cannot_prepare".to_owned(),
            path: String::new(),
            message: other.to_string(),
            citation: None,
        }],
    }
}

impl<'a> Dates<'a> {
    /// The dates of `h` as it is now, with the figures of its pack (loaded under the writer lock, with the edit).
    pub(crate) fn from(h: &Household, figs: &'a Result<Figs, OpError>) -> Self {
        Dates { household: h.clone(), figs, prepared: RefCell::default(), refused: RefCell::default() }
    }

    fn month(&self, scenario: &str, b: &StreamBoundary) -> Month {
        let mut cache = self.prepared.borrow_mut();
        let made = cache.entry(scenario.to_owned()).or_insert_with(|| match self.figs {
            Err(e) => Err(issues_of(e)),
            Ok(figs) => prepare_in(&self.household, scenario, figs, Need::Dates).map_err(|e| issues_of(&e)),
        });
        match made {
            Ok(p) => match p.run.timeline().resolve(p.run.plan(), b) {
                Ok(m) => Month::Found(m),
                Err(issue) => Month::NotFound(issue),
            },
            Err(issues) => Month::Unprepared(issues.clone()),
        }
    }

    fn refuse(&self, issues: Vec<Issue>, scenario: &str) {
        let mut refused = self.refused.borrow_mut();
        for issue in issues {
            let path = format!("scenarios[{scenario}] {}", issue.path).trim_end().to_owned();
            let issue = Issue { path, ..issue };
            if !refused.contains(&issue) {
                refused.push(issue);
            }
        }
    }

    /// The month `b` resolves to in `scenario`; if it has none, the removal is refused and this is `None`.
    fn require(&self, scenario: &str, b: &StreamBoundary) -> Option<YearMonth> {
        match self.month(scenario, b) {
            Month::Found(m) => Some(m),
            Month::Unprepared(issues) => {
                let issues = if issues.is_empty() { vec![no_month(scenario)] } else { issues };
                self.refuse(issues, scenario);
                None
            }
            Month::NotFound(issue) => {
                self.refuse(vec![issue], scenario);
                None
            }
        }
    }
}

fn no_month(scenario: &str) -> Issue {
    Issue {
        code: "scenario_not_found".to_owned(),
        path: String::new(),
        message: format!("There is no scenario \"{scenario}\" to work the date out in."),
        citation: None,
    }
}

fn when(m: YearMonth) -> String {
    format!("{:04}-{:02}", m.year, m.month)
}

/// Where a boundary is read from and where a change is listed.
struct Ctx<'a> {
    t: &'a Target,
    dates: &'a Dates<'a>,
    /// The scenario boundaries resolve in.
    scenario: &'a str,
    /// The scenario a change is listed under; `None` for the household's own.
    at: Option<&'a str>,
}

impl Ctx<'_> {
    /// Fixes `b` at the month it resolves to today, if it names the removed item, and says so. A month that cannot be
    /// found refuses the removal.
    fn pin(&self, log: &mut Vec<Change>, b: &mut StreamBoundary, item: &str, field: &str) {
        if self.t.boundary(b)
            && let Some(m) = self.dates.require(self.scenario, b)
        {
            *b = StreamBoundary::Date(m);
            note(log, self.at, item.to_owned(), &format!("{field} fixed at {}", when(m)));
        }
    }

    /// As [`Ctx::pin`] for an optional timing: cleared when its scenario is fine but it has no month.
    fn pin_optional(&self, log: &mut Vec<Change>, b: &mut Option<StreamBoundary>, item: &str, field: &str) {
        let Some(boundary) = b else { return };
        if !self.t.boundary(boundary) {
            return;
        }
        match self.dates.month(self.scenario, boundary) {
            Month::Found(m) => {
                *boundary = StreamBoundary::Date(m);
                note(log, self.at, item.to_owned(), &format!("{field} fixed at {}", when(m)));
            }
            Month::Unprepared(issues) => {
                let issues = if issues.is_empty() { vec![no_month(self.scenario)] } else { issues };
                self.dates.refuse(issues, self.scenario);
            }
            Month::NotFound(_) => {
                *b = None;
                note(log, self.at, item.to_owned(), &format!("{field} cleared: no month could be worked out for it"));
            }
        }
    }
}

#[derive(Default)]
struct Out {
    log: Vec<Change>,
    queue: VecDeque<Target>,
    /// Events removed, with the scenario they were in (`None`: shared), whose planned properties and loans are still to
    /// be queued.
    planned: Vec<(Option<String>, Event)>,
}

struct Run<'a> {
    h: &'a mut Household,
    dates: &'a Dates<'a>,
    out: Out,
}

/// What a person still owns, for the refusal: it must be removed or reassigned first.
fn owned_by(h: &Household, person: &str) -> Vec<Issue> {
    let issue = |code: &str, path: String, what: &str, id: &str| Issue {
        code: code.to_owned(),
        path,
        message: format!("The {what} \"{id}\" is owned by \"{person}\": remove or reassign it first."),
        citation: None,
    };
    let mut found = Vec::new();
    for (i, a) in h.accounts.iter().enumerate().filter(|(_, a)| a.owner == person) {
        found.push(issue("unknown_reference", format!("accounts[{i}].owner"), "account", &a.id));
    }
    for (i, e) in h.entitlements.iter().enumerate().filter(|(_, e)| e.owner == person) {
        found.push(issue("unknown_reference", format!("entitlements[{i}].owner"), "entitlement", &e.id));
    }
    for (i, l) in h.liabilities.iter().enumerate() {
        if l.owners.iter().all(|(p, _)| p == person) && l.owners.iter().any(|(p, _)| p == person) {
            found.push(issue("shares_not_one", format!("liabilities[{i}].owners"), "debt", &l.id));
        }
    }
    for (i, p) in h.properties.iter().enumerate() {
        if p.owners.iter().all(|(o, _)| o == person) && p.owners.iter().any(|(o, _)| o == person) {
            found.push(issue("shares_not_one", format!("properties[{i}].owners"), "property", &p.id));
        }
    }
    found
}

/// Removes `target` from `h` and everything that refers to it, as the module comment says, and lists what it changed
/// besides `target` itself. `dates` fixes the boundaries that name the removed item and is built from `h` as it is
/// when this is called.
///
/// # Errors
/// [`OpError::BadArgs`] when there is no such item, [`OpError::NoScenario`] when its scenario is missing, and
/// [`OpError::Invalid`] when the removal would leave something owned by no one or a date cannot be fixed.
pub(crate) fn remove(h: &mut Household, target: Target, dates: &Dates<'_>) -> Result<Vec<Change>, OpError> {
    if let Target::Person(id) = &target {
        let found = owned_by(h, id);
        if !found.is_empty() && h.people.iter().any(|p| &p.id == id) {
            return Err(OpError::Invalid(found));
        }
    }
    let mut event = None;
    let mut missing = None;
    let found = match &target {
        Target::Person(id) => take(&mut h.people, id, |x| &x.id).is_some(),
        Target::Dependant(id) => take(&mut h.dependants, id, |x| &x.id).is_some(),
        Target::Account(id) => take(&mut h.accounts, id, |x| &x.id).is_some(),
        Target::Entitlement(id) => take(&mut h.entitlements, id, |x| &x.id).is_some(),
        Target::Liability(id) => take(&mut h.liabilities, id, |x| &x.id).is_some(),
        Target::Property(id) => take(&mut h.properties, id, |x| &x.id).is_some(),
        Target::Stream { scenario, id } => match h.scenarios.iter_mut().find(|s| &s.id == scenario) {
            Some(s) => take(&mut s.streams, id, |x| &x.id).is_some(),
            None => {
                missing = Some(scenario.clone());
                false
            }
        },
        Target::Event { scenario: None, id } => {
            event = take(&mut h.events, id, |x| &x.id);
            event.is_some()
        }
        Target::Event { scenario: Some(scenario), id } => match h.scenarios.iter_mut().find(|s| &s.id == scenario) {
            Some(s) => {
                event = take(&mut s.events, id, |x| &x.id);
                event.is_some()
            }
            None => {
                missing = Some(scenario.clone());
                false
            }
        },
        Target::PlannedProperty { .. } | Target::PlannedLoan { .. } => false,
    };
    if let Some(scenario) = missing {
        return Err(no_scenario(h, &scenario));
    }
    if !found {
        return Err(OpError::BadArgs(format!("there is no {} with the id {:?}", target.what(), target.id())));
    }
    let scope = match &target {
        Target::Event { scenario, .. } => scenario.clone(),
        _ => None,
    };
    let mut run = Run { h, dates, out: Out::default() };
    if let Some(event) = event {
        run.out.planned.push((scope, event));
    }
    run.planned();
    run.out.queue.push_back(target);
    while let Some(next) = run.out.queue.pop_front() {
        run.sweep(&next);
    }
    let refused = std::mem::take(&mut *dates.refused.borrow_mut());
    if !refused.is_empty() {
        return Err(OpError::Invalid(refused));
    }
    Ok(run.out.log)
}

fn take<T>(list: &mut Vec<T>, id: &str, id_of: impl Fn(&T) -> &String) -> Option<T> {
    let at = list.iter().position(|x| id_of(x) == id)?;
    Some(list.remove(at))
}

/// Takes `who` out of a list of owners; the others share its part in proportion.
fn drop_owner(owners: &mut Vec<(String, f64)>, who: &Target) -> bool {
    let before = owners.len();
    let Some(gone) = owners.iter().find(|(p, _)| who.person(p)).map(|(_, share)| *share) else {
        return false;
    };
    owners.retain(|(p, _)| !who.person(p));
    let left: f64 = owners.iter().map(|(_, s)| *s).sum();
    if !owners.is_empty() && left > 0.0 {
        for (_, share) in owners.iter_mut() {
            *share += gone * (*share / left);
        }
    }
    owners.len() != before
}

fn note(log: &mut Vec<Change>, scenario: Option<&str>, item: String, change: &str) {
    log.push(Change { scenario: scenario.map(str::to_owned), item, change: change.to_owned() });
}

/// What a scenario other than the first needs so that a shared event keeps its own timing there: the month its start
/// and its end (when it ends at a boundary) resolve to in that scenario.
struct OwnTiming {
    scenario: String,
    event: String,
    start: Option<YearMonth>,
    end: Option<YearMonth>,
}

/// Whether an event buys the property or starts the loan the target is.
fn buys_here(e: &Event, t: &Target) -> bool {
    e.effects.iter().any(|effect| match (effect, t) {
        (Effect::BuyProperty { property, .. }, Target::PlannedProperty { id, .. }) => &property.id == id,
        (Effect::BuyProperty { loan: Some(loan), .. }, Target::PlannedLoan { id, .. }) => &loan.id == id,
        _ => false,
    })
}

/// Whether the scenario buys the property or starts the loan the target is: with its own events (a detached copy
/// among them), or with a shared event it has not switched off.
fn buys(shared: &[Event], s: &Scenario, t: &Target) -> bool {
    s.events.iter().any(|e| buys_here(e, t))
        || shared.iter().any(|e| buys_here(e, t) && s.event_overrides.get(&e.id).and_then(|o| o.enabled) != Some(false))
}

/// Whether a shared event sells or overpays what the target is.
fn refers(e: &Event, t: &Target) -> bool {
    e.effects.iter().any(|effect| match effect {
        Effect::SellProperty { property, .. } => t.property(property),
        Effect::Overpay { liability, .. } => t.liability(liability),
        _ => false,
    })
}

impl Run<'_> {
    /// Events removed take the properties and loans they would have created with them: whatever refers to those goes
    /// too, in the scope the event was in.
    fn planned(&mut self) {
        for (scope, event) in std::mem::take(&mut self.out.planned) {
            for effect in &event.effects {
                if let Effect::BuyProperty { property, loan, .. } = effect {
                    self.out.queue.push_back(Target::PlannedProperty { scope: scope.clone(), id: property.id.clone() });
                    if let Some(loan) = loan {
                        self.out.queue.push_back(Target::PlannedLoan { scope: scope.clone(), id: loan.id.clone() });
                    }
                }
            }
        }
    }

    fn sweep(&mut self, t: &Target) {
        // Facts of the household.
        for l in &mut self.h.liabilities {
            if drop_owner(&mut l.owners, t) {
                note(&mut self.out.log, None, format!("debt {:?}", l.id), "owner removed; the others share its part");
            }
            if matches!(t, Target::Property(p) if l.secured_on.as_deref() == Some(p.as_str())) {
                l.secured_on = None;
                note(&mut self.out.log, None, format!("debt {:?}", l.id), "no longer secured on the removed property");
            }
        }
        for p in &mut self.h.properties {
            if drop_owner(&mut p.owners, t) {
                note(
                    &mut self.out.log,
                    None,
                    format!("property {:?}", p.id),
                    "owner removed; the others share its part",
                );
            }
        }
        // Shared events can name a person, a dependant, an account, a debt, a property or another shared event. They
        // cannot name a scenario's stream or event, or what one scenario's event plans. Their timing is read in the
        // first scenario; each other scenario whose month differs gets an override that keeps its own.
        let first = self.h.scenarios.first().map(|s| s.id.clone()).unwrap_or_default();
        let ids: Vec<String> = self.h.scenarios.iter().map(|s| s.id.clone()).collect();
        let mut own = Vec::new();
        let planned = matches!(t, Target::PlannedProperty { .. } | Target::PlannedLoan { .. });
        let others_buy = planned && t.only().is_none() && self.h.scenarios.iter().any(|s| buys(&self.h.events, s, t));
        // A planned property or loan that a scenario still buys with its own copy of the purchase keeps what shared
        // events do with it, there: the scenario takes its own copy of each such event and switches the shared one off,
        // as `detach_event` does, before the shared events lose what they do with it.
        if others_buy {
            let shared = self.h.events.clone();
            for s in &mut self.h.scenarios {
                if !buys(&shared, s, t) {
                    continue;
                }
                for e in shared.iter().filter(|e| refers(e, t)) {
                    let over = s.event_overrides.get(&e.id).cloned().unwrap_or_default();
                    if over.enabled == Some(false) || s.events.iter().any(|x| x.id == e.id) {
                        continue;
                    }
                    s.events.push(apply_override(e, &over).unwrap_or_else(|| e.clone()));
                    s.event_overrides
                        .insert(e.id.clone(), EventOverride { enabled: Some(false), ..EventOverride::default() });
                    note(
                        &mut self.out.log,
                        Some(&s.id),
                        format!("event {:?}", e.id),
                        &format!("copied into this scenario, which still buys the removed {}", t.what()),
                    );
                }
            }
        }
        if t.only().is_none() {
            let ctx = Ctx { t, dates: self.dates, scenario: &first, at: None };
            let mut at = 0;
            while at < self.h.events.len() {
                let Some(event) = self.h.events.get_mut(at) else { break };
                let (was_start, was_end) = (event.start.clone(), event.end.clone());
                if event_fate(&ctx, event, true, &mut self.out.log) {
                    let gone = self.h.events.remove(at);
                    self.out.queue.push_back(Target::Event { scenario: None, id: gone.id.clone() });
                    self.out.planned.push((None, gone));
                    continue;
                }
                let end_boundary = match &was_end {
                    Some(EventEnd::Until(b)) => Some(b.clone()),
                    _ => None,
                };
                let start_hit = t.boundary(&was_start);
                let end_hit = end_boundary.as_ref().is_some_and(|b| t.boundary(b));
                if start_hit || end_hit {
                    for id in ids.iter().filter(|id| **id != first) {
                        let start = if start_hit { self.dates.require(id, &was_start) } else { None };
                        let end = match &end_boundary {
                            Some(b) if end_hit => self.dates.require(id, b),
                            _ => None,
                        };
                        own.push(OwnTiming { scenario: id.clone(), event: event.id.clone(), start, end });
                    }
                }
                at += 1;
            }
        }

        // Each scenario, or the one the target is in.
        let only = t.only();
        let shared_scaling: Vec<(String, String)> = self
            .h
            .events
            .iter()
            .flat_map(|e| {
                e.effects.iter().filter_map(|x| match x {
                    Effect::ScaleStream { stream, .. } => Some((e.id.clone(), stream.clone())),
                    _ => None,
                })
            })
            .collect();
        let shared_events = self.h.events.clone();
        let shared_dates: Vec<(String, Option<YearMonth>, Option<YearMonth>)> = self
            .h
            .events
            .iter()
            .map(|e| {
                let end = match &e.end {
                    Some(EventEnd::Until(StreamBoundary::Date(m))) => Some(*m),
                    _ => None,
                };
                let start = match &e.start {
                    StreamBoundary::Date(m) => Some(*m),
                    _ => None,
                };
                (e.id.clone(), start, end)
            })
            .collect();
        for s in &mut self.h.scenarios {
            if only.is_some_and(|only| only != s.id) {
                continue;
            }
            // The timing a shared event keeps in this scenario comes first: it does not depend on what follows, not even
            // on whether the scenario still buys the property or starts the loan (#333).
            for timing in own.iter().filter(|o| o.scenario == s.id) {
                let base = shared_dates.iter().find(|(id, _, _)| *id == timing.event);
                let over = s.event_overrides.entry(timing.event.clone()).or_default();
                if let (Some(m), Some((_, base, _))) = (timing.start, base)
                    && *base != Some(m)
                    && over.start.is_none()
                {
                    over.start = Some(StreamBoundary::Date(m));
                    note(
                        &mut self.out.log,
                        Some(&s.id),
                        format!("override of shared event {:?}", timing.event),
                        &format!("start fixed at {} here, where it differs", when(m)),
                    );
                }
                if let (Some(m), Some((_, _, base))) = (timing.end, base)
                    && *base != Some(m)
                    && over.end.is_none()
                {
                    over.end = Some(EventEnd::Until(StreamBoundary::Date(m)));
                    note(
                        &mut self.out.log,
                        Some(&s.id),
                        format!("override of shared event {:?}", timing.event),
                        &format!("end fixed at {} here, where it differs", when(m)),
                    );
                }
                if *over == EventOverride::default() {
                    s.event_overrides.remove(&timing.event);
                }
            }
            // A scenario that buys the property or starts the loan itself keeps its own references to it.
            if planned && buys(&shared_events, s, t) {
                continue;
            }
            if let Target::Event { scenario: None, id } = t {
                if s.event_overrides.remove(id).is_some() {
                    note(&mut self.out.log, Some(&s.id), format!("override of shared event {id:?}"), "removed");
                }
                // A scenario with its own copy of the event (detached) means that copy by the id.
                if s.events.iter().any(|e| &e.id == id) {
                    continue;
                }
            }
            scenario(s, t, &shared_scaling, &mut self.out, self.dates);
        }
        self.planned();
    }
}

/// Strips `t` from one event. Returns whether the whole event goes: only when no effect is left.
fn event_fate(ctx: &Ctx<'_>, e: &mut Event, shared: bool, log: &mut Vec<Change>) -> bool {
    let t = ctx.t;
    let item = format!("event {:?}", e.id);
    if e.about.as_ref().is_some_and(|w| t.who(w)) {
        e.about = None;
        note(log, ctx.at, item.clone(), "about cleared");
    }
    ctx.pin(log, &mut e.start, &item, "start");
    if let Some(EventEnd::Until(b)) = &mut e.end {
        ctx.pin(log, b, &item, "end");
    }
    let had = e.effects.len();
    let mut dropped = Vec::new();
    e.effects.retain_mut(|effect| {
        let keep = effect_keeps(t, effect, shared, &mut dropped);
        if !keep {
            dropped.push("an effect that needs the removed item removed".to_owned());
        }
        keep
    });
    for what in dropped {
        note(log, ctx.at, item.clone(), &what);
    }
    if had > 0 && e.effects.is_empty() {
        note(log, ctx.at, item, "removed: no effects left");
        return true;
    }
    false
}

/// Strips `t` from one effect. Returns whether the effect stays; what it cleared goes to `cleared`.
fn effect_keeps(t: &Target, effect: &mut Effect, shared: bool, cleared: &mut Vec<String>) -> bool {
    match effect {
        Effect::Flow { counterparty, .. } => {
            if counterparty.as_ref().is_some_and(|w| t.who(w)) {
                *counterparty = None;
                cleared.push("counterparty cleared".to_owned());
            }
            true
        }
        Effect::LumpSum { direction, account, counterparty, .. } => {
            if counterparty.as_ref().is_some_and(|w| t.who(w)) {
                *counterparty = None;
                cleared.push("counterparty cleared".to_owned());
            }
            if account.as_deref().is_some_and(|a| t.account(a)) {
                if *direction == StreamDirection::Expense {
                    *account = None;
                    cleared.push("account cleared: it is paid through the drawdown order".to_owned());
                } else {
                    return false;
                }
            }
            true
        }
        Effect::ScaleStream { stream, .. } => !(!shared && matches!(t, Target::Stream { id, .. } if id == stream)),
        Effect::ScaleContribution { account, .. } => !t.account(account),
        Effect::Overpay { liability, from, .. } => {
            if t.liability(liability) {
                return false;
            }
            if from.as_deref().is_some_and(|a| t.account(a)) {
                *from = None;
                cleared.push("account cleared: it is paid through the drawdown order".to_owned());
            }
            true
        }
        Effect::SellProperty { property, proceeds_to, .. } => !(t.property(property) || t.account(proceeds_to)),
        Effect::BuyProperty { property, from, .. } => {
            if from.as_deref().is_some_and(|a| t.account(a)) {
                *from = None;
                cleared.push("account cleared: it is paid through the drawdown order".to_owned());
            }
            if drop_owner(&mut property.owners, t) {
                cleared.push("owner removed; the others share its part".to_owned());
            }
            true
        }
    }
}

fn scenario(s: &mut Scenario, t: &Target, shared_scaling: &[(String, String)], out: &mut Out, dates: &Dates<'_>) {
    let sid = Some(s.id.clone());
    let at = sid.as_deref();
    let name = s.id.clone();
    let ctx = Ctx { t, dates, scenario: &name, at };
    let (log, queue, planned) = (&mut out.log, &mut out.queue, &mut out.planned);
    // Policies.
    let had = match t {
        Target::Person(id) => s.people.remove(id).is_some().then_some("person"),
        Target::Account(id) => s.accounts.remove(id).is_some().then_some("account"),
        Target::Entitlement(id) => s.entitlements.remove(id).is_some().then_some("entitlement"),
        _ => None,
    };
    if let Some(what) = had {
        note(log, at, format!("policy for {what} {:?}", t.id()), "removed");
    }
    // Streams: one that belongs to the removed person goes; one timed by the removed item keeps its timing.
    let mut at_stream = 0;
    while at_stream < s.streams.len() {
        let Some(x) = s.streams.get_mut(at_stream) else { break };
        let item = format!("stream {:?}", x.id);
        if matches!(t, Target::Person(p) if x.owner.as_deref() == Some(p.as_str())) {
            note(log, at, item, "removed: it belongs to the removed person");
            queue.push_back(Target::Stream { scenario: s.id.clone(), id: x.id.clone() });
            s.streams.remove(at_stream);
        } else {
            ctx.pin(log, &mut x.start, &item, "start");
            ctx.pin(log, &mut x.end, &item, "end");
            at_stream += 1;
        }
    }
    // A shared event that scales a stream that is going: off in this scenario.
    if let Target::Stream { id, .. } = t {
        for (event, stream) in shared_scaling {
            if stream == id {
                let over = s.event_overrides.entry(event.clone()).or_default();
                if over.enabled != Some(false) {
                    over.enabled = Some(false);
                    note(
                        log,
                        at,
                        format!("shared event {event:?}"),
                        "switched off in this scenario: it scales the removed stream",
                    );
                }
            }
        }
    }
    // The scenario's own events.
    let mut i = 0;
    while i < s.events.len() {
        let Some(event) = s.events.get_mut(i) else { break };
        if event_fate(&ctx, event, false, log) {
            let gone = s.events.remove(i);
            queue.push_back(Target::Event { scenario: Some(s.id.clone()), id: gone.id.clone() });
            planned.push((Some(s.id.clone()), gone));
        } else {
            i += 1;
        }
    }
    // Overrides: a start or an end that names the removed item is fixed, or cleared when no month can be found.
    for (id, over) in &mut s.event_overrides {
        let item = format!("override of shared event {id:?}");
        ctx.pin_optional(log, &mut over.start, &item, "start");
        let mut end = match over.end.take() {
            Some(EventEnd::Until(b)) => Some(b),
            other => {
                over.end = other;
                None
            }
        };
        if end.is_some() {
            ctx.pin_optional(log, &mut end, &item, "end");
            over.end = end.map(EventEnd::Until);
        }
    }
    // Assumptions.
    ctx.pin_optional(log, &mut s.assumptions.sweep_surplus_from, "assumptions", "surplus rule's start");
    if s.assumptions.reinvest_into.as_deref().is_some_and(|a| t.account(a)) {
        s.assumptions.reinvest_into = None;
        note(log, at, "assumptions".to_owned(), "reinvest account cleared");
    }
    // Drawdown: a phase that starts at the removed item keeps its start.
    if let DrawdownPolicy::Phased(phases) = &mut s.drawdown {
        for phase in phases {
            let item = format!("drawdown phase {:?}", phase.id);
            if let PhaseStart::Boundary(b) = &mut phase.start {
                ctx.pin(log, b, &item, "start");
            }
            if let PhaseRule::FillTarget { person, .. } = &mut phase.rule
                && person.as_deref().is_some_and(|p| t.person(p))
            {
                *person = None;
                note(log, at, item.clone(), "person cleared: it fills for the household");
            }
            let before = phase.stack.len();
            phase.stack.retain(|e| !matches!(&e.source, StackSource::Account(a) if t.account(a)));
            if phase.stack.len() != before {
                note(log, at, item, "account removed from its stack");
            }
        }
    }
    // Moves keep their date.
    for (n, m) in s.moves.iter_mut().enumerate() {
        ctx.pin(log, &mut m.from, &format!("move #{} to {:?}", n + 1, m.region), "date");
    }
    // An annuity purchase from the account and a conversion from or to it go, since the account is their subject.
    for (n, mut a) in std::mem::take(&mut s.annuities).into_iter().enumerate() {
        let item = format!("annuity purchase #{} from {:?}", n + 1, a.from);
        if t.account(&a.from) {
            note(log, at, item, "removed: it is from the removed account");
            continue;
        }
        ctx.pin(log, &mut a.when, &item, "date");
        if a.survivor.as_ref().is_some_and(|(p, _)| t.person(p)) {
            a.survivor = None;
            note(log, at, item, "survivor cleared");
        }
        s.annuities.push(a);
    }
    for (n, mut c) in std::mem::take(&mut s.conversions).into_iter().enumerate() {
        let item = format!("conversion #{} from {:?} to {:?}", n + 1, c.from, c.to);
        if t.account(&c.from) || t.account(&c.to) {
            note(log, at, item, "removed: it is from or to the removed account");
            continue;
        }
        ctx.pin(log, &mut c.start, &item, "start");
        ctx.pin(log, &mut c.end, &item, "end");
        if c.pay_tax_from.as_deref().is_some_and(|a| t.account(a)) {
            c.pay_tax_from = None;
            note(log, at, item.clone(), "tax account cleared: it is paid through the drawdown order");
        }
        if let ConversionRule::FillTarget { person, .. } = &mut c.rule
            && person.as_deref().is_some_and(|p| t.person(p))
        {
            *person = None;
            note(log, at, item, "person cleared: it fills for the household");
        }
        s.conversions.push(c);
    }
    if let SpendingRule::Guardrail { measure: GuardrailMeasure::WithdrawalRate { until }, .. } = &mut s.spending_rule {
        ctx.pin_optional(log, until, "spending rule", "the end of the withdrawal-rate measure");
    }
    for x in &mut s.stress {
        if let StressStart::Boundary(b) = &mut x.start {
            ctx.pin(log, b, &format!("stress test {:?}", x.name), "start");
        }
    }
    // Contributions keep their dates; those to a removed account went with its policy.
    for (account, policy) in &mut s.accounts {
        for c in &mut policy.contributions {
            let item = format!("contribution {:?} to {account:?}", c.id);
            ctx.pin(log, &mut c.start, &item, "start");
            ctx.pin(log, &mut c.end, &item, "end");
        }
        for c in &mut policy.one_time {
            ctx.pin(log, &mut c.date, &format!("one-time contribution {:?} to {account:?}", c.id), "date");
        }
    }
}
