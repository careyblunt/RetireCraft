// Checks split from `crates/engine/src/model/validation.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: only the checks that name no country are here; the checks that turn on an account kind
// or a plan type belong to the pack (`Jurisdiction::validate`). Each problem is an `Issue` with a
// stable code and the path of the value at fault, not a message string. Added: references by id,
// dates and months, and the event rules of docs/07 §5.9.
//
//! The country-free checks on a household and its scenarios (docs/07 §5.2, §5.6, §6.6). Each
//! problem is an [`Issue`] with a code and a path. The pack's own checks are
//! `Jurisdiction::validate`. Issue #26 owns this file.
//!
//! A household can reach the core through MCP without passing the store, so the checks cover
//! everything a file can get wrong: references that name nothing, ids used twice, ownership shares
//! that don't sum to 1, numbers that aren't finite, and dates and months that don't exist.
//!
//! Codes, all stable: `duplicate_id`, `unknown_reference`, `people_count`, `date_invalid`,
//! `month_invalid`, `not_finite`, `out_of_range`, `shares_not_one`, `duplicate_observation`,
//! `missing_policy`, `unknown_policy`, `unknown_override`, `flow_without_end`,
//! `income_account_missing`, `income_account_role`.

use std::collections::{BTreeMap, BTreeSet};

use crate::debt::Repayment;
use crate::issue::Issue;
use crate::model::account::{Account, AccountPolicy, AllocationRef, ContributionRule, Role};
use crate::model::drawdown::{DrawdownPolicy, PhaseRule, PhaseStart, StackSource};
use crate::model::event::{Effect, Event, EventEnd, EventOverride, Overpayment};
use crate::model::household::{Household, Scenario};
use crate::model::policy::ConversionRule;
use crate::model::stream::{StreamBoundary, StreamDirection, Who};
use crate::spending::{GuardrailMeasure, SpendingRule};
use crate::time::{Date, FiscalYear, YearMonth};

/// Collects issues.
struct Out(Vec<Issue>);

impl Out {
    fn add(&mut self, code: &str, path: &str, message: String) {
        self.0.push(Issue { code: code.to_string(), path: path.to_string(), message, citation: None });
    }

    fn month(&mut self, path: &str, m: YearMonth) {
        if !(1..=12).contains(&m.month) {
            self.add("month_invalid", path, format!("Month {} is not between 1 and 12.", m.month));
        }
    }

    fn date(&mut self, path: &str, d: Date) {
        if !date_exists(d) {
            self.add("date_invalid", path, format!("{}-{:02}-{:02} is not a date.", d.year, d.month, d.day));
        }
    }

    fn finite(&mut self, path: &str, value: f64) -> bool {
        let ok = value.is_finite();
        if !ok {
            self.add("not_finite", path, "A number is needed here.".to_string());
        }
        ok
    }

    /// A finite amount that is not negative.
    fn amount(&mut self, path: &str, value: f64) {
        if self.finite(path, value) && value < 0.0 {
            self.add("out_of_range", path, "This cannot be negative.".to_string());
        }
    }

    /// A finite fraction from 0 to 1.
    fn fraction(&mut self, path: &str, value: f64) {
        if self.finite(path, value) && !(0.0..=1.0).contains(&value) {
            self.add("out_of_range", path, "This must be between 0 and 1.".to_string());
        }
    }

    fn unknown(&mut self, path: &str, what: &str, id: &str) {
        self.add("unknown_reference", path, format!("There is no {what} \"{id}\"."));
    }

    fn duplicates<'a>(&mut self, path: &str, what: &str, ids: impl Iterator<Item = &'a String>) {
        let mut seen = BTreeSet::new();
        for (i, id) in ids.enumerate() {
            if !seen.insert(id.as_str()) {
                self.add("duplicate_id", &format!("{path}[{i}].id"), format!("Two {what} have the id \"{id}\"."));
            }
        }
    }

    fn owners(&mut self, path: &str, owners: &[(String, f64)], people: &BTreeSet<&str>) {
        let mut total = 0.0;
        for (i, (person, share)) in owners.iter().enumerate() {
            if !people.contains(person.as_str()) {
                self.unknown(&format!("{path}[{i}]"), "person", person);
            }
            self.fraction(&format!("{path}[{i}]"), *share);
            total += share;
        }
        if total.is_finite() && (total - 1.0).abs() > 1e-6 {
            self.add("shares_not_one", path, "The owners' shares must add up to 1.".to_string());
        }
    }
}

