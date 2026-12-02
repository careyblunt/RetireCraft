// Ported from `resolve_boundary` and `Plan::end_month` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b (`crates/engine/src/sim/mod.rs`, `model/plan.rs`).
// Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: boundaries gain `BeforeDeath`, `Milestone`, `DebtCleared` and `Event`, and `AtAge`
// takes a `Who`; a missing person, milestone, debt or event is an `Issue`, where eelozano returned
// `None`; anchors resolve in dependency order and a cycle is an `Issue`; the result is a
// `Timeline` of every dated thing, not one month; an age is reached in the month of the birthday
// (`Date::month_reaching_age`), where eelozano added whole years to the birth month.
//! The timeline: every dated thing in a plan resolved to a month before simulation (docs/07 §5.9).
//! Every date is the same on every Monte Carlo path (R26).
//!
//! [`resolve_timeline`] is pure. `debts_cleared` is the month each debt's schedule ends (§5.7,
//! issue #30), which `DebtCleared` boundaries need; docs/07 §5.9 first wrote the signature without
//! it. Anchors resolve in dependency order, and a cycle is an `Issue` naming the events in it.
//!
//! What the dates mean:
//! - A window is `[start, end)`. A person dies in the month their life-expectancy birthday falls
//!   in and is counted as alive in it, as the grid counts them: `AtDeath` is that month.
//!   [`Timeline::end`], and so `PlanEnd`, is the first month after the last death, so the death
//!   month is inside the plan. It is not the end of the last fiscal year, which `resolve_timeline`
//!   cannot know; `grid::grid` takes the last death month as its inclusive `last_death`.
//! - An event is resolved from the unclipped dates of whatever it is anchored to, so a date does
//!   not move with the plan's start. Only afterwards is it clipped to the plan.
//! - An event that ends before the plan starts is left out of [`Timeline::events`] with the
//!   warning `event_before_plan_start`; one that straddles the start is clipped to it. An event
//!   with no end that scales a stream or a contribution applies from its start onwards, so one
//!   that began before the plan is clipped to the plan's start rather than left out. An event
//!   that starts at or after [`Timeline::end`] is left out with `event_after_plan_end`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::issue::{Issue, Warning};
use crate::juris::Milestone;
use crate::model::dependant::dependant_warnings;
use crate::model::event::{Effect, Event, EventEnd};
use crate::model::ids::{EntitlementId, EventId, LiabilityId, MilestoneCode, PersonId};
use crate::model::plan::Plan;
use crate::model::stream::{EventEdge, StreamBoundary, Who};
use crate::time::YearMonth;

/// What a timeline entry marks (§5.9).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum TimelineItem {
    /// An event starts.
    EventStart(EventId),
    /// An event ends.
    EventEnd(EventId),
    /// A person retires.
    Retirement(PersonId),
    /// A person dies.
    Death(PersonId),
    /// An entitlement starts paying.
    EntitlementStart(EntitlementId),
    /// An annuity is bought: the index in `Plan::annuities`.
    Annuity(usize),
    /// The household moves: the index in `Plan::moves`.
    Move(usize),
    /// A debt is cleared.
    DebtCleared(LiabilityId),
    /// A pack milestone.
    Milestone {
        /// The person.
        who: PersonId,
        /// The pack's code.
        code: MilestoneCode,
    },
}

/// One dated entry (§5.9).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TimelineEntry {
    /// The month.
    pub when: YearMonth,
    /// What it marks.
    pub item: TimelineItem,
}

/// An event's resolved span (§5.9). `end` is `None` for a single moment.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct EventSpan {
    /// The first month.
    pub start: YearMonth,
    /// The month after the last: `[start, end)`.
    pub end: Option<YearMonth>,
}

/// Every dated thing in a plan, resolved (§5.9). Defined in the seam PR (#23).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Timeline {
    /// The plan's first month.
    pub start: YearMonth,
    /// The month after the plan's last period.
    pub end: YearMonth,
    /// Each event's span, clipped to the plan; events entirely before the start are left out.
    pub events: BTreeMap<EventId, EventSpan>,
    /// Every entry, in date order.
    pub entries: Vec<TimelineEntry>,
}

/// A resolved timeline with the warnings that resolving it raised (§5.9, §7.6).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TimelineResolution {
    /// The timeline.
    pub timeline: Timeline,
    /// `event_before_plan_start`, `event_after_plan_end` and `dependants_not_in_tax`.
    pub warnings: Vec<Warning>,
}

