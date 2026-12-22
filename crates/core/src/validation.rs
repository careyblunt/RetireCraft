// Checks split from `crates/engine/src/model/validation.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: only the checks that name no country are here; the checks that turn on an account kind
// or a plan type belong to the pack (`Jurisdiction::validate`). Each problem is an `Issue` with a
// stable code and the path of the value at fault, not a message string. Added: references by id,
// dates and months, every number checked for being finite, and the event rules of docs/07 §5.9.
// Left out on purpose, because they turn on a country's rules: the cap on what an account takes in
// a year, a contribution to an employer plan outliving the job, and the one-time-contribution
// check for accounts that take outside money.
//
//! The country-free checks on a household and its scenarios (docs/07 §5.2, §5.6, §6.6). Each
//! problem is an [`Issue`] with a code and a path. The pack's own checks are
//! `Jurisdiction::validate`. Issue #26 owns this file.
//!
//! A household can reach the core through MCP without passing the store, so the checks cover
//! everything a file can get wrong: references that name nothing, ids used twice, ownership shares
//! that don't sum to 1, numbers that aren't finite or are out of range, years outside 1900 to
//! 2200, ages over 120, and dates and months that don't exist.
//!
//! Codes, all stable: `duplicate_id`, `unknown_reference`, `people_count`, `date_invalid`,
//! `month_invalid`, `year_out_of_range`, `age_out_of_range`, `not_finite`, `out_of_range`,
//! `shares_not_one`, `duplicate_observation`, `missing_policy`, `unknown_policy`,
//! `unknown_override`, `flow_without_end`, `income_account_missing`, `income_account_role`
//! (a lump sum's account or a property sale's `proceeds_to`), `retirement_before_birth`,
//! `one_time_date`, `survivor_without_owner`, `reinvest_account_role`, `no_phases`,
//! `first_phase_start`; on a pack's own schemas, `advanced_required`; on a plan's pack data,
//! `unknown_person`.

use std::collections::{BTreeMap, BTreeSet};

use crate::debt::Repayment;
use crate::figures::FiguresTimeline;
use crate::issue::Issue;
use crate::juris::Jurisdiction;
use crate::model::account::{Account, AccountPolicy, AllocationRef, ContributionRule, Role};
use crate::model::assumptions::{Assumption, AssumptionSource, Assumptions, Correlation, Tier, TierRates};
use crate::model::drawdown::{DrawdownPolicy, PhaseRule, PhaseStart, StackSource};
use crate::model::event::{Effect, Event, EventEnd, EventOverride, Overpayment};
use crate::model::household::{Household, Scenario};
use crate::model::plan::Plan;
use crate::model::policy::{AnnuityAmount, ConversionRule, Escalation};
use crate::model::stream::{GrowthRule, StreamBoundary, StreamDirection, Who};
use crate::pack_data::PackData;
use crate::returns::{StressReturns, StressSequence, StressStart};
use crate::schema::{FieldSet, FieldSpec, FieldType};
use crate::spending::{GuardrailMeasure, Restore, SpendingRule};
use crate::time::{Date, FiscalYear, YearMonth};

const MIN_YEAR: i32 = 1900;
const MAX_YEAR: i32 = 2200;
const MAX_AGE: u8 = 120;

/// Collects issues.
struct Out(Vec<Issue>);

impl Out {
    fn add(&mut self, code: &str, path: &str, message: String) {
        self.0.push(Issue { code: code.to_string(), path: path.to_string(), message, citation: None });
    }

    fn year(&mut self, path: &str, year: i32) {
        if !(MIN_YEAR..=MAX_YEAR).contains(&year) {
            self.add("year_out_of_range", path, format!("The year must be between {MIN_YEAR} and {MAX_YEAR}."));
        }
    }

    fn month(&mut self, path: &str, m: YearMonth) {
        if !(1..=12).contains(&m.month) {
            self.add("month_invalid", path, format!("Month {} is not between 1 and 12.", m.month));
        }
        self.year(path, m.year);
    }

    fn date(&mut self, path: &str, d: Date) {
        if !date_exists(d) {
            self.add("date_invalid", path, format!("{}-{:02}-{:02} is not a date.", d.year, d.month, d.day));
        }
        self.year(path, d.year);
    }

    fn age(&mut self, path: &str, age: u8) {
        if age > MAX_AGE {
            self.add("age_out_of_range", path, format!("An age cannot be more than {MAX_AGE}."));
        }
    }

    fn finite(&mut self, path: &str, value: f64) -> bool {
        let ok = value.is_finite();
        if !ok {
            self.add("not_finite", path, "A number is needed here.".to_string());
        }
        ok
    }

    fn out_of_range(&mut self, path: &str, message: &str) {
        self.add("out_of_range", path, message.to_string());
    }

    /// A finite amount that is not negative.
    fn amount(&mut self, path: &str, value: f64) {
        if self.finite(path, value) && value < 0.0 {
            self.out_of_range(path, "This cannot be negative.");
        }
    }