/// Whether a date exists. A private helper: the shared `Date` helpers are #24's, and this keeps the
/// checks independent of them.
fn date_exists(d: Date) -> bool {
    let leap = (d.year % 4 == 0 && d.year % 100 != 0) || d.year % 400 == 0;
    let days = match d.month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d.day)
}

/// The ids a household's facts name.
struct Ids<'a> {
    people: BTreeSet<&'a str>,
    dependants: BTreeSet<&'a str>,
    accounts: BTreeMap<&'a str, Role>,
    liabilities: BTreeSet<&'a str>,
    properties: BTreeSet<&'a str>,
    entitlements: BTreeSet<&'a str>,
    shared_events: BTreeSet<&'a str>,
}

impl<'a> Ids<'a> {
    fn of(h: &'a Household) -> Self {
        Ids {
            people: h.people.iter().map(|p| p.id.as_str()).collect(),
            dependants: h.dependants.iter().map(|d| d.id.as_str()).collect(),
            accounts: h.accounts.iter().map(|a| (a.id.as_str(), a.role)).collect(),
            liabilities: h.liabilities.iter().map(|l| l.id.as_str()).collect(),
            properties: h.properties.iter().map(|p| p.id.as_str()).collect(),
            entitlements: h.entitlements.iter().map(|e| e.id.as_str()).collect(),
            shared_events: h.events.iter().map(|e| e.id.as_str()).collect(),
        }
    }
}

/// What a boundary or an effect may refer to.
struct Scope<'a> {
    ids: &'a Ids<'a>,
    /// Events a boundary can anchor to.
    events: BTreeSet<&'a str>,
    /// Streams an effect can scale; `None` where there are no streams to check against.
    streams: Option<BTreeSet<&'a str>>,
}

fn boundary(out: &mut Out, scope: &Scope<'_>, path: &str, b: &StreamBoundary) {
    let person = |out: &mut Out, id: &str| {
        if !scope.ids.people.contains(id) {
            out.unknown(path, "person", id);
        }
    };
    match b {
        StreamBoundary::PlanStart | StreamBoundary::PlanEnd => {}
        StreamBoundary::Date(m) => out.month(path, *m),
        StreamBoundary::AtRetirement(id) | StreamBoundary::AtDeath(id) => person(out, id),
        StreamBoundary::BeforeDeath { who, .. } | StreamBoundary::Milestone { who, .. } => person(out, who),
        StreamBoundary::AtAge(who, _) => who_ref(out, scope.ids, path, who),
        StreamBoundary::DebtCleared(id) => {
            if !scope.ids.liabilities.contains(id.as_str()) {
                out.unknown(path, "debt", id);
            }
        }
        StreamBoundary::Event { id, .. } => {
            if !scope.events.contains(id.as_str()) {
                out.unknown(path, "event", id);
            }
        }
    }
}

fn who_ref(out: &mut Out, ids: &Ids<'_>, path: &str, who: &Who) {
    match who {
        Who::Person(id) if !ids.people.contains(id.as_str()) => out.unknown(path, "person", id),
        Who::Dependant(id) if !ids.dependants.contains(id.as_str()) => out.unknown(path, "dependant", id),
        _ => {}
    }
}

fn account_ref(out: &mut Out, ids: &Ids<'_>, path: &str, id: &str) {
    if !ids.accounts.contains_key(id) {
        out.unknown(path, "account", id);
    }
}

