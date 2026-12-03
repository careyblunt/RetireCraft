//! The removal cascade (docs/07 §5.2, §9.4). Removing a person, a dependant, an account, an entitlement, a debt, a
//! property, a stream or an event also takes out what refers to it, in the same write, so no scenario is left unable to
//! project. [`remove`] does both the preview and the removal: it changes the household it is given and lists what it
//! changed, so a preview (run on a copy) and the confirmed removal cannot differ.
//!
//! What a reference becomes:
//! - an optional reference is cleared: an event's `about` and an effect's `counterparty`, the account an outgoing
//!   payment leaves from (it then leaves through the drawdown order), an annuity's survivor, the person or the account a
//!   conversion or a phase names, the end of a guardrail's measure, the surplus rule;
//! - a list entry that is only that reference is dropped: a policy, a drawdown stack entry, a contribution or effect
//!   that names the account, a debt or a property;
//! - a thing whose timing is anchored to the removed item (a boundary that names it) cannot keep its meaning, so the
//!   thing is removed: a stream, an event, a contribution, a move, an annuity purchase, a conversion, a stress test or
//!   a drawdown phase. Removing a stream or an event removes what refers to it in turn;
//! - an event left with no effects by this is removed with them;
//! - a shared event that scales a removed stream is switched off in that stream's scenario, since the other scenarios
//!   may still have a stream of that id;
//! - a co-owner's share of a debt or a property passes to the other owners in proportion.
//!
//! What the cascade does not touch: an account or an entitlement owned by a removed person, and a debt or a property
//! that person owns alone. They have no owner left, so the removal is refused (`invalid_plan`) until they are removed
//! or given to someone else.

use std::collections::VecDeque;

use retirecraft_core::model::drawdown::{DrawdownPolicy, PhaseRule, PhaseStart, StackSource};
use retirecraft_core::model::event::{Effect, Event, EventEnd, EventOverride};
use retirecraft_core::model::household::{Household, Scenario};
use retirecraft_core::model::policy::ConversionRule;
use retirecraft_core::model::stream::{StreamBoundary, StreamDirection, Who};
use retirecraft_core::returns::StressStart;
use retirecraft_core::spending::{GuardrailMeasure, SpendingRule};
use serde::Serialize;

use crate::error::OpError;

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
}

