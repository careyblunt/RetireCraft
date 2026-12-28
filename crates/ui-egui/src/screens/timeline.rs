//! The Timeline screen's view model (docs/07 §11.2 "Timeline", §11.7 C1): every dated thing of the current scenario,
//! from the plan's start to the last death, as one lane for each person and dependant with their ages, and one for the
//! household. On it: events as bars or points, retirements and deaths, the pack's milestones, entitlement starts,
//! annuity purchases, moves and the month each debt is cleared. Plain Rust: no egui. It only reads (`list_timeline`,
//! `list_milestones`, `list_events`); an event is changed in its task on Events ([`super::events`]).

use super::common::{
    Reading, Stamp, read_household, scenario_names, shell_warning, stamp, warning_context, warning_text,
};
use super::data::{
    Birth, EventScope, EventsResult, ListEvents, MilestonesResult, OfScenario, TimelineItem, TimelineResult, Who, args,
};
use crate::format::{label_text, month_text};
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_ops::events::LIST_EVENTS;
use retirecraft_ops::queries::{LIST_MILESTONES, LIST_TIMELINE};
use std::collections::BTreeMap;

/// What an entry of the timeline marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// An event, by id: its task on Events opens on it.
    Event(String),
    /// A person retires.
    Retirement,
    /// A person dies, at the life expectancy the scenario sets.
    Death,
    /// One of the pack's milestones.
    Milestone,
    /// An entitlement starts paying.
    Entitlement,
    /// An annuity is bought.
    Annuity,
    /// The household moves.
    Move,
    /// A debt is cleared.
    DebtCleared,
}

/// One entry: a point, or a bar when it has an end.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// Its name, in words.
    pub label: String,
    /// What it marks.
    pub kind: MarkKind,
    /// When it happens, or starts.
    pub start: Month,
    /// The month after its last, for a bar.
    pub end: Option<Month>,
    /// Where it comes from, in words: the law that sets a milestone.
    pub source: Option<String>,
}

impl Mark {
    /// The last month of a bar: the month before its end, which is exclusive (§5.9 `EventSpan`).
    pub fn last(&self) -> Option<Month> {
        self.end.and_then(Month::previous)
    }

    /// When, in words: a month, or the first and the last month of a bar.
    pub fn when_text(&self) -> String {
        match self.last() {
            Some(last) if last > self.start => {
                trf("{start} to {end}", &[("start", &month_text(self.start)), ("end", &month_text(last))])
            }
            _ => month_text(self.start),
        }
    }
}

/// One lane: a person, a dependant or the household, and its entries.
#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    /// Whose lane it is; `None` for the household's.
    pub who: Option<Who>,
    /// The name.
    pub name: String,
    /// The date of birth, which ages are counted from.
    pub birth: Option<Birth>,
    /// Its entries, in date order.
    pub marks: Vec<Mark>,
}

/// An entry with its lane, in the order the timeline numbers its entries: by start, then by lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<'a> {
    /// The lane's place.
    pub lane: usize,
    /// The entry.
    pub mark: &'a Mark,
}

/// The age a person born in `birth` has in `month`: a whole year is reached in the month of the birthday, as the core
/// counts it (docs/07 §5.9). `None` before the birth.
pub fn age_at(birth: Birth, month: Month) -> Option<u32> {
    let years = month.year - birth.year - i32::from(month.month < birth.month);
    u32::try_from(years).ok()
}

/// A month as a point on the timeline's axis: the year, with the month as its twelfths.
pub fn axis_time(month: Month) -> f64 {
    f64::from(month.year) + f64::from(month.month.saturating_sub(1)) / 12.0
}

/// The Timeline screen's state.
#[derive(Default)]
pub struct TimelineModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    span: Option<(Month, Month)>,
    lanes: Vec<Lane>,
    warnings: Vec<Said>,
    passed: Vec<String>,
    error: Option<String>,
    scenario: Option<String>,
}