fn event(out: &mut Out, scope: &Scope<'_>, path: &str, e: &Event) {
    let ids = scope.ids;
    if let Some(who) = &e.about {
        who_ref(out, ids, &format!("{path}.about"), who);
    }
    boundary(out, scope, &format!("{path}.start"), &e.start);
    if let Some(EventEnd::Until(b)) = &e.end {
        boundary(out, scope, &format!("{path}.end"), b);
    }
    let lasts = e.end.is_some();
    for (i, effect) in e.effects.iter().enumerate() {
        let at = format!("{path}.effects[{i}]");
        match effect {
            Effect::Flow { annual_amount, counterparty, .. } => {
                out.amount(&format!("{at}.annual_amount"), *annual_amount);
                if !lasts {
                    out.add("flow_without_end", &at, "A flow needs an event that has an end.".to_string());
                }
                if let Some(who) = counterparty {
                    who_ref(out, ids, &format!("{at}.counterparty"), who);
                }
            }
            Effect::LumpSum { direction, amount, account, counterparty, .. } => {
                out.amount(&format!("{at}.amount"), *amount);
                if let Some(who) = counterparty {
                    who_ref(out, ids, &format!("{at}.counterparty"), who);
                }
                match (account, direction) {
                    (Some(id), StreamDirection::Income) => match ids.accounts.get(id.as_str()) {
                        Some(Role::Cash | Role::Taxable) => {}
                        Some(_) => out.add(
                            "income_account_role",
                            &format!("{at}.account"),
                            "Money coming in must go to a cash or taxable account.".to_string(),
                        ),
                        None => out.unknown(&format!("{at}.account"), "account", id),
                    },
                    (Some(id), StreamDirection::Expense) => account_ref(out, ids, &format!("{at}.account"), id),
                    (None, StreamDirection::Income) => out.add(
                        "income_account_missing",
                        &at,
                        "Money coming in must name the account it goes to.".to_string(),
                    ),
                    (None, StreamDirection::Expense) => {}
                }
            }
            Effect::ScaleStream { stream, factor } => {
                out.amount(&format!("{at}.factor"), *factor);
                if scope.streams.as_ref().is_some_and(|s| !s.contains(stream.as_str())) {
                    out.unknown(&format!("{at}.stream"), "stream", stream);
                }
            }
            Effect::ScaleContribution { account, factor } => {
                out.amount(&format!("{at}.factor"), *factor);
                account_ref(out, ids, &format!("{at}.account"), account);
            }
            Effect::Overpay { liability, amount, from } => {
                if !ids.liabilities.contains(liability.as_str()) {
                    out.unknown(&format!("{at}.liability"), "debt", liability);
                }
                if let Overpayment::Fixed(v) = amount {
                    out.amount(&format!("{at}.amount"), *v);
                }
                if let Some(id) = from {
                    account_ref(out, ids, &format!("{at}.from"), id);
                }
            }
            Effect::SellProperty { property, share, costs, proceeds_to } => {
                if !ids.properties.contains(property.as_str()) {
                    out.unknown(&format!("{at}.property"), "property", property);
                }
                out.fraction(&format!("{at}.share"), *share);
                out.amount(&format!("{at}.costs"), *costs);
                account_ref(out, ids, &format!("{at}.proceeds_to"), proceeds_to);
            }
            Effect::BuyProperty { property, price, costs, from, loan } => {
                out.owners(&format!("{at}.property.owners"), &property.owners, &ids.people);
                out.amount(&format!("{at}.price"), *price);
                out.amount(&format!("{at}.costs"), *costs);
                if let Some(id) = from {
                    account_ref(out, ids, &format!("{at}.from"), id);
                }
                if let Some(loan) = loan {
                    out.amount(&format!("{at}.loan.amount"), loan.amount);
                    out.finite(&format!("{at}.loan.annual_rate"), loan.annual_rate);
                }
            }
        }
    }
}

fn account(out: &mut Out, path: &str, a: &Account, ids: &Ids<'_>) {
    if !ids.people.contains(a.owner.as_str()) {
        out.unknown(&format!("{path}.owner"), "person", &a.owner);
    }
    out.fraction(&format!("{path}.fee"), a.fee);
    if let AllocationRef::FixedRate(rate) = a.allocation {
        out.finite(&format!("{path}.allocation"), rate);
    }
    let mut months = BTreeSet::new();
    for (i, o) in a.observations.iter().enumerate() {
        let at = format!("{path}.observations[{i}]");
        out.month(&format!("{at}.as_of"), o.as_of);
        out.finite(&format!("{at}.balance"), o.balance);
        if let Some(basis) = o.cost_basis {
            out.amount(&format!("{at}.cost_basis"), basis);
        }
        if !months.insert(o.as_of) {
            out.add(
                "duplicate_observation",
                &format!("{at}.as_of"),
                "Two balances are dated the same month.".to_string(),
            );
        }
    }
}

/// Checks the fiscal year a pack supplies: its start month must be 1 to 12 (code `month_invalid`,
/// path `fiscal_year.start_month`). Neither the household nor a scenario holds one, so the caller
/// that gets it from a pack checks it here before laying the period grid, which cannot report an
/// error itself.
#[must_use]
pub fn validate_fiscal_year(fiscal: FiscalYear) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    out.month("fiscal_year.start_month", YearMonth { year: 0, month: fiscal.start_month });
    out.0
}

