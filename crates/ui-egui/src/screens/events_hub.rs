//! What the Events hub's output shows (docs/07 §11.2 "Events", docs/ui-style-guide.md §2, #510): a table of the events
//! the plan has, with when each starts and ends, what it does and whether it is shared or the plan's own, each in words;
//! and, for "About this chart", the events on in the plan with no date within it and the shared events the plan
//! switches off. Plain Rust: no egui.
//!
//! The dates are the events' own points in words, as the tasks and the Timeline word them: nothing is worked out on
//! screen. Whether an event falls within the plan is `list_timeline`'s: an event on in the plan that it gives no span
//! has no date within it (AGENTS.md rule 15).

use super::common::boundary_words;
use super::data::{Boundary, EventEndData, EventRow, EventScope};
use super::event_fields::{Anchors, effect_words};
use super::event_task::kind_words;
use super::events::{EventKey, EventsModel, end_words};
use crate::i18n::{tr, trf, trn};
use std::collections::BTreeMap;

/// The table of the plan's events and the lines "About this chart" holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventsTable {
    /// Each event on in the plan with a date within it, in the order it starts: its name, when it starts, when it
    /// ends, what it does, and whether it is shared or the plan's own, in words.
    pub rows: Vec<Vec<String>>,
    /// Each event on in the plan with no date within it, as a line.
    pub undated: Vec<String>,
    /// Each shared event the plan switches off, as a line.
    pub off: Vec<String>,
    /// Why the table is not in date order, when when each event falls in the plan could not be worked out.
    pub notice: Option<String>,
}