    /// A finite fraction from 0 to 1.
    fn fraction(&mut self, path: &str, value: f64) {
        if self.finite(path, value) && !(0.0..=1.0).contains(&value) {
            self.out_of_range(path, "This must be between 0 and 1.");
        }
    }

    /// A finite yearly rate above -100%.
    fn rate(&mut self, path: &str, value: f64) {
        if self.finite(path, value) && value <= -1.0 {
            self.out_of_range(path, "A rate cannot be -100% or lower.");
        }
    }

    fn growth(&mut self, path: &str, growth: &GrowthRule) {
        match growth {
            GrowthRule::Fixed(r) => self.rate(&format!("{path}.Fixed"), *r),
            GrowthRule::Inflation { floor, cap } => {
                if let Some(f) = floor {
                    self.rate(&format!("{path}.Inflation.floor"), *f);
                }
                if let Some(c) = cap {
                    self.rate(&format!("{path}.Inflation.cap"), *c);
                }
                if let (Some(f), Some(c)) = (floor, cap)
                    && f.is_finite()
                    && c.is_finite()
                    && f > c
                {
                    self.out_of_range(path, "The floor cannot be above the cap.");
                }
            }
            GrowthRule::None => {}
        }
    }

    /// Each tier's rate that is entered; one not entered is checked by [`sources`].
    fn tiers(&mut self, path: &str, rates: &TierRates, volatility: bool) {
        for tier in Tier::ALL {
            let Some(v) = *rates.get(tier) else { continue };
            let at = format!("{path}.{}", tier.name());
            if volatility {
                self.fraction(&at, v);
            } else {
                self.rate(&at, v);
            }
        }
    }