/// Checks a household's facts, then each of its scenarios (paths start `scenarios[i]`).
#[must_use]
pub fn validate_household(h: &Household) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    let ids = Ids::of(h);

    out.month("as_of", h.as_of);
    if h.people.is_empty() || h.people.len() > 2 {
        out.add("people_count", "people", "A household has one or two people.".to_string());
    }
    out.duplicates("people", "people", h.people.iter().map(|p| &p.id));
    out.duplicates("dependants", "dependants", h.dependants.iter().map(|d| &d.id));
    out.duplicates("accounts", "accounts", h.accounts.iter().map(|a| &a.id));
    out.duplicates("liabilities", "debts", h.liabilities.iter().map(|l| &l.id));
    out.duplicates("properties", "properties", h.properties.iter().map(|p| &p.id));
    out.duplicates("entitlements", "entitlements", h.entitlements.iter().map(|e| &e.id));
    out.duplicates("events", "events", h.events.iter().map(|e| &e.id));
    out.duplicates("scenarios", "scenarios", h.scenarios.iter().map(|s| &s.id));

    for (i, p) in h.people.iter().enumerate() {
        out.date(&format!("people[{i}].birth"), p.birth);
    }
    for (i, d) in h.dependants.iter().enumerate() {
        out.date(&format!("dependants[{i}].birth"), d.birth);
    }
    for (i, a) in h.accounts.iter().enumerate() {
        account(&mut out, &format!("accounts[{i}]"), a, &ids);
    }
    for (i, l) in h.liabilities.iter().enumerate() {
        let at = format!("liabilities[{i}]");
        out.owners(&format!("{at}.owners"), &l.owners, &ids.people);
        if let Some(property) = &l.secured_on
            && !ids.properties.contains(property.as_str())
        {
            out.unknown(&format!("{at}.secured_on"), "property", property);
        }
        for (j, o) in l.observations.iter().enumerate() {
            out.month(&format!("{at}.observations[{j}].as_of"), o.as_of);
            out.amount(&format!("{at}.observations[{j}].balance"), o.balance);
        }
        for (j, step) in l.rate.iter().enumerate() {
            out.month(&format!("{at}.rate[{j}].from"), step.from);
            out.finite(&format!("{at}.rate[{j}].annual_rate"), step.annual_rate);
        }
        match &l.repayment {
            Repayment::Payment { monthly } => out.amount(&format!("{at}.repayment.monthly"), *monthly),
            Repayment::Term { ends } | Repayment::InterestOnly { ends } => {
                out.month(&format!("{at}.repayment.ends"), *ends);
            }
        }
    }
    for (i, p) in h.properties.iter().enumerate() {
        let at = format!("properties[{i}]");
        out.owners(&format!("{at}.owners"), &p.owners, &ids.people);
        for (j, o) in p.observations.iter().enumerate() {
            out.month(&format!("{at}.observations[{j}].as_of"), o.as_of);
            out.amount(&format!("{at}.observations[{j}].value"), o.value);
        }
        if let Some(basis) = p.cost_basis {
            out.amount(&format!("{at}.cost_basis"), basis);
        }
    }
    for (i, e) in h.entitlements.iter().enumerate() {
        if !ids.people.contains(e.owner.as_str()) {
            out.unknown(&format!("entitlements[{i}].owner"), "person", &e.owner);
        }
    }
    // A shared event may anchor only to shared events: another scenario has no such event. Streams
    // belong to a scenario, so a shared event's stream references are checked in each of them.
    let shared = Scope { ids: &ids, events: ids.shared_events.clone(), streams: None };
    for (i, e) in h.events.iter().enumerate() {
        event(&mut out, &shared, &format!("events[{i}]"), e);
    }
    for (i, s) in h.scenarios.iter().enumerate() {
        scenario_into(&mut out, h, &ids, s, &format!("scenarios[{i}]"));
    }
    out.0
}

/// Checks one scenario against its household's facts (paths start `scenario`). It does not repeat
/// the household's own checks.
#[must_use]
pub fn validate_scenario(h: &Household, s: &Scenario) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    scenario_into(&mut out, h, &Ids::of(h), s, "scenario");
    out.0
}