/// Resolves every dated thing in `plan` to a month (§5.9). Pure: the same plan always gives the
/// same timeline (R26). `milestones` are the pack's (`Jurisdiction::milestones`); `debts_cleared`
/// is the month each debt's schedule ends. Every problem found is returned, not only the first.
/// The warnings are dropped here; [`resolve_timeline_with_warnings`] keeps them.
pub fn resolve_timeline(
    plan: &Plan,
    milestones: &[Milestone],
    debts_cleared: &BTreeMap<LiabilityId, YearMonth>,
) -> Result<Timeline, Vec<Issue>> {
    resolve_timeline_with_warnings(plan, milestones, debts_cleared).map(|r| r.timeline)
}

/// [`resolve_timeline`], with the warnings it raised.
pub fn resolve_timeline_with_warnings(
    plan: &Plan,
    milestones: &[Milestone],
    debts_cleared: &BTreeMap<LiabilityId, YearMonth>,
) -> Result<TimelineResolution, Vec<Issue>> {
    let mut issues = Vec::new();
    let people = people_months(plan, &mut issues);
    let Some(end) = people.death.values().copied().max().map(|death| death.add_months(1)) else {
        if plan.people.is_empty() {
            issues.push(issue("no_people", "people", "A plan needs at least one person.".to_string()));
        }
        return Err(issues);
    };
    if end <= plan.start {
        issues.push(issue("plan_end_before_start", "people", "Everyone dies before the plan starts.".to_string()));
    }
    let mut anchors = Anchors {
        start: plan.start,
        end,
        retirement: people.retirement,
        death: people.death,
        milestones: BTreeMap::new(),
        debts: debts_cleared.clone(),
    };
    for m in milestones {
        anchors.milestones.entry((m.who.clone(), m.code.clone())).or_insert(m.when);
    }

    let mut graph = Graph::new(plan, &anchors);
    graph.resolve_all();
    let mut annuities = Vec::new();
    for (i, a) in plan.annuities.iter().enumerate() {
        if let Some(when) = graph.boundary(&a.when, &format!("annuities[{i}].when")) {
            annuities.push((i, when));
        }
    }
    let mut moves = Vec::new();
    for (i, m) in plan.moves.iter().enumerate() {
        if let Some(when) = graph.boundary(&m.from, &format!("moves[{i}].from")) {
            moves.push((i, when));
        }
    }
    issues.append(&mut graph.issues);
    issues.extend(overpay_cycles(plan, &graph.index));
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut warnings = Vec::new();
    let mut events = BTreeMap::new();
    for (event, raw) in plan.events.iter().zip(&graph.raws) {
        let Some(raw) = raw else { continue };
        match clip(event, *raw, plan.start, end) {
            Clip::Keep(span) => {
                events.entry(event.id.clone()).or_insert(span);
            }
            Clip::Before => warnings.push(event_warning("event_before_plan_start", event)),
            Clip::After => warnings.push(event_warning("event_after_plan_end", event)),
        }
    }
    warnings.extend(dependant_warnings(&plan.dependants, plan.start));

    let mut entries = Vec::new();
    for (id, span) in &events {
        entries.push(TimelineEntry { when: span.start, item: TimelineItem::EventStart(id.clone()) });
        if let Some(stop) = span.end {
            entries.push(TimelineEntry { when: stop, item: TimelineItem::EventEnd(id.clone()) });
        }
    }
    for (person, when) in &anchors.retirement {
        entries.push(TimelineEntry { when: *when, item: TimelineItem::Retirement(person.clone()) });
    }
    for (person, when) in &anchors.death {
        entries.push(TimelineEntry { when: *when, item: TimelineItem::Death(person.clone()) });
    }
    for (i, when) in annuities {
        entries.push(TimelineEntry { when, item: TimelineItem::Annuity(i) });
    }
    for (i, when) in moves {
        entries.push(TimelineEntry { when, item: TimelineItem::Move(i) });
    }
    for (id, when) in &anchors.debts {
        entries.push(TimelineEntry { when: *when, item: TimelineItem::DebtCleared(id.clone()) });
    }
    for ((who, code), when) in &anchors.milestones {
        entries.push(TimelineEntry {
            when: *when,
            item: TimelineItem::Milestone { who: who.clone(), code: code.clone() },
        });
    }
    entries.sort_by_key(|e| e.when);
    Ok(TimelineResolution { timeline: Timeline { start: plan.start, end, events, entries }, warnings })
}