    fn repayment(&mut self, path: &str, repayment: &Repayment) {
        match repayment {
            Repayment::Payment { monthly } => self.amount(&format!("{path}.monthly"), *monthly),
            Repayment::Term { ends } | Repayment::InterestOnly { ends } => self.month(&format!("{path}.ends"), *ends),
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

    fn owners(&mut self, path: &str, owners: &[(String, f64)], people: &BTreeSet<String>) {
        let mut total = 0.0;
        let mut seen = BTreeSet::new();
        for (i, (person, share)) in owners.iter().enumerate() {
            if !people.contains(person.as_str()) {
                self.unknown(&format!("{path}[{i}]"), "person", person);
            }
            if !seen.insert(person.as_str()) {
                self.add("duplicate_id", &format!("{path}[{i}]"), format!("\"{person}\" is listed twice."));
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

/// Months since year 0, for comparing two months.
fn month_index(year: i32, month: u8) -> i64 {
    i64::from(year) * 12 + i64::from(month)
}

/// The ids a household's facts name.
struct Ids {
    people: BTreeSet<String>,
    dependants: BTreeSet<String>,
    accounts: BTreeMap<String, Role>,
    liabilities: BTreeSet<String>,
    properties: BTreeSet<String>,
    entitlements: BTreeSet<String>,
    shared_events: BTreeSet<String>,
}

impl Ids {
    fn of(h: &Household) -> Self {
        Ids {
            people: h.people.iter().map(|p| p.id.clone()).collect(),
            dependants: h.dependants.iter().map(|d| d.id.clone()).collect(),
            accounts: h.accounts.iter().map(|a| (a.id.clone(), a.role)).collect(),
            liabilities: h.liabilities.iter().map(|l| l.id.clone()).collect(),
            properties: h.properties.iter().map(|p| p.id.clone()).collect(),
            entitlements: h.entitlements.iter().map(|e| e.id.clone()).collect(),
            shared_events: h.events.iter().map(|e| e.id.clone()).collect(),
        }
    }
}

/// What a boundary or an effect may refer to.
struct Scope<'a> {
    ids: &'a Ids,
    /// Events a boundary can anchor to.
    events: BTreeSet<String>,
    /// Streams an effect can scale; `None` where there are no streams to check against.
    streams: Option<BTreeSet<String>>,
    /// Properties and debts, with those events create.
    properties: BTreeSet<String>,
    liabilities: BTreeSet<String>,
}

/// The property and debt ids the events create.
fn planned(events: &[Event]) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut properties = BTreeSet::new();
    let mut liabilities = BTreeSet::new();
    for effect in events.iter().flat_map(|e| &e.effects) {
        if let Effect::BuyProperty { property, loan, .. } = effect {
            properties.insert(property.id.clone());
            liabilities.extend(loan.iter().map(|l| l.id.clone()));
        }
    }
    (properties, liabilities)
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
        StreamBoundary::AtAge(who, age) => {
            who_ref(out, scope.ids, path, who);
            out.age(path, *age);
        }
        StreamBoundary::DebtCleared(id) => {
            if !scope.liabilities.contains(id.as_str()) {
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

fn who_ref(out: &mut Out, ids: &Ids, path: &str, who: &Who) {
    match who {
        Who::Person(id) if !ids.people.contains(id.as_str()) => out.unknown(path, "person", id),
        Who::Dependant(id) if !ids.dependants.contains(id.as_str()) => out.unknown(path, "dependant", id),
        _ => {}
    }
}

fn account_ref(out: &mut Out, ids: &Ids, path: &str, id: &str) {
    if !ids.accounts.contains_key(id) {
        out.unknown(path, "account", id);
    }
}

/// An account that money placed by an event enters: it must exist and be a cash or taxable
/// account. Money placed this way skips the pack's `contribute`, so in a tax-advantaged account it
/// would skip every limit and relief.
/// `what` says what is being placed, such as "Money coming in" or "Sale proceeds".
fn deposit_account(out: &mut Out, ids: &Ids, path: &str, what: &str, id: &str) {
    match ids.accounts.get(id) {
        Some(Role::Cash | Role::Taxable) => {}
        Some(_) => out.add(
            "income_account_role",
            path,
            format!("{what} can't go to `{id}`: it must be a cash or taxable account."),
        ),
        None => out.unknown(path, "account", id),
    }
}

/// `taken` holds the property and debt ids events have created so far, for clashes.
fn event(out: &mut Out, scope: &Scope<'_>, taken: &mut BTreeSet<String>, path: &str, e: &Event) {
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
            Effect::Flow { annual_amount, growth, counterparty, .. } => {
                out.amount(&format!("{at}.annual_amount"), *annual_amount);
                out.growth(&format!("{at}.growth"), growth);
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
                    (Some(id), StreamDirection::Income) => {
                        deposit_account(out, ids, &format!("{at}.account"), "Money coming in", id)
                    }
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
                if !scope.liabilities.contains(liability.as_str()) {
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
                if !scope.properties.contains(property.as_str()) {
                    out.unknown(&format!("{at}.property"), "property", property);
                }
                out.fraction(&format!("{at}.share"), *share);
                out.amount(&format!("{at}.costs"), *costs);
                deposit_account(out, ids, &format!("{at}.proceeds_to"), "Sale proceeds", proceeds_to);
            }
            Effect::BuyProperty { property, price, costs, from, loan } => {
                let new_property = format!("property:{}", property.id);
                if ids.properties.contains(property.id.as_str()) || !taken.insert(new_property) {
                    out.add(
                        "duplicate_id",
                        &format!("{at}.property.id"),
                        format!("Another property has the id \"{}\".", property.id),
                    );
                }
                out.owners(&format!("{at}.property.owners"), &property.owners, &ids.people);
                out.growth(&format!("{at}.property.growth"), &property.growth);
                out.amount(&format!("{at}.price"), *price);
                out.amount(&format!("{at}.costs"), *costs);
                if let Some(id) = from {
                    account_ref(out, ids, &format!("{at}.from"), id);
                }
                if let Some(loan) = loan {
                    let new_loan = format!("debt:{}", loan.id);
                    if ids.liabilities.contains(loan.id.as_str()) || !taken.insert(new_loan) {
                        out.add(
                            "duplicate_id",
                            &format!("{at}.loan.id"),
                            format!("Another debt has the id \"{}\".", loan.id),
                        );
                    }
                    out.amount(&format!("{at}.loan.amount"), loan.amount);
                    out.rate(&format!("{at}.loan.annual_rate"), loan.annual_rate);
                    out.repayment(&format!("{at}.loan.repayment"), &loan.repayment);
                }
            }
        }
    }
}

fn account(out: &mut Out, path: &str, a: &Account, ids: &Ids) {
    if !ids.people.contains(a.owner.as_str()) {
        out.unknown(&format!("{path}.owner"), "person", &a.owner);
    }
    out.fraction(&format!("{path}.fee"), a.fee);
    if let AllocationRef::FixedRate(rate) = a.allocation {
        out.rate(&format!("{path}.allocation"), rate);
    }
    let mut months = BTreeSet::new();
    for (i, o) in a.observations.iter().enumerate() {
        let at = format!("{path}.observations[{i}]");
        out.month(&format!("{at}.as_of"), o.as_of);
        out.amount(&format!("{at}.balance"), o.balance);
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
    if !(1..=12).contains(&fiscal.start_month) {
        out.add(
            "month_invalid",
            "fiscal_year.start_month",
            format!("Month {} is not between 1 and 12.", fiscal.start_month),
        );
    }
    out.0
}

/// Checks the fields of one of a pack's schemas, at `path` (such as `person_fields`), and of the
/// groups inside it: a field may not be both required and advanced (code `advanced_required`,
/// path `<path>.<field>`), since the form that creates a household asks no advanced field and a
/// required one would leave it unable to finish (§11.3, #428); nor both required and limited to
/// regions (`required_in_regions`), since a household out of them would be asked nothing it must
/// answer (#626). Only the fields of a set are region-filtered: a group's inner fields are not.
#[must_use]
pub fn validate_field_set(path: &str, set: &FieldSet) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    field_set(&mut out, path, &set.fields);
    out.0
}

fn field_set(out: &mut Out, path: &str, fields: &[FieldSpec]) {
    for field in fields {
        let here = format!("{path}.{}", field.name);
        if field.required && field.advanced {
            out.add(
                "advanced_required",
                &here,
                format!("The field {} is required, so it can't be advanced.", field.name),
            );
        }
        if field.required && !field.regions.is_empty() {
            out.add(
                "required_in_regions",
                &here,
                format!("The field {} is required, so it can't apply to some regions only.", field.name),
            );
        }
        if let FieldType::Group { fields: inner, .. } = &field.ty {
            field_set(out, &here, &inner.fields);
        }
    }
}

/// Checks every schema a pack declares ([`validate_field_set`]): its person, dependant, property
/// and scenario fields, and each account and entitlement kind's fact and policy fields. Paths
/// start `person_fields`, `dependant_fields`, `property_fields`, `scenario_fields`,
/// `kinds.<id>.fields`, `kinds.<id>.policy_fields`, `entitlement_kinds.<id>.fields` and
/// `entitlement_kinds.<id>.policy_fields`. The registry of packs keeps a pack with a problem apart, as refused.
#[must_use]
pub fn validate_pack_schemas(pack: &dyn Jurisdiction) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    field_set(&mut out, "person_fields", &pack.person_fields().fields);
    field_set(&mut out, "dependant_fields", &pack.dependant_fields().fields);
    field_set(&mut out, "property_fields", &pack.property_schema());
    field_set(&mut out, "scenario_fields", &pack.scenario_fields().fields);
    for kind in pack.kinds() {
        field_set(&mut out, &format!("kinds.{}.fields", kind.id), &kind.fields.fields);
        field_set(&mut out, &format!("kinds.{}.policy_fields", kind.id), &kind.policy_fields.fields);
    }
    for kind in pack.entitlement_kinds() {
        field_set(&mut out, &format!("entitlement_kinds.{}.fields", kind.id), &kind.fields.fields);
        field_set(&mut out, &format!("entitlement_kinds.{}.policy_fields", kind.id), &kind.policy_fields.fields);
    }
    out.0
}

/// Checks that each [`FieldType::Person`] value in `data`, the pack data of one place a schema
/// applies, found at `path`, is the id of one of `people`: one that isn't, or isn't text, is
/// refused at that field (code `unknown_person`, path `<path>.<field>`), and so is one inside a
/// group of fields. A field left out is not checked here: whether it may be is the pack's to say.
#[must_use]
pub fn validate_person_fields(path: &str, set: &FieldSet, data: &PackData, people: &BTreeSet<String>) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    person_values(&mut out, path, &set.fields, &data.0, people);
    out.0
}

fn person_values(out: &mut Out, path: &str, fields: &[FieldSpec], data: &serde_json::Value, people: &BTreeSet<String>) {
    for field in fields {
        let Some(value) = data.get(field.name).filter(|v| !v.is_null()) else { continue };
        let here = format!("{path}.{}", field.name);
        match &field.ty {
            FieldType::Person => match value.as_str() {
                Some(id) if people.contains(id) => {}
                Some(id) => out.add("unknown_person", &here, format!("There is no person \"{id}\" in the household.")),
                None => {
                    out.add("unknown_person", &here, "This field takes the id of a person in the household.".into())
                }
            },
            FieldType::Group { fields: inner, .. } => person_values(out, &here, &inner.fields, value, people),
            _ => {}
        }
    }
}

/// Every [`FieldType::Person`] problem in a plan's pack data ([`validate_person_fields`]), each
/// place checked against the pack's schema for it: the scenario's decisions (`pack`), each
/// person's, dependant's and property's facts, a property an event buys, and each account's and
/// entitlement's facts and policy decisions under their kind's schemas.
#[must_use]
pub fn validate_plan_people(pack: &dyn Jurisdiction, plan: &Plan) -> Vec<Issue> {
    let people: BTreeSet<String> = plan.people.iter().map(|p| p.person.id.clone()).collect();
    let mut found = Vec::new();
    // A field out of region for the household is ignored; the stored value stays (#626).
    let regions = plan.regions();
    let mut check = |path: &str, set: &FieldSet, data: &PackData| {
        found.extend(validate_person_fields(path, set, &set.data_in_regions(data, &regions), &people));
    };
    check("pack", pack.scenario_fields(), &plan.pack);
    for (i, p) in plan.people.iter().enumerate() {
        check(&format!("people[{i}].person.pack"), pack.person_fields(), &p.person.pack);
    }
    for (i, d) in plan.dependants.iter().enumerate() {
        check(&format!("dependants[{i}].pack"), pack.dependant_fields(), &d.pack);
    }
    let property = FieldSet { fields: pack.property_schema() };
    for (i, p) in plan.properties.iter().enumerate() {
        check(&format!("properties[{i}].pack"), &property, &p.pack);
    }
    for (at, data) in crate::model::plan::bought_property_facts(plan) {
        check(&at, &property, data);
    }
    let kinds = pack.kinds();
    for (i, a) in plan.accounts.iter().enumerate() {
        if let Some(kind) = kinds.iter().find(|k| k.id == a.account.kind) {
            check(&format!("accounts[{i}].account.pack"), &kind.fields, &a.account.pack);
            check(&format!("accounts[{i}].policy.pack"), &kind.policy_fields, &a.policy.pack);
        }
    }
    let entitlement_kinds = pack.entitlement_kinds();
    for (i, e) in plan.entitlements.iter().enumerate() {
        if let Some(kind) = entitlement_kinds.iter().find(|k| k.id == e.entitlement.kind) {
            check(&format!("entitlements[{i}].entitlement.pack"), &kind.fields, &e.entitlement.pack);
            check(&format!("entitlements[{i}].policy.pack"), &kind.policy_fields, &e.policy.pack);
        }
    }
    found
}

/// Checks a plan as a whole: the pack's own checks (`Jurisdiction::validate`), then the core's on
/// the pack data's people ([`validate_plan_people`]), leaving out a core problem at a path the
/// pack has already refused, so one fault is said once.
#[must_use]
pub fn validate_plan(pack: &dyn Jurisdiction, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue> {
    let mut issues = pack.validate(plan, figs);
    let core: Vec<Issue> =
        validate_plan_people(pack, plan).into_iter().filter(|c| !issues.iter().any(|i| i.path == c.path)).collect();
    issues.extend(core);
    issues
}

/// Checks a household's facts, then each of its scenarios (paths start `scenarios[i]`). A scenario
/// is checked against the household's own facts; shared events are checked once, at `events[i]`.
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
            out.rate(&format!("{at}.rate[{j}].annual_rate"), step.annual_rate);
        }
        out.repayment(&format!("{at}.repayment"), &l.repayment);
    }
    for (i, p) in h.properties.iter().enumerate() {
        let at = format!("properties[{i}]");
        out.owners(&format!("{at}.owners"), &p.owners, &ids.people);
        out.growth(&format!("{at}.growth"), &p.growth);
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
    let (planned_properties, planned_liabilities) = planned(&h.events);
    let shared = Scope {
        ids: &ids,
        events: ids.shared_events.clone(),
        streams: None,
        properties: ids.properties.union(&planned_properties).cloned().collect(),
        liabilities: ids.liabilities.union(&planned_liabilities).cloned().collect(),
    };
    let mut taken = BTreeSet::new();
    for (i, e) in h.events.iter().enumerate() {
        event(&mut out, &shared, &mut taken, &format!("events[{i}]"), e);
    }
    for (i, s) in h.scenarios.iter().enumerate() {
        scenario_into(&mut out, h, &ids, s, &format!("scenarios[{i}]"));
    }
    out.0
}

/// Checks one scenario against its household's facts (paths start `scenario`). It does not repeat
/// the household's own checks or those of its shared events, except for what a shared event
/// refers to in this scenario: the streams it scales.
#[must_use]
pub fn validate_scenario(h: &Household, s: &Scenario) -> Vec<Issue> {
    let mut out = Out(Vec::new());
    scenario_into(&mut out, h, &Ids::of(h), s, "scenario");
    out.0
}

/// The policies `h` needs that `s` doesn't have, with paths under `base` (`scenario` or
/// `scenarios[i]`). `compose` returns these, and validation reports the same ones.
pub(crate) fn missing_policies(h: &Household, s: &Scenario, base: &str) -> Vec<Issue> {
    let issue = |what: &str, key: &str, id: &str| Issue {
        code: "missing_policy".to_string(),
        path: format!("{base}.{key}.{id}"),
        message: format!("The scenario has no policy for {what} \"{id}\"."),
        citation: None,
    };
    let people = h.people.iter().filter(|p| !s.people.contains_key(&p.id)).map(|p| issue("person", "people", &p.id));
    let accounts =
        h.accounts.iter().filter(|a| !s.accounts.contains_key(&a.id)).map(|a| issue("account", "accounts", &a.id));
    let entitlements = h
        .entitlements
        .iter()
        .filter(|e| !s.entitlements.contains_key(&e.id))
        .map(|e| issue("entitlement", "entitlements", &e.id));
    people.chain(accounts).chain(entitlements).collect()
}

fn scenario_into(out: &mut Out, h: &Household, ids: &Ids, s: &Scenario, base: &str) {
    out.0.extend(missing_policies(h, s, base));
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

    let is_off = |id: &str| s.event_overrides.get(id).is_some_and(|o| o.enabled == Some(false));
    // Shared events this scenario keeps, and its own events (a detached copy takes the place of the
    // shared event it switched off).
    let mut events: BTreeSet<String> = ids.shared_events.iter().filter(|id| !is_off(id)).cloned().collect();
    events.extend(s.events.iter().map(|e| e.id.clone()));
    let (shared_properties, shared_liabilities) = planned(&h.events);
    let (own_properties, own_liabilities) = planned(&s.events);
    let scope = Scope {
        ids,
        events,
        streams: Some(s.streams.iter().map(|x| x.id.clone()).collect()),
        properties: [&ids.properties, &shared_properties, &own_properties].into_iter().flatten().cloned().collect(),
        liabilities: [&ids.liabilities, &shared_liabilities, &own_liabilities].into_iter().flatten().cloned().collect(),
    };
    let scope = &scope;

    // A scenario's own event may share an id with a shared event only when this scenario switches
    // the shared one off: that is a detached copy (§5.9).
    let mut seen = BTreeSet::new();
    for (i, e) in s.events.iter().enumerate() {
        if !seen.insert(e.id.as_str()) || (ids.shared_events.contains(e.id.as_str()) && !is_off(&e.id)) {
            out.add(
                "duplicate_id",
                &format!("{base}.events[{i}].id"),
                format!("Another event has the id \"{}\".", e.id),
            );
        }
    }
    out.duplicates(&format!("{base}.streams"), "streams", s.streams.iter().map(|x| &x.id));
    // The property and debt ids shared events create are already taken.
    let mut taken: BTreeSet<String> = shared_properties
        .iter()
        .map(|id| format!("property:{id}"))
        .chain(shared_liabilities.iter().map(|id| format!("debt:{id}")))
        .collect();
    for (i, e) in s.events.iter().enumerate() {
        event(out, scope, &mut taken, &format!("{base}.events[{i}]"), e);
    }
    // Streams a shared event scales must exist in this scenario, unless it switches the event off.
    // The path is the shared event's, at the household level.
    if let Some(streams) = &scope.streams {
        for (i, e) in h.events.iter().enumerate().filter(|(_, e)| !is_off(&e.id)) {
            for (j, effect) in e.effects.iter().enumerate() {
                if let Effect::ScaleStream { stream, .. } = effect
                    && !streams.contains(stream.as_str())
                {
                    out.add(
                        "unknown_reference",
                        &format!("events[{i}].effects[{j}].stream"),
                        format!("There is no stream \"{stream}\" in scenario \"{}\".", s.id),
                    );
                }
            }
        }
    }
    for (id, over) in &s.event_overrides {
        override_checks(out, scope, &format!("{base}.event_overrides.{id}"), id, over);
    }

    for (id, p) in &s.people {
        let at = format!("{base}.people.{id}");
        out.month(&format!("{at}.retirement"), p.retirement);
        out.age(&format!("{at}.life_expectancy_age"), p.life_expectancy_age);
        if let Some(person) = h.people.iter().find(|x| x.id == *id)
            && month_index(p.retirement.year, p.retirement.month) <= month_index(person.birth.year, person.birth.month)
        {
            out.add(
                "retirement_before_birth",
                &format!("{at}.retirement"),
                "Retirement must be after the birth.".to_string(),
            );
        }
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
        out.growth(&format!("{at}.growth"), &x.growth);
        if let Some(share) = x.survivor_percentage {
            out.fraction(&format!("{at}.survivor_percentage"), share);
            if x.owner.is_none() {
                out.add(
                    "survivor_without_owner",
                    &format!("{at}.survivor_percentage"),
                    "A survivor's share needs a stream with an owner.".to_string(),
                );
            }
        }
        boundary(out, scope, &format!("{at}.start"), &x.start);
        boundary(out, scope, &format!("{at}.end"), &x.end);
    }

    assumptions(out, scope, &format!("{base}.assumptions"), s);
    drawdown(out, scope, &format!("{base}.drawdown"), &s.drawdown);
    for (i, m) in s.moves.iter().enumerate() {
        boundary(out, scope, &format!("{base}.moves[{i}].from"), &m.from);
    }
    for (i, x) in s.annuities.iter().enumerate() {
        let at = format!("{base}.annuities[{i}]");
        account_ref(out, ids, &format!("{at}.from"), &x.from);
        boundary(out, scope, &format!("{at}.when"), &x.when);
        match x.amount {
            AnnuityAmount::Share(v) => out.fraction(&format!("{at}.amount"), v),
            AnnuityAmount::Fixed(v) => out.amount(&format!("{at}.amount"), v),
        }
        out.amount(&format!("{at}.rate"), x.rate);
        if let Escalation::Fixed(r) = x.escalation {
            out.rate(&format!("{at}.escalation"), r);
        }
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
            ConversionRule::Fixed { amount, growth } => {
                out.amount(&format!("{at}.rule.amount"), *amount);
                out.growth(&format!("{at}.rule.growth"), growth);
            }
            ConversionRule::Spread { total, .. } => out.amount(&format!("{at}.rule.total"), *total),
            ConversionRule::FillTarget { .. } => {}
        }
    }
    spending_rule(out, scope, &format!("{base}.spending_rule"), &s.spending_rule);
    for (i, x) in s.stress.iter().enumerate() {
        stress(out, scope, &format!("{base}.stress[{i}]"), x);
    }
}

fn assumptions(out: &mut Out, scope: &Scope<'_>, path: &str, s: &Scenario) {
    let a = &s.assumptions;
    sources(out, path, a);
    if let Some(inflation) = a.inflation {
        out.rate(&format!("{path}.inflation"), inflation);
    }
    out.tiers(&format!("{path}.returns"), &a.returns, false);
    out.tiers(&format!("{path}.volatility"), &a.volatility, true);
    if let Some(factor) = a.survivor_expense_factor {
        out.fraction(&format!("{path}.survivor_expense_factor"), factor);
    }
    let correlation = |out: &mut Out, at: &str, v: f64| {
        if out.finite(at, v) && !(-1.0..=1.0).contains(&v) {
            out.out_of_range(at, "A correlation is between -1 and 1.");
        }
    };
    match &a.correlation {
        None => {}
        Some(Correlation::Uniform(v)) => correlation(out, &format!("{path}.correlation"), *v),
        Some(Correlation::Matrix(rows)) => {
            if rows.len() != 5 || rows.iter().any(|r| r.len() != 5) {
                out.out_of_range(&format!("{path}.correlation"), "The matrix must be 5 by 5, one row for each tier.");
            }
            for (i, row) in rows.iter().enumerate() {
                for (j, v) in row.iter().enumerate() {
                    correlation(out, &format!("{path}.correlation[{i}][{j}]"), *v);
                }
            }
        }
    }
    if let Some(b) = &a.sweep_surplus_from {
        boundary(out, scope, &format!("{path}.sweep_surplus_from"), b);
    }
    if let Some(id) = &a.reinvest_into {
        let at = format!("{path}.reinvest_into");
        match scope.ids.accounts.get(id.as_str()) {
            Some(Role::Cash | Role::Taxable) => {}
            Some(_) => out.add(
                "reinvest_account_role",
                &at,
                "Leftover income can only be reinvested in a cash or taxable account.".to_string(),
            ),
            None => out.unknown(&at, "account", id),
        }
    }
}

/// Each source agrees with its value (§11.8): `NotEntered` exactly where there is no value, and a citation names a pack
/// and a source.
fn sources(out: &mut Out, path: &str, a: &Assumptions) {
    for assumption in Assumption::all() {
        let at = format!("{path}.sources.{}", assumption.path());
        match (a.is_entered(assumption), a.source(assumption)) {
            (true, AssumptionSource::NotEntered) => out.add(
                "assumption_source_mismatch",
                &at,
                "The assumption has a value, so its source can't be \"not entered\".".to_owned(),
            ),
            (false, AssumptionSource::Entered | AssumptionSource::Cited { .. }) => out.add(
                "assumption_source_mismatch",
                &at,
                "The assumption is not entered, so its source must be \"not entered\".".to_owned(),
            ),
            (true, AssumptionSource::Cited { pack, source, .. })
                if pack.trim().is_empty() || source.trim().is_empty() =>
            {
                out.add("assumption_source_mismatch", &at, "A cited source names its pack and its source.".to_owned())
            }
            _ => {}
        }
    }
}

fn drawdown(out: &mut Out, scope: &Scope<'_>, path: &str, policy: &DrawdownPolicy) {
    let DrawdownPolicy::Phased(phases) = policy else {
        return;
    };
    let Some(first) = phases.first() else {
        out.add("no_phases", path, "A phased drawdown needs at least one phase.".to_string());
        return;
    };
    if first.start != PhaseStart::Boundary(StreamBoundary::PlanStart) {
        out.add(
            "first_phase_start",
            &format!("{path}[0].start"),
            "The first phase must start at the plan's start.".to_string(),
        );
    }
    out.duplicates(path, "drawdown phases", phases.iter().map(|p| &p.id));
    for (i, phase) in phases.iter().enumerate() {
        let at = format!("{path}[{i}]");
        if let PhaseStart::Boundary(b) = &phase.start {
            boundary(out, scope, &format!("{at}.start"), b);
        }
        if let PhaseRule::FillTarget { person: Some(id), .. } = &phase.rule
            && !scope.ids.people.contains(id.as_str())
        {
            out.unknown(&format!("{at}.rule.person"), "person", id);
        }
        let mut sources = BTreeSet::new();
        for (j, entry) in phase.stack.iter().enumerate() {
            let here = format!("{at}.stack[{j}]");
            out.amount(&format!("{here}.floor"), entry.floor);
            if let StackSource::Account(id) = &entry.source {
                account_ref(out, scope.ids, &format!("{here}.source"), id);
            }
            if !sources.insert(format!("{:?}", entry.source)) {
                out.add("duplicate_id", &format!("{here}.source"), "The phase lists this source twice.".to_string());
            }
        }
    }
}

fn spending_rule(out: &mut Out, scope: &Scope<'_>, path: &str, rule: &SpendingRule) {
    let SpendingRule::Guardrail { measure, trigger, release, cut, restore } = rule else {
        return;
    };
    for (name, v) in [("trigger", trigger), ("release", release)] {
        if out.finite(&format!("{path}.{name}"), *v) && *v <= 0.0 {
            out.out_of_range(&format!("{path}.{name}"), "This must be more than zero.");
        }
    }
    out.fraction(&format!("{path}.cut"), *cut);
    if let Restore::InSteps(share) = restore {
        out.fraction(&format!("{path}.restore"), *share);
    }
    if let GuardrailMeasure::WithdrawalRate { until: Some(b) } = measure {
        boundary(out, scope, &format!("{path}.measure.until"), b);
    }
}

fn stress(out: &mut Out, scope: &Scope<'_>, path: &str, x: &StressSequence) {
    match &x.start {
        StressStart::Boundary(b) => boundary(out, scope, &format!("{path}.start"), b),
        StressStart::Offset(_) => {}
    }
    if x.years == 0 {
        out.out_of_range(&format!("{path}.years"), "A stress test lasts at least one year.");
    }
    match &x.returns {
        StressReturns::AllTiers(r) => out.rate(&format!("{path}.returns"), *r),
        StressReturns::PerTier(rates) => out.tiers(&format!("{path}.returns"), &TierRates::from(*rates), false),
    }
    if let Some(i) = x.inflation {
        out.rate(&format!("{path}.inflation"), i);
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
    let mut ids = BTreeSet::new();
    for (i, c) in p.contributions.iter().enumerate() {
        let at = format!("{path}.contributions[{i}]");
        if !ids.insert(c.id.as_str()) {
            out.add("duplicate_id", &format!("{at}.id"), format!("Two contributions have the id \"{}\".", c.id));
        }
        match &c.rule {
            ContributionRule::PercentOfEarnings { percent, step_up } => {
                out.fraction(&format!("{at}.rule.percent"), *percent);
                if let Some(step) = step_up {
                    let up = format!("{at}.rule.step_up");
                    if out.finite(&format!("{up}.points_per_year"), step.points_per_year) && step.points_per_year <= 0.0
                    {
                        out.out_of_range(&format!("{up}.points_per_year"), "A step-up must be more than zero.");
                    }
                    out.fraction(&format!("{up}.cap"), step.cap);
                    if step.cap.is_finite() && percent.is_finite() && step.cap < *percent {
                        out.out_of_range(&format!("{up}.cap"), "The cap cannot be below the starting percentage.");
                    }
                }
            }
            ContributionRule::FlatAmount { amount, growth } => {
                out.amount(&format!("{at}.rule.amount"), *amount);
                out.growth(&format!("{at}.rule.growth"), growth);
            }
            ContributionRule::PackMaximum => {}
        }
        boundary(out, scope, &format!("{at}.start"), &c.start);
        boundary(out, scope, &format!("{at}.end"), &c.end);
    }
    for (i, o) in p.one_time.iter().enumerate() {
        let at = format!("{path}.one_time[{i}]");
        if !ids.insert(o.id.as_str()) {
            out.add("duplicate_id", &format!("{at}.id"), format!("Two contributions have the id \"{}\".", o.id));
        }
        out.amount(&format!("{at}.amount"), o.amount);
        out.growth(&format!("{at}.growth"), &o.growth);
        boundary(out, scope, &format!("{at}.date"), &o.date);
        // The plan start moves each time balances are refreshed, so the same lump sum would land
        // again; the plan end is never projected, so it would never land.
        if matches!(o.date, StreamBoundary::PlanStart | StreamBoundary::PlanEnd) {
            out.add(
                "one_time_date",
                &format!("{at}.date"),
                "A one-time contribution needs a month or an event to land on.".to_string(),
            );
        }
    }
    if let Some(e) = &p.employer {
        let at = format!("{path}.employer");
        out.fraction(&format!("{at}.fixed_percent"), e.fixed_percent);
        let mut covered = 0.0;
        for (i, t) in e.tiers.iter().enumerate() {
            let tier = format!("{at}.tiers[{i}]");
            if out.finite(&format!("{tier}.employee_percent"), t.employee_percent)
                && !(t.employee_percent > 0.0 && t.employee_percent <= 1.0)
            {
                out.out_of_range(&format!("{tier}.employee_percent"), "This must be more than 0 and at most 1.");
            }
            out.amount(&format!("{tier}.match_percent"), t.match_percent);
            covered += t.employee_percent;
        }
        if covered.is_finite() && covered > 1.0 + 1e-9 {
            out.out_of_range(&format!("{at}.tiers"), "The tiers cover more than all of the earnings.");
        }
    }
}