fn scenario_into(out: &mut Out, h: &Household, ids: &Ids<'_>, s: &Scenario, base: &str) {
    let missing = |out: &mut Out, what: &str, id: &str, key: &str| {
        out.add(
            "missing_policy",
            &format!("{base}.{key}.{id}"),
            format!("The scenario has no policy for {what} \"{id}\"."),
        );
    };
    for p in h.people.iter().filter(|p| !s.people.contains_key(&p.id)) {
        missing(out, "person", &p.id, "people");
    }
    for a in h.accounts.iter().filter(|a| !s.accounts.contains_key(&a.id)) {
        missing(out, "account", &a.id, "accounts");
    }
    for e in h.entitlements.iter().filter(|e| !s.entitlements.contains_key(&e.id)) {
        missing(out, "entitlement", &e.id, "entitlements");
    }
    let stray = |out: &mut Out, what: &str, id: &str, key: &str| {
        out.add(
            "unknown_policy",
            &format!("{base}.{key}.{id}"),
            format!("There is no {what} \"{id}\" for this policy."),
        );
    };
    for id in s.people.keys().filter(|id| !ids.people.contains(id.as_str())) {
        stray(out, "person", id, "people");
    }
    for id in s.accounts.keys().filter(|id| !ids.accounts.contains_key(id.as_str())) {
        stray(out, "account", id, "accounts");
    }
    for id in s.entitlements.keys().filter(|id| !ids.entitlements.contains(id.as_str())) {
        stray(out, "entitlement", id, "entitlements");
    }

    let own: BTreeSet<&str> = s.events.iter().map(|e| e.id.as_str()).collect();
    let streams: BTreeSet<&str> = s.streams.iter().map(|x| x.id.as_str()).collect();
    let scope =
        Scope { ids, events: ids.shared_events.iter().chain(&own).copied().collect(), streams: Some(streams.clone()) };
    let scope = &scope;

    // A scenario's own event may share an id with a shared event only when this scenario switches
    // the shared one off: that is a detached copy (§5.9).
    let mut seen = BTreeSet::new();
    for (i, e) in s.events.iter().enumerate() {
        let off = s.event_overrides.get(&e.id).is_some_and(|o| o.enabled == Some(false));
        if !seen.insert(e.id.as_str()) || (ids.shared_events.contains(e.id.as_str()) && !off) {
            out.add(
                "duplicate_id",
                &format!("{base}.events[{i}].id"),
                format!("Another event has the id \"{}\".", e.id),
            );
        }
    }
    out.duplicates(&format!("{base}.streams"), "streams", s.streams.iter().map(|x| &x.id));
    for (i, e) in s.events.iter().enumerate() {
        event(out, scope, &format!("{base}.events[{i}]"), e);
    }
    // Streams a shared event scales must exist in this scenario, unless it switches the event off.
    for (i, e) in h.events.iter().enumerate() {
        if s.event_overrides.get(&e.id).is_some_and(|o| o.enabled == Some(false)) {
            continue;
        }
        for (j, effect) in e.effects.iter().enumerate() {
            if let Effect::ScaleStream { stream, .. } = effect
                && !streams.contains(stream.as_str())
            {
                out.unknown(&format!("{base}.events[{i}].effects[{j}].stream"), "stream", stream);
            }
        }
    }
    for (id, over) in &s.event_overrides {
        override_checks(out, scope, &format!("{base}.event_overrides.{id}"), id, over);
    }

    for (id, p) in &s.people {
        out.month(&format!("{base}.people.{id}.retirement"), p.retirement);
    }
    for (id, policy) in &s.accounts {
        account_policy(out, scope, &format!("{base}.accounts.{id}"), policy);
    }
    for (i, x) in s.streams.iter().enumerate() {
        let at = format!("{base}.streams[{i}]");
        if let Some(owner) = &x.owner
            && !ids.people.contains(owner.as_str())
        {
            out.unknown(&format!("{at}.owner"), "person", owner);
        }
        out.amount(&format!("{at}.annual_amount"), x.annual_amount);
        if let Some(share) = x.survivor_percentage {
            out.fraction(&format!("{at}.survivor_percentage"), share);
        }
        boundary(out, scope, &format!("{at}.start"), &x.start);
        boundary(out, scope, &format!("{at}.end"), &x.end);
    }

    let a = &s.assumptions;
    out.finite(&format!("{base}.assumptions.inflation"), a.inflation);
    out.fraction(&format!("{base}.assumptions.survivor_expense_factor"), a.survivor_expense_factor);
    if let Some(b) = &a.sweep_surplus_from {
        boundary(out, scope, &format!("{base}.assumptions.sweep_surplus_from"), b);
    }
    if let Some(id) = &a.reinvest_into {
        account_ref(out, ids, &format!("{base}.assumptions.reinvest_into"), id);
    }

    if let DrawdownPolicy::Phased(phases) = &s.drawdown {
        out.duplicates(&format!("{base}.drawdown"), "drawdown phases", phases.iter().map(|p| &p.id));
        for (i, phase) in phases.iter().enumerate() {
            let at = format!("{base}.drawdown[{i}]");
            if let PhaseStart::Boundary(b) = &phase.start {
                boundary(out, scope, &format!("{at}.start"), b);
            }
            if let PhaseRule::FillTarget { person: Some(id), .. } = &phase.rule
                && !ids.people.contains(id.as_str())
            {
                out.unknown(&format!("{at}.rule.person"), "person", id);
            }
            for (j, entry) in phase.stack.iter().enumerate() {
                out.amount(&format!("{at}.stack[{j}].floor"), entry.floor);
                if let StackSource::Account(id) = &entry.source {
                    account_ref(out, ids, &format!("{at}.stack[{j}].source"), id);
                }
            }
        }
    }
    for (i, m) in s.moves.iter().enumerate() {
        boundary(out, scope, &format!("{base}.moves[{i}].from"), &m.from);
    }
    for (i, x) in s.annuities.iter().enumerate() {
        let at = format!("{base}.annuities[{i}]");
        account_ref(out, ids, &format!("{at}.from"), &x.from);
        boundary(out, scope, &format!("{at}.when"), &x.when);
        out.amount(&format!("{at}.rate"), x.rate);
        if let Some((id, share)) = &x.survivor {
            if !ids.people.contains(id.as_str()) {
                out.unknown(&format!("{at}.survivor"), "person", id);
            }
            out.fraction(&format!("{at}.survivor"), *share);
        }
    }
    for (i, c) in s.conversions.iter().enumerate() {
        let at = format!("{base}.conversions[{i}]");
        account_ref(out, ids, &format!("{at}.from"), &c.from);
        account_ref(out, ids, &format!("{at}.to"), &c.to);
        if let Some(id) = &c.pay_tax_from {
            account_ref(out, ids, &format!("{at}.pay_tax_from"), id);
        }
        boundary(out, scope, &format!("{at}.start"), &c.start);
        boundary(out, scope, &format!("{at}.end"), &c.end);
        match &c.rule {
            ConversionRule::FillTarget { person: Some(id), .. } if !ids.people.contains(id.as_str()) => {
                out.unknown(&format!("{at}.rule.person"), "person", id);
            }
            ConversionRule::Fixed { amount, .. } => out.amount(&format!("{at}.rule.amount"), *amount),
            ConversionRule::Spread { total, .. } => out.amount(&format!("{at}.rule.total"), *total),
            ConversionRule::FillTarget { .. } => {}
        }
    }
    if let SpendingRule::Guardrail { measure: GuardrailMeasure::WithdrawalRate { until: Some(b) }, .. } =
        &s.spending_rule
    {
        boundary(out, scope, &format!("{base}.spending_rule.measure.until"), b);
    }
}