impl TimelineModel {
    /// Reads the timeline again when the shell has changed since it was last read. Its warnings go into the shell's
    /// store, under their run (C8).
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        self.stamp = now;
        self.lanes.clear();
        self.span = None;
        self.warnings.clear();
        self.passed.clear();
        self.scenario = shell.scenario().map(str::to_owned);
        let reading = match read_household(shell) {
            Ok(reading) => reading,
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
                return;
            }
        };
        let Some(scenario) = self.scenario.clone() else {
            self.error = Some(tr("The household has no scenario, so there is no timeline to show.").to_owned());
            self.reading = Some(reading);
            return;
        };
        let household = reading.household.id.clone();
        let of = args(&OfScenario { household: &household, scenario: &scenario });
        let session = &reading.session;
        let timeline = retirecraft_ops::call(session, LIST_TIMELINE, of.clone()).and_then(read::<TimelineResult>);
        let timeline = match timeline {
            Ok(timeline) => timeline,
            Err(error) => {
                self.error = Some(trf(
                    "The timeline could not be worked out: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
                self.reading = Some(reading);
                return;
            }
        };
        // Without the milestones' words or the events' names the entries are still shown, by code or id.
        let milestones = retirecraft_ops::call(session, LIST_MILESTONES, of)
            .and_then(read::<MilestonesResult>)
            .map(|m| m.milestones)
            .unwrap_or_default();
        let listed = retirecraft_ops::call(
            session,
            LIST_EVENTS,
            args(&ListEvents { household: &household, scenario: Some(&scenario) }),
        )
        .and_then(read::<EventsResult>)
        .map(|e| e.events)
        .unwrap_or_default();
        shell.put_warnings(
            &format!("{LIST_TIMELINE}/{household}/{scenario}"),
            timeline.warnings.iter().map(shell_warning).collect(),
        );
        let context = warning_context(shell, Some(&reading));
        self.warnings = timeline.warnings.iter().map(|w| warning_text(w, &context)).collect();

        let h = &reading.household;
        let currency = h.currency.clone();
        let mut lanes: Vec<Lane> = h
            .people
            .iter()
            .map(|p| Lane {
                who: Some(Who::Person(p.id.clone())),
                name: p.name.clone(),
                birth: Some(p.birth),
                marks: Vec::new(),
            })
            .collect();
        lanes.extend(h.dependants.iter().map(|d| Lane {
            who: Some(Who::Dependant(d.id.clone())),
            name: d.name.clone(),
            birth: Some(d.birth),
            marks: Vec::new(),
        }));
        lanes.push(Lane { who: None, name: tr("The household").to_owned(), birth: None, marks: Vec::new() });
        let household_lane = lanes.len() - 1;
        let lane_of = |who: Option<&Who>| {
            who.and_then(|w| lanes.iter().position(|l| l.who.as_ref() == Some(w))).unwrap_or(household_lane)
        };
        let person = |id: &str| Who::Person(id.to_owned());
        let mut placed: Vec<(usize, Mark)> = Vec::new();

        // Each event as the scenario has it: its own copy where it has one, else the shared one it does not switch off.
        let mut events: BTreeMap<&str, (&str, Option<&Who>)> = BTreeMap::new();
        for row in listed.iter().filter(|r| r.enabled) {
            let own = row.scope == EventScope::Scenario;
            if own || !events.contains_key(row.event.id.as_str()) {
                events.insert(&row.event.id, (&row.event.name, row.event.about.as_ref()));
            }
        }
        for (id, span) in &timeline.events {
            let (name, about) = events.get(id.as_str()).copied().unwrap_or((id.as_str(), None));
            placed.push((
                lane_of(about),
                Mark {
                    label: name.to_owned(),
                    kind: MarkKind::Event(id.clone()),
                    start: span.start,
                    end: span.end,
                    source: None,
                },
            ));
        }
        let entitlements: BTreeMap<&str, (&str, &str)> =
            h.entitlements.iter().map(|e| (e.id.as_str(), (e.name.as_str(), e.owner.as_str()))).collect();
        let debts: BTreeMap<&str, &str> = h.liabilities.iter().map(|d| (d.id.as_str(), d.name.as_str())).collect();
        for entry in &timeline.entries {
            let point = |label: String, kind: MarkKind, source: Option<String>| Mark {
                label,
                kind,
                start: entry.when,
                end: None,
                source,
            };
            match &entry.item {
                // An event is its span, above.
                TimelineItem::EventStart(_) | TimelineItem::EventEnd(_) => {}
                TimelineItem::Retirement(who) => placed
                    .push((lane_of(Some(&person(who))), point(tr("Retires").to_owned(), MarkKind::Retirement, None))),
                TimelineItem::Death(who) => placed.push((
                    lane_of(Some(&person(who))),
                    point(tr("Death, at the life expectancy set").to_owned(), MarkKind::Death, None),
                )),
                TimelineItem::EntitlementStart(id) => {
                    let (name, owner) = entitlements.get(id.as_str()).copied().unwrap_or((id.as_str(), ""));
                    placed.push((
                        lane_of(Some(&person(owner))),
                        point(trf("{entitlement} starts", &[("entitlement", name)]), MarkKind::Entitlement, None),
                    ));
                }
                TimelineItem::Annuity(i) => placed.push((
                    household_lane,
                    point(trf("Annuity purchase {n}", &[("n", &(i + 1).to_string())]), MarkKind::Annuity, None),
                )),
                TimelineItem::Move(i) => placed.push((
                    household_lane,
                    point(trf("Move {n}", &[("n", &(i + 1).to_string())]), MarkKind::Move, None),
                )),
                TimelineItem::DebtCleared(id) => {
                    let name = debts.get(id.as_str()).copied().unwrap_or(id.as_str());
                    placed.push((
                        household_lane,
                        point(trf("{debt} cleared", &[("debt", name)]), MarkKind::DebtCleared, None),
                    ));
                }
                TimelineItem::Milestone { who, code } => {
                    let found = milestones.iter().find(|m| &m.who == who && &m.code == code);
                    let label = found.map_or_else(|| code.clone(), |m| label_text(&m.label, &currency));
                    let source = found.map(|m| {
                        trf(
                            "{document}, {section}",
                            &[("document", &m.citation.document), ("section", &m.citation.section)],
                        )
                    });
                    placed.push((lane_of(Some(&person(who))), point(label, MarkKind::Milestone, source)));
                }
            }
        }
        placed.sort_by_key(|(_, mark)| mark.start);
        // The timeline runs from the plan's start: what fell before it (a milestone already reached) is named apart.
        for (lane, mark) in placed {
            let Some(lane) = lanes.get_mut(lane) else { continue };
            if mark.start < timeline.start {
                self.passed.push(trf(
                    "{name}: {entry} ({month})",
                    &[("name", &lane.name), ("entry", &mark.label), ("month", &month_text(mark.start))],
                ));
            } else {
                lane.marks.push(mark);
            }
        }
        // The household's lane is the last: with nothing in it, it is left off rather than drawn empty.
        if lanes.last().is_some_and(|lane| lane.who.is_none() && lane.marks.is_empty()) {
            lanes.pop();
        }
        self.lanes = lanes;
        self.span = Some((timeline.start, timeline.end));
        self.error = None;
        self.reading = Some(reading);
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the timeline could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The plan's first month and the first month after the last death.
    pub fn span(&self) -> Option<(Month, Month)> {
        self.span
    }

    /// The lanes: each person, each dependant, then the household.
    pub fn lanes(&self) -> &[Lane] {
        &self.lanes
    }

    /// What working out the timeline warned of, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// The entries dated before the plan's start, which the timeline leaves out, in words with their lane and month.
    pub fn passed(&self) -> &[String] {
        &self.passed
    }

    /// The current scenario's name.
    pub fn scenario_name(&self) -> String {
        let id = self.scenario.clone().unwrap_or_default();
        self.reading.as_ref().and_then(|r| scenario_names(&r.household).get(&id).cloned()).unwrap_or(id)
    }

    /// Every entry, in the order the timeline numbers them: by start, then by lane.
    pub fn entries(&self) -> Vec<Placed<'_>> {
        let mut all: Vec<Placed<'_>> = self
            .lanes
            .iter()
            .enumerate()
            .flat_map(|(lane, l)| l.marks.iter().map(move |mark| Placed { lane, mark }))
            .collect();
        all.sort_by(|a, b| axis_time(a.mark.start).total_cmp(&axis_time(b.mark.start)).then(a.lane.cmp(&b.lane)));
        all
    }

    /// The age of lane `lane`'s person or dependant in `month`; `None` for the household, or before a birth.
    pub fn age(&self, lane: usize, month: Month) -> Option<u32> {
        self.lanes.get(lane).and_then(|l| l.birth).and_then(|birth| age_at(birth, month))
    }

    /// The plan's first and last months: the timeline's end is the month after the last (§5.9 `Timeline`).
    pub fn months(&self) -> Option<(Month, Month)> {
        let (start, end) = self.span?;
        Some((start, end.previous().unwrap_or(end)))
    }

    /// The axis the timeline is drawn on, as times ([`axis_time`]): from the plan's start, or the first entry if that is
    /// earlier, to the end of the plan, or the last entry if that is later. `None` with nothing to show.
    pub fn axis(&self) -> Option<(f64, f64)> {
        let (start, end) = self.span?;
        let times = self.entries().into_iter().flat_map(|p| [p.mark.start, p.mark.end.unwrap_or(p.mark.start)]);
        let low = times.clone().map(axis_time).fold(axis_time(start), f64::min);
        let high = times.map(axis_time).fold(axis_time(end), f64::max);
        Some((low, high))
    }

    /// Whose lane an entry is in, with their age then: "Ellis, age 60", or the lane's name alone.
    fn who(&self, placed: &Placed<'_>) -> String {
        let lane = self.lanes.get(placed.lane).map(|l| l.name.clone()).unwrap_or_default();
        match self.age(placed.lane, placed.mark.start) {
            Some(age) => trf("{name}, age {age}", &[("name", &lane), ("age", &age.to_string())]),
            None => lane,
        }
    }

    /// An entry as a control on the chart is named: what it is first, as the chart paints it, then when and whose.
    pub fn mark_name(&self, placed: &Placed<'_>) -> String {
        let mark = placed.mark;
        trf(
            "{entry}, {when}, {who}",
            &[("entry", &mark.label), ("when", &mark.when_text()), ("who", &self.who(placed))],
        )
    }

    /// An entry in words: when, whose lane with their age then, and what.
    pub fn entry_text(&self, placed: &Placed<'_>) -> String {
        let mark = placed.mark;
        let who = self.who(placed);
        let text = trf("{when}, {who}: {entry}", &[("when", &mark.when_text()), ("who", &who), ("entry", &mark.label)]);
        match &mark.source {
            Some(source) => trf("{text} (set by {source})", &[("text", &text), ("source", source)]),
            None => text,
        }
    }
}