impl Timeline {
    /// The month a boundary falls in, for anything the plan dates: a stream, an annuity purchase,
    /// a move (§5.4). Reads the milestones and cleared debts this timeline holds, and resolves an
    /// `Event` anchor from the event's unclipped dates, as [`resolve_timeline`] does.
    pub fn resolve(&self, plan: &Plan, b: &StreamBoundary) -> Result<YearMonth, Issue> {
        let mut issues = Vec::new();
        let anchors = self.anchors(plan, &mut issues);
        let mut graph = Graph::new(plan, &anchors);
        let resolved = graph.boundary(b, "boundary");
        issues.append(&mut graph.issues);
        match (resolved, issues.into_iter().next()) {
            (Some(month), None) => Ok(month),
            (_, Some(first)) => Err(first),
            (None, None) => {
                Err(issue("unresolved_boundary", "boundary", "The date could not be worked out.".to_string()))
            }
        }
    }

    /// The anchors this timeline was resolved from, read back from `plan` and its entries.
    fn anchors(&self, plan: &Plan, issues: &mut Vec<Issue>) -> Anchors {
        let people = people_months(plan, issues);
        let mut anchors = Anchors {
            start: self.start,
            end: self.end,
            retirement: people.retirement,
            death: people.death,
            milestones: BTreeMap::new(),
            debts: BTreeMap::new(),
        };
        for entry in &self.entries {
            match &entry.item {
                TimelineItem::Milestone { who, code } => {
                    anchors.milestones.entry((who.clone(), code.clone())).or_insert(entry.when);
                }
                TimelineItem::DebtCleared(id) => {
                    anchors.debts.entry(id.clone()).or_insert(entry.when);
                }
                _ => {}
            }
        }
        anchors
    }
}

/// An event's dates before they are clipped to the plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RawSpan {
    /// The first month.
    pub start: YearMonth,
    /// The month after the last, if it has an end.
    pub end: Option<YearMonth>,
}

/// Every event's unclipped dates, in the order of `plan.events`, for a timeline already resolved
/// from `plan`. `lower_events` reads when an event really starts, whatever the clipping did.
pub(crate) fn raw_spans(plan: &Plan, timeline: &Timeline) -> Result<Vec<Option<RawSpan>>, Vec<Issue>> {
    let mut issues = Vec::new();
    let anchors = timeline.anchors(plan, &mut issues);
    let mut graph = Graph::new(plan, &anchors);
    graph.resolve_all();
    issues.append(&mut graph.issues);
    if issues.is_empty() { Ok(graph.raws) } else { Err(issues) }
}

/// A cycle through a debt's schedule: an event that overpays debt `d` and is anchored, directly
/// or through other events, on `DebtCleared(d)`. The cleared month depends on the schedule, which
/// includes the overpayment, so the date cannot be worked out; it is reported as a cycle naming
/// the events on the path, and not iterated.
fn overpay_cycles(plan: &Plan, index: &BTreeMap<&str, usize>) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (idx, event) in plan.events.iter().enumerate() {
        for effect in &event.effects {
            let Effect::Overpay { liability, .. } = effect else { continue };
            let mut visited = BTreeSet::new();
            let Some(path) = debt_path(plan, index, idx, liability, &mut visited) else { continue };
            let mut names: Vec<String> =
                path.iter().filter_map(|&i| plan.events.get(i).map(|e| e.id.clone())).collect();
            names.sort();
            names.dedup();
            if seen.insert(names.clone()) {
                let list = names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
                out.push(issue(
                    "event_cycle",
                    &format!("events[{idx}]"),
                    format!("These events depend on each other through the debt \"{liability}\": {list}."),
                ));
            }
        }
    }
    out
}

/// The events from `idx` down to one whose date is `DebtCleared(debt)`, if there is a chain.
fn debt_path(
    plan: &Plan,
    index: &BTreeMap<&str, usize>,
    idx: usize,
    debt: &str,
    visited: &mut BTreeSet<usize>,
) -> Option<Vec<usize>> {
    if !visited.insert(idx) {
        return None;
    }
    let event = plan.events.get(idx)?;
    let end = match &event.end {
        Some(EventEnd::Until(b)) => Some(b),
        _ => None,
    };
    for b in std::iter::once(&event.start).chain(end) {
        match b {
            StreamBoundary::DebtCleared(d) if d == debt => return Some(vec![idx]),
            StreamBoundary::Event { id, .. } => {
                if let Some(&target) = index.get(id.as_str())
                    && let Some(mut rest) = debt_path(plan, index, target, debt, visited)
                {
                    rest.insert(0, idx);
                    return Some(rest);
                }
            }
            _ => {}
        }
    }
    None
}