fn override_checks(out: &mut Out, scope: &Scope<'_>, path: &str, id: &str, over: &EventOverride) {
    if !scope.ids.shared_events.contains(id) {
        out.add("unknown_override", path, format!("There is no shared event \"{id}\" to override."));
    }
    if let Some(b) = &over.start {
        boundary(out, scope, &format!("{path}.start"), b);
    }
    if let Some(EventEnd::Until(b)) = &over.end {
        boundary(out, scope, &format!("{path}.end"), b);
    }
    if let Some(scale) = over.scale {
        out.amount(&format!("{path}.scale"), scale);
    }
}

fn account_policy(out: &mut Out, scope: &Scope<'_>, path: &str, p: &AccountPolicy) {
    for (i, c) in p.contributions.iter().enumerate() {
        let at = format!("{path}.contributions[{i}]");
        match &c.rule {
            ContributionRule::PercentOfEarnings { percent, .. } => {
                out.fraction(&format!("{at}.rule.percent"), *percent)
            }
            ContributionRule::FlatAmount { amount, .. } => out.amount(&format!("{at}.rule.amount"), *amount),
        }
        boundary(out, scope, &format!("{at}.start"), &c.start);
        boundary(out, scope, &format!("{at}.end"), &c.end);
    }
    for (i, o) in p.one_time.iter().enumerate() {
        let at = format!("{path}.one_time[{i}]");
        out.amount(&format!("{at}.amount"), o.amount);
        boundary(out, scope, &format!("{at}.date"), &o.date);
    }
}