/// How an event on in the plan comes to have no date there: dated from a shared event the plan switches off, or from
/// an event on in it that has no date for either reason.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NoDate<'a> {
    /// From the switched-off event with this id.
    Off(&'a str),
    /// Through the event on in the plan with this id.
    Through(&'a str),
}

impl EventsTable {
    /// The table's column headings, in the order of a row's cells.
    pub fn headers() -> Vec<String> {
        [tr("Event"), tr("Starts"), tr("Ends"), tr("What it does"), tr("Shared or this plan's own")]
            .map(str::to_owned)
            .to_vec()
    }

    /// Whether the count line warns: it does when an event on in the plan has no date in it, and only informs when it
    /// counts shared events the plan switches off, a choice made in the plan.
    pub fn count_warns(&self) -> bool {
        !self.undated.is_empty()
    }

    /// The line outside "About this chart" that counts what it holds, or `None` when it holds neither kind.
    pub fn count_line(&self) -> Option<String> {
        let count = |items: &[String]| u64::try_from(items.len()).unwrap_or(u64::MAX);
        match (self.undated.is_empty(), self.off.is_empty()) {
            (true, true) => None,
            (false, true) => Some(trn(
                count(&self.undated),
                "{n} event with no date within the plan: see About this chart.",
                "{n} events with no date within the plan: see About this chart.",
            )),
            (true, false) => Some(trn(
                count(&self.off),
                "{n} shared event switched off in this plan: see About this chart.",
                "{n} shared events switched off in this plan: see About this chart.",
            )),
            (false, false) => Some(trf(
                "{undated} and {off}: see About this chart.",
                &[
                    (
                        "undated",
                        &trn(
                            count(&self.undated),
                            "{n} event with no date within the plan",
                            "{n} events with no date within the plan",
                        ),
                    ),
                    (
                        "off",
                        &trn(
                            count(&self.off),
                            "{n} shared event switched off in this plan",
                            "{n} shared events switched off in this plan",
                        ),
                    ),
                ],
            )),
        }
    }
}

impl EventsModel {
    /// The Events hub's table and the lines of "About this chart", from the events as the plan has them, its changes to
    /// the shared ones applied. Each event is named as the tasks' first question names it, "(2)" telling two of one name
    /// apart. Without when each falls within the plan, every event on in it is in the table.
    pub fn events_table(&self) -> EventsTable {
        let anchors = Anchors::of(self);
        let currency = self.currency().to_owned();
        let spans = self.spans().ok();
        let plan = self.scenario_name();
        let no_date = self.no_date();
        let mut table = EventsTable::default();
        let mut dated = Vec::new();
        for row in self.rows() {
            let key = EventKey::of(row);
            let name = self.task_item_name(&key);
            if !row.enabled {
                table.off.push(self.off_line(row, &name));
                continue;
            }
            // Dated, directly or through other events, from an event the plan switches off, it can't be dated there,
            // whatever the timeline says: the line says so (#357).
            let named = |id: &str| anchors.names.events.get(id).cloned().unwrap_or_else(|| id.to_owned());
            match no_date.get(row.event.id.as_str()) {
                Some(NoDate::Off(off)) => {
                    table.undated.push(trf(
                        "{name} is dated from {off}, switched off in {plan}, so it has no date there.",
                        &[("name", &name), ("off", &named(off)), ("plan", &plan)],
                    ));
                    continue;
                }
                Some(NoDate::Through(via)) => {
                    table.undated.push(trf(
                        "{name} is dated from {via}, which has no date in {plan}, so it has none there either.",
                        &[("name", &name), ("via", &named(via)), ("plan", &plan)],
                    ));
                    continue;
                }
                None => {}
            }
            let start = boundary_words(&row.event.start, &anchors.names);
            let span = spans.map(|spans| spans.get(&row.event.id));
            if let Some(None) = span {
                table.undated.push(trf(
                    "{name}, {kind}, from {start}: no date within the plan.",
                    &[("name", &name), ("kind", kind_words(row)), ("start", &start)],
                ));
                continue;
            }
            let does = if row.event.effects.is_empty() {
                tr("Nothing: a date other things can be anchored to").to_owned()
            } else {
                row.event.effects.iter().map(|e| effect_words(e, &anchors, &currency)).collect::<Vec<_>>().join("; ")
            };
            let cells =
                vec![name, start, end_words(row.event.end.as_ref(), &anchors.names), does, kind_words(row).to_owned()];
            dated.push((span.flatten().map(|s| s.start), cells));
        }
        // In the order they start; those whose start is not known after them, by name.
        dated.sort_by_cached_key(|(start, cells)| match start {
            Some(m) => (m.year, m.month, String::new()),
            None => (i32::MAX, u32::MAX, cells.first().cloned().unwrap_or_default()),
        });
        table.rows = dated.into_iter().map(|(_, cells)| cells).collect();
        if spans.is_none() {
            table.notice = Some(if no_date.is_empty() {
                tr("When each event falls in the plan could not be worked out, so the events are listed by name.")
                    .to_owned()
            } else {
                tr("Some events are dated from an event this plan switches off, so the plan's other events can't be put in date order: they are listed by name, and those with no date are in About this chart.").to_owned()
            });
        }
        table
    }

    /// The line "About this chart" says of the shared event `row`, named `name`, which the plan switches off: off, or
    /// off because the plan holds its own copy.
    /// The events on in the plan that have no date there, by id, each with how: dated from a shared event the plan
    /// switches off, or from an event on in it that has none, through any number of events. An event dated in a cycle
    /// of events with dates of their own is not here: the core says what is wrong with a cycle.
    fn no_date(&self) -> BTreeMap<&str, NoDate<'_>> {
        let on: Vec<&EventRow> = self.rows().iter().filter(|r| r.enabled).collect();
        let is_on = |id: &str| on.iter().any(|r| r.event.id == id);
        let mut found: BTreeMap<&str, NoDate<'_>> = BTreeMap::new();
        // Each pass adds the events dated from one found so far; it ends when a pass adds none, so a cycle ends too.
        loop {
            let before = found.len();
            for row in &on {
                let id = row.event.id.as_str();
                if found.contains_key(id) {
                    continue;
                }
                let ids = anchors_of(row);
                let how = ids
                    .iter()
                    .find(|a| !is_on(a))
                    .map(|a| NoDate::Off(a))
                    .or_else(|| ids.iter().find(|a| found.contains_key(**a)).map(|a| NoDate::Through(a)));
                if let Some(how) = how {
                    found.insert(id, how);
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    fn off_line(&self, row: &EventRow, name: &str) -> String {
        let copied = self.rows().iter().any(|r| r.scope == EventScope::Scenario && r.event.id == row.event.id);
        if copied {
            trf(
                "{name}, shared by every plan: switched off in this plan, which has its own copy of it.",
                &[("name", name)],
            )
        } else {
            trf("{name}, shared by every plan: switched off in this plan.", &[("name", name)])
        }
    }
}

/// The ids of the events `row` is dated from: its start's, and its end's when it ends at a point.
fn anchors_of(row: &EventRow) -> Vec<&str> {
    let until = match &row.event.end {
        Some(EventEndData::Until(point)) => Some(point),
        _ => None,
    };
    [Some(&row.event.start), until]
        .into_iter()
        .flatten()
        .filter_map(|point| match point {
            Boundary::Event { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::events::EventsIntent;
    use crate::shell::{Intent, ShellModel, Source};
    use retirecraft_ops::events::ADD_EVENT;
    use retirecraft_ops::{Session, sample};
    use retirecraft_store::Store;
    use serde_json::json;

    type Got<T> = Result<T, Box<dyn std::error::Error>>;

    /// Review fix (#528): a problem the hub said, such as a refused removal, is about what was there before; an event
    /// opened from the Timeline clears it, so the hub doesn't show it again once the task is closed. Set by hand: the
    /// refusals that leave one with no task holding typed input come from the core in states a test can't easily make.
    #[test]
    fn opening_an_event_clears_the_problem_the_hub_said_before() -> Got<()> {
        crate::i18n::set_lang(craft::i18n::Lang::EN);
        let dir = tempfile::tempdir()?;
        let id = sample::UK_ENGLAND_COUPLE;
        let found = sample::SAMPLES.iter().find(|s| s.id == id).ok_or("the sample is built in")?;
        Store::new(dir.path()).save(&found.household()?, None)?;
        let root = dir.path().to_path_buf();
        let mut shell = ShellModel::new(move || Session::new(Store::new(root.clone())));
        shell.apply(Intent::Open(Source::Stored(id.to_owned())));
        let event = json!({
            "id": "fees", "name": "Fees", "category": "Other", "about": null, "start": "PlanStart",
            "end": { "For": { "months": 24 } }, "effects": [], "note": "",
        });
        shell.command(ADD_EVENT, json!({ "household": id, "scope": "household", "event": event }))?;
        let mut model = EventsModel::default();
        model.refresh(&mut shell);
        model.problem = Some("An earlier refusal.".to_owned());
        assert!(model.open(&mut shell, "fees"), "the event opens");
        assert_eq!(model.problem(), None, "what was said before no longer stands");
        model.apply(&mut shell, EventsIntent::CloseTask);
        assert_eq!(model.problem(), None, "and the hub has no problem line");
        Ok(())
    }
}