fn issue(code: &str, path: &str, message: String) -> Issue {
    Issue { code: code.to_string(), path: path.to_string(), message, citation: None }
}

fn event_warning(code: &'static str, event: &Event) -> Warning {
    Warning {
        code,
        period: None,
        person: None,
        account: None,
        data: serde_json::json!({ "event": event.id, "name": event.name }),
    }
}

/// What the plan's bounds do to an event's dates.
enum Clip {
    Keep(EventSpan),
    Before,
    After,
}

fn clip(event: &Event, raw: RawSpan, plan_start: YearMonth, plan_end: YearMonth) -> Clip {
    let scales =
        event.effects.iter().any(|e| matches!(e, Effect::ScaleStream { .. } | Effect::ScaleContribution { .. }));
    match raw.end {
        Some(stop) => {
            if raw.start < plan_start && stop <= plan_start {
                Clip::Before
            } else if raw.start >= plan_end {
                Clip::After
            } else {
                Clip::Keep(EventSpan { start: raw.start.max(plan_start), end: Some(stop.min(plan_end)) })
            }
        }
        None if raw.start < plan_start => {
            if scales {
                Clip::Keep(EventSpan { start: plan_start, end: None })
            } else {
                Clip::Before
            }
        }
        None if raw.start >= plan_end => Clip::After,
        None => Clip::Keep(EventSpan { start: raw.start, end: None }),
    }
}

/// Each person's retirement and death month.
struct PeopleMonths {
    retirement: BTreeMap<PersonId, YearMonth>,
    death: BTreeMap<PersonId, YearMonth>,
}

fn people_months(plan: &Plan, issues: &mut Vec<Issue>) -> PeopleMonths {
    let mut out = PeopleMonths { retirement: BTreeMap::new(), death: BTreeMap::new() };
    for (i, p) in plan.people.iter().enumerate() {
        let id = &p.person.id;
        out.retirement.entry(id.clone()).or_insert(p.policy.retirement);
        match p.person.birth.month_reaching_age(p.policy.life_expectancy_age) {
            Some(death) => {
                out.death.entry(id.clone()).or_insert(death);
            }
            None => issues.push(issue(
                "date_invalid",
                &format!("people[{i}].person.birth"),
                format!("The date of birth of \"{id}\" is not a date, so their death cannot be dated."),
            )),
        }
    }
    out
}

/// The months the boundaries other than events resolve to.
struct Anchors {
    start: YearMonth,
    end: YearMonth,
    retirement: BTreeMap<PersonId, YearMonth>,
    death: BTreeMap<PersonId, YearMonth>,
    milestones: BTreeMap<(PersonId, MilestoneCode), YearMonth>,
    debts: BTreeMap<LiabilityId, YearMonth>,
}

/// Resolves boundaries, events in dependency order. A boundary it cannot resolve gives `None`
/// after raising an issue; an event that depends on one gives `None` without a second.
struct Graph<'a> {
    plan: &'a Plan,
    anchors: &'a Anchors,
    /// The first event with each id.
    index: BTreeMap<&'a str, usize>,
    /// Unclipped dates, in the order of `plan.events`; filled by `resolve_all`.
    raws: Vec<Option<RawSpan>>,
    memo: BTreeMap<usize, Option<RawSpan>>,
    stack: Vec<usize>,
    cycles: BTreeSet<Vec<String>>,
    issues: Vec<Issue>,
}

impl<'a> Graph<'a> {
    fn new(plan: &'a Plan, anchors: &'a Anchors) -> Self {
        let mut index = BTreeMap::new();
        for (i, e) in plan.events.iter().enumerate() {
            index.entry(e.id.as_str()).or_insert(i);
        }
        Graph {
            plan,
            anchors,
            index,
            raws: Vec::new(),
            memo: BTreeMap::new(),
            stack: Vec::new(),
            cycles: BTreeSet::new(),
            issues: Vec::new(),
        }
    }

    fn resolve_all(&mut self) {
        let raws = (0..self.plan.events.len()).map(|i| self.event(i)).collect();
        self.raws = raws;
    }

