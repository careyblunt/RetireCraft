//! The timeline: every dated thing in a plan resolved to a month before simulation (docs/07 §5.9).
//! Every date is the same on every Monte Carlo path (R26).
//!
//! Issue #29 owns this file and adds resolution, a pure function:
//!
//! ```text
//! pub fn resolve_timeline(
//!     plan: &Plan,
//!     milestones: &[Milestone],
//!     debts_cleared: &BTreeMap<LiabilityId, YearMonth>,
//! ) -> Result<Timeline, Vec<Issue>>;
//! ```
//!
//! `debts_cleared` is the month each debt's schedule ends (§5.7, issue #30), which `DebtCleared`
//! boundaries need; docs/07 §5.9 first wrote the signature without it. Anchors resolve in
//! dependency order, and a cycle is an `Issue` naming the events in it.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::ids::{EntitlementId, EventId, LiabilityId, MilestoneCode, PersonId};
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
    /// The first month after the last death, so `[start, end)` holds every month in which someone
    /// is alive, the death month included. The grid's last period runs on past it to the end of
    /// that fiscal year (docs/07 §6.6).
    pub end: YearMonth,
    /// Each event's span, clipped to the plan; events entirely before the start are left out.
    pub events: BTreeMap<EventId, EventSpan>,
    /// Every entry, in date order.
    pub entries: Vec<TimelineEntry>,
}