impl Target {
    pub(crate) fn what(&self) -> &'static str {
        match self {
            Target::Person(_) => "person",
            Target::Dependant(_) => "dependant",
            Target::Account(_) => "account",
            Target::Entitlement(_) => "entitlement",
            Target::Liability(_) => "debt",
            Target::Property(_) => "property",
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
            | Target::Event { id, .. } => id,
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
            (Target::Liability(l), StreamBoundary::DebtCleared(id)) => l == id,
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

#[derive(Default)]
struct Out {
    log: Vec<Change>,
    queue: VecDeque<Target>,
    /// Events removed whose planned properties and loans are still to be queued.
    planned: Vec<Event>,
}

struct Run<'a> {
    h: &'a mut Household,
    out: Out,
}

/// Removes `target` from `h` and everything that refers to it, as the module comment says, and lists what it changed
/// besides `target` itself.
///
/// # Errors
/// [`OpError::BadArgs`] when there is no such item.
pub(crate) fn remove(h: &mut Household, target: Target) -> Result<Vec<Change>, OpError> {
    let no_scenario = |id: &str| OpError::BadArgs(format!("there is no scenario with the id {id:?}"));
    let mut event = None;
    let found = match &target {
        Target::Person(id) => take(&mut h.people, id, |x| &x.id).is_some(),
        Target::Dependant(id) => take(&mut h.dependants, id, |x| &x.id).is_some(),
        Target::Account(id) => take(&mut h.accounts, id, |x| &x.id).is_some(),
        Target::Entitlement(id) => take(&mut h.entitlements, id, |x| &x.id).is_some(),
        Target::Liability(id) => take(&mut h.liabilities, id, |x| &x.id).is_some(),
        Target::Property(id) => take(&mut h.properties, id, |x| &x.id).is_some(),
        Target::Stream { scenario, id } => {
            let s = h.scenarios.iter_mut().find(|s| &s.id == scenario).ok_or_else(|| no_scenario(scenario))?;
            take(&mut s.streams, id, |x| &x.id).is_some()
        }
        Target::Event { scenario: None, id } => {
            event = take(&mut h.events, id, |x| &x.id);
            event.is_some()
        }
        Target::Event { scenario: Some(scenario), id } => {
            let s = h.scenarios.iter_mut().find(|s| &s.id == scenario).ok_or_else(|| no_scenario(scenario))?;
            event = take(&mut s.events, id, |x| &x.id);
            event.is_some()
        }
    };
    if !found {
        return Err(OpError::BadArgs(format!("there is no {} with the id {:?}", target.what(), target.id())));
    }
    let mut run = Run { h, out: Out::default() };
    if let Some(event) = &event {
        run.out.planned.push(event.clone());
    }
    run.planned();
    run.out.queue.push_back(target);
    while let Some(next) = run.out.queue.pop_front() {
        run.sweep(&next);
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

impl Run<'_> {
    /// Events removed take the properties and loans they would have created with them: whatever refers to those goes
    /// too.
    fn planned(&mut self) {
        for event in std::mem::take(&mut self.out.planned) {
            for effect in &event.effects {
                if let Effect::BuyProperty { property, loan, .. } = effect {
                    self.out.queue.push_back(Target::Property(property.id.clone()));
                    if let Some(loan) = loan {
                        self.out.queue.push_back(Target::Liability(loan.id.clone()));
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
        // cannot name a scenario's stream or event.
        if !matches!(t, Target::Stream { .. } | Target::Event { scenario: Some(_), .. }) {
            let mut at = 0;
            while at < self.h.events.len() {
                let Some(event) = self.h.events.get_mut(at) else { break };
                if event_fate(t, event, None, true, &mut self.out.log) {
                    let gone = self.h.events.remove(at);
                    self.out.queue.push_back(Target::Event { scenario: None, id: gone.id.clone() });
                    self.out.planned.push(gone);
                } else {
                    at += 1;
                }
            }
        }

        // Each scenario, or the one the target is in.
        let only = match t {
            Target::Stream { scenario, .. } | Target::Event { scenario: Some(scenario), .. } => Some(scenario.as_str()),
            _ => None,
        };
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
        for s in &mut self.h.scenarios {
            if only.is_some_and(|only| only != s.id) {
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
            scenario(s, t, &shared_scaling, &mut self.out);
        }
        self.planned();
    }
}

/// Strips `t` from one event. Returns whether the whole event goes.
fn event_fate(t: &Target, e: &mut Event, scenario: Option<&str>, shared: bool, log: &mut Vec<Change>) -> bool {
    let item = format!("event {:?}", e.id);
    if e.about.as_ref().is_some_and(|w| t.who(w)) {
        e.about = None;
        note(log, scenario, item.clone(), "about cleared");
    }
    if t.boundary(&e.start) {
        note(log, scenario, item, "removed: it starts relative to the removed item");
        return true;
    }
    if let Some(EventEnd::Until(b)) = &e.end
        && t.boundary(b)
    {
        note(log, scenario, item, "removed: it ends relative to the removed item");
        return true;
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
        note(log, scenario, item.clone(), &what);
    }
    if had > 0 && e.effects.is_empty() {
        note(log, scenario, item, "removed: no effects left");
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
            if matches!(t, Target::Liability(l) if l == liability) {
                return false;
            }
            if from.as_deref().is_some_and(|a| t.account(a)) {
                *from = None;
                cleared.push("account cleared: it is paid through the drawdown order".to_owned());
            }
            true
        }
        Effect::SellProperty { property, proceeds_to, .. } => {
            !(matches!(t, Target::Property(p) if p == property) || t.account(proceeds_to))
        }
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

fn scenario(s: &mut Scenario, t: &Target, shared_scaling: &[(String, String)], out: &mut Out) {
    let sid = Some(s.id.clone());
    let at = sid.as_deref();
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
    // Streams.
    let mut at_stream = 0;
    while at_stream < s.streams.len() {
        let Some(x) = s.streams.get(at_stream) else { break };
        let reason = if matches!(t, Target::Person(p) if x.owner.as_deref() == Some(p.as_str())) {
            Some("removed: it belongs to the removed person")
        } else if t.boundary(&x.start) || t.boundary(&x.end) {
            Some("removed: it starts or ends relative to the removed item")
        } else {
            None
        };
        match reason {
            Some(reason) => {
                note(log, at, format!("stream {:?}", x.id), reason);
                queue.push_back(Target::Stream { scenario: s.id.clone(), id: x.id.clone() });
                s.streams.remove(at_stream);
            }
            None => at_stream += 1,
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
        if event_fate(t, event, at, false, log) {
            let gone = s.events.remove(i);
            queue.push_back(Target::Event { scenario: Some(s.id.clone()), id: gone.id.clone() });
            planned.push(gone);
        } else {
            i += 1;
        }
    }
    // Overrides.
    for (id, over) in &mut s.event_overrides {
        strip_override(t, id, over, at, log);
    }
    // Assumptions.
    if s.assumptions.sweep_surplus_from.as_ref().is_some_and(|b| t.boundary(b)) {
        s.assumptions.sweep_surplus_from = None;
        note(log, at, "assumptions".to_owned(), "surplus rule's start cleared");
    }
    if s.assumptions.reinvest_into.as_deref().is_some_and(|a| t.account(a)) {
        s.assumptions.reinvest_into = None;
        note(log, at, "assumptions".to_owned(), "reinvest account cleared");
    }
    // Drawdown.
    if let DrawdownPolicy::Phased(phases) = &mut s.drawdown {
        let before = phases.len();
        phases.retain(|p| !matches!(&p.start, PhaseStart::Boundary(b) if t.boundary(b)));
        if phases.len() != before {
            note(log, at, "drawdown".to_owned(), "phase removed: it starts relative to the removed item");
        }
        for phase in phases {
            if let PhaseRule::FillTarget { person, .. } = &mut phase.rule
                && person.as_deref().is_some_and(|p| t.person(p))
            {
                *person = None;
                note(log, at, format!("drawdown phase {:?}", phase.id), "person cleared: it fills for the household");
            }
            let before = phase.stack.len();
            phase.stack.retain(|e| !matches!(&e.source, StackSource::Account(a) if t.account(a)));
            if phase.stack.len() != before {
                note(log, at, format!("drawdown phase {:?}", phase.id), "account removed from its stack");
            }
        }
    }
    // Moves, annuities, conversions, the spending rule and stress tests.
    let n = s.moves.len();
    s.moves.retain(|m| !t.boundary(&m.from));
    if s.moves.len() != n {
        note(log, at, "moves".to_owned(), "a move removed: it starts relative to the removed item");
    }
    let n = s.annuities.len();
    s.annuities.retain(|a| !(t.account(&a.from) || t.boundary(&a.when)));
    if s.annuities.len() != n {
        note(log, at, "annuity purchases".to_owned(), "a purchase removed: it needs the removed item");
    }
    for a in &mut s.annuities {
        if a.survivor.as_ref().is_some_and(|(p, _)| t.person(p)) {
            a.survivor = None;
            note(log, at, "annuity purchase".to_owned(), "survivor cleared");
        }
    }
    let n = s.conversions.len();
    s.conversions.retain(|c| !(t.account(&c.from) || t.account(&c.to) || t.boundary(&c.start) || t.boundary(&c.end)));
    if s.conversions.len() != n {
        note(log, at, "conversions".to_owned(), "a conversion removed: it needs the removed item");
    }
    for c in &mut s.conversions {
        if c.pay_tax_from.as_deref().is_some_and(|a| t.account(a)) {
            c.pay_tax_from = None;
            note(log, at, "conversion".to_owned(), "tax account cleared: it is paid through the drawdown order");
        }
        if let ConversionRule::FillTarget { person, .. } = &mut c.rule
            && person.as_deref().is_some_and(|p| t.person(p))
        {
            *person = None;
            note(log, at, "conversion".to_owned(), "person cleared: it fills for the household");
        }
    }
    if let SpendingRule::Guardrail { measure: GuardrailMeasure::WithdrawalRate { until }, .. } = &mut s.spending_rule
        && until.as_ref().is_some_and(|b| t.boundary(b))
    {
        *until = None;
        note(log, at, "spending rule".to_owned(), "the end of the withdrawal-rate measure cleared");
    }
    let n = s.stress.len();
    s.stress.retain(|x| !matches!(&x.start, StressStart::Boundary(b) if t.boundary(b)));
    if s.stress.len() != n {
        note(log, at, "stress tests".to_owned(), "a test removed: it starts relative to the removed item");
    }
    // Contributions.
    for (account, policy) in &mut s.accounts {
        let n = policy.contributions.len() + policy.one_time.len();
        policy.contributions.retain(|c| !(t.boundary(&c.start) || t.boundary(&c.end)));
        policy.one_time.retain(|c| !t.boundary(&c.date));
        if policy.contributions.len() + policy.one_time.len() != n {
            note(log, at, format!("contributions to {account:?}"), "removed: they are timed by the removed item");
        }
    }
}

fn strip_override(t: &Target, id: &str, over: &mut EventOverride, at: Option<&str>, log: &mut Vec<Change>) {
    if over.start.as_ref().is_some_and(|b| t.boundary(b)) {
        over.start = None;
        note(log, at, format!("override of shared event {id:?}"), "its start cleared");
    }
    if matches!(&over.end, Some(EventEnd::Until(b)) if t.boundary(b)) {
        over.end = None;
        note(log, at, format!("override of shared event {id:?}"), "its end cleared");
    }
}
