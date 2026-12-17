//! What the Events hub's output shows (docs/07 §11.2 "Events", docs/ui-style-guide.md §2, #510): a table of the events
//! the plan has, with when each starts and ends, what it does and whether it is shared or the plan's own, each in words;
//! and, for "About this chart", the events on in the plan with no date within it and the shared events the plan
//! switches off. Plain Rust: no egui.
//!
//! The dates are the events' own points in words, as the tasks and the Timeline word them: nothing is worked out on
//! screen. Whether an event falls within the plan is `list_timeline`'s: an event on in the plan that it gives no span
//! has no date within it (AGENTS.md rule 15).

use super::common::boundary_words;
use super::data::{EventRow, EventScope};
use super::event_fields::{Anchors, effect_words};
use super::event_task::kind_words;
use super::events::{EventKey, EventsModel, end_words};
use crate::i18n::{tr, trf, trn};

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
}

impl EventsTable {
    /// The table's column headings, in the order of a row's cells.
    pub fn headers() -> Vec<String> {
        [tr("Event"), tr("Starts"), tr("Ends"), tr("What it does"), tr("Shared or this plan's own")]
            .map(str::to_owned)
            .to_vec()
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
        let from_off = self.dated_from_off_rows();
        let mut table = EventsTable::default();
        let mut dated = Vec::new();
        for row in self.rows() {
            let key = EventKey::of(row);
            let name = self.task_item_name(&key);
            if !row.enabled {
                table.off.push(self.off_line(row, &name));
                continue;
            }
            // Dated from an event the plan switches off, it can't be dated there, whatever the timeline says: the line
            // says so (#357).
            if let Some((_, off)) = from_off.iter().find(|(r, _)| EventKey::of(r) == key) {
                let off = anchors.names.events.get(*off).cloned().unwrap_or_else(|| (*off).to_owned());
                table.undated.push(trf(
                    "{name} is dated from {off}, switched off in {plan}, so it has no date there.",
                    &[("name", &name), ("off", &off), ("plan", &plan)],
                ));
                continue;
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
            let cells = vec![
                name,
                start,
                end_words(row.event.end.as_ref(), &anchors.names),
                does,
                kind_words(row).to_owned(),
            ];
            dated.push((span.flatten().map(|s| s.start), cells));
        }
        // In the order they start; one whose start is not known keeps its place after them.
        dated.sort_by_key(|(start, _)| start.map_or((i32::MAX, u32::MAX), |m| (m.year, m.month)));
        table.rows = dated.into_iter().map(|(_, cells)| cells).collect();
        table
    }

    /// The line "About this chart" says of the shared event `row`, named `name`, which the plan switches off: off, or
    /// off because the plan holds its own copy.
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