    fn event(&mut self, idx: usize) -> Option<RawSpan> {
        if let Some(done) = self.memo.get(&idx) {
            return *done;
        }
        let event = self.plan.events.get(idx)?;
        self.stack.push(idx);
        let start = self.boundary(&event.start, &format!("events[{idx}].start"));
        let end_path = format!("events[{idx}].end");
        let end = match &event.end {
            None => Some(None),
            Some(EventEnd::For { months }) => start.map(|s| Some(s.add_months(i64::from(*months)))),
            Some(EventEnd::Until(b)) => self.boundary(b, &end_path).map(Some),
        };
        self.stack.pop();
        let result = match (start, end) {
            (Some(start), Some(end)) if end.is_some_and(|stop| stop < start) => {
                self.issues.push(issue(
                    "event_ends_before_start",
                    &end_path,
                    format!("The event \"{}\" ends before it starts.", event.id),
                ));
                None
            }
            (Some(start), Some(end)) => Some(RawSpan { start, end }),
            _ => None,
        };
        self.memo.insert(idx, result);
        result
    }

    fn boundary(&mut self, b: &StreamBoundary, path: &str) -> Option<YearMonth> {
        match b {
            StreamBoundary::PlanStart => Some(self.anchors.start),
            StreamBoundary::PlanEnd => Some(self.anchors.end),
            StreamBoundary::Date(month) => Some(*month),
            StreamBoundary::AtRetirement(who) => self.person_month(who, true, path),
            StreamBoundary::AtDeath(who) => self.person_month(who, false, path),
            StreamBoundary::BeforeDeath { who, months } => {
                let death = self.person_month(who, false, path)?;
                Some(death.add_months(-i64::from(*months)))
            }
            StreamBoundary::AtAge(who, age) => {
                let birth = match who {
                    Who::Person(id) => self.plan.people.iter().find(|p| &p.person.id == id).map(|p| p.person.birth),
                    Who::Dependant(id) => self.plan.dependants.iter().find(|d| &d.id == id).map(|d| d.birth),
                };
                let Some(birth) = birth else {
                    self.unknown(path, "person or dependant", who_id(who));
                    return None;
                };
                let month = birth.month_reaching_age(*age);
                if month.is_none() {
                    self.issues.push(issue(
                        "date_invalid",
                        path,
                        format!("\"{}\" has no date of birth that gives the month of age {age}.", who_id(who)),
                    ));
                }
                month
            }
            StreamBoundary::Milestone { who, code } => {
                let found = self.anchors.milestones.get(&(who.clone(), code.clone())).copied();
                if found.is_none() {
                    self.issues.push(issue(
                        "milestone_not_found",
                        path,
                        format!("The pack gives \"{who}\" no milestone \"{code}\"."),
                    ));
                }
                found
            }
            StreamBoundary::DebtCleared(id) => {
                let found = self.anchors.debts.get(id).copied();
                if found.is_none() {
                    self.issues.push(issue(
                        "debt_not_cleared",
                        path,
                        format!("The debt \"{id}\" has no month it is cleared."),
                    ));
                }
                found
            }
            StreamBoundary::Event { id, edge, offset_months } => {
                let Some(&target) = self.index.get(id.as_str()) else {
                    self.unknown(path, "event", id);
                    return None;
                };
                if let Some(pos) = self.stack.iter().position(|&s| s == target) {
                    let mut names: Vec<String> = self
                        .stack
                        .iter()
                        .skip(pos)
                        .filter_map(|&i| self.plan.events.get(i).map(|e| e.id.clone()))
                        .collect();
                    names.sort();
                    if self.cycles.insert(names.clone()) {
                        let list = names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
                        self.issues.push(issue(
                            "event_cycle",
                            &format!("events[{target}]"),
                            format!("These events depend on each other: {list}."),
                        ));
                    }
                    return None;
                }
                let raw = self.event(target)?;
                let month = match edge {
                    EventEdge::Start => raw.start,
                    EventEdge::End => {
                        let Some(stop) = raw.end else {
                            self.issues.push(issue(
                                "event_has_no_end",
                                path,
                                format!("The event \"{id}\" has no end to anchor to."),
                            ));
                            return None;
                        };
                        stop
                    }
                };
                Some(month.add_months(i64::from(*offset_months)))
            }
        }
    }

    /// A person's retirement or death month; an issue if the person is not in the plan.
    fn person_month(&mut self, who: &str, retirement: bool, path: &str) -> Option<YearMonth> {
        let map = if retirement { &self.anchors.retirement } else { &self.anchors.death };
        let found = map.get(who).copied();
        if found.is_none() && !self.plan.people.iter().any(|p| p.person.id == who) {
            self.unknown(path, "person", who);
        }
        found
    }

    fn unknown(&mut self, path: &str, what: &str, id: &str) {
        self.issues.push(issue("unknown_reference", path, format!("There is no {what} \"{id}\".")));
    }
}

fn who_id(who: &Who) -> &str {
    match who {
        Who::Person(id) | Who::Dependant(id) => id,
    }
}
