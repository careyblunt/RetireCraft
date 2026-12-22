//! The typed results and arguments of the household operations the screens call (docs/07 §11.7 C2): `get_household`,
//! which the Overview reads too, `list_kinds`, `debt_schedule` and a removal's preview, and the household's accounts,
//! debts and property as the `add_*` and `update_*` operations take them back; and events, their overrides and the
//! timeline (`list_events`, `list_timeline`, `list_milestones` and the event edits).
//!
//! An item a screen sends back whole (an account, a debt, a property) keeps every field it does not name in `rest`, so
//! an update never drops what the screen does not show. A result that no longer matches is a test failure in
//! `tests/it/accounts.rs`, not a surprise at run time.

use crate::shell::results::Month;
use retirecraft_ops::{Assumption, Tier};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// `get_household`: the whole household as the session has it.
#[derive(Clone, Debug, Deserialize)]
pub struct HouseholdResult {
    /// The household.
    pub household: HouseholdData,
}

/// The parts of a household the two screens show.
#[derive(Clone, Debug, Deserialize)]
pub struct HouseholdData {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Whether it is a sample.
    #[serde(default)]
    pub sample: bool,
    /// The ISO 4217 code of its money.
    pub currency: String,
    /// The pack it plans under, and its region.
    #[serde(default)]
    pub jurisdiction: JurisdictionData,
    /// The month its facts describe.
    pub as_of: Month,
    /// Its people.
    pub people: Vec<PersonRow>,
    /// Its dependants.
    #[serde(default)]
    pub dependants: Vec<DependantRow>,
    /// Its accounts.
    pub accounts: Vec<AccountItem>,
    /// Its entitlements.
    #[serde(default)]
    pub entitlements: Vec<EntitlementItem>,
    /// Its debts.
    pub liabilities: Vec<DebtItem>,
    /// Its property.
    pub properties: Vec<PropertyItem>,
    /// Its scenarios.
    pub scenarios: Vec<ScenarioItem>,
    /// The pack's names for its account roles, as `list_kinds` gives them (#595): not part of `get_household`, filled
    /// in when the screens read the household ([`super::common::read_household`]).
    #[serde(default)]
    pub role_names: Vec<RoleName>,
    /// Whether the pack lets an annuity purchase take its tax-free share first, as `list_kinds` gives it (#626): filled
    /// in with `role_names`.
    #[serde(default)]
    pub annuity_tax_free_share: bool,
    /// Its shared events: read only for the ids of the items they plan.
    #[serde(default)]
    pub events: Vec<EventItem>,
}

/// The pack a household plans under, and its region within the pack.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct JurisdictionData {
    /// The pack's id.
    pub pack: String,
    /// The region's code, for a pack with regions.
    #[serde(default)]
    pub region: Option<String>,
}

/// The pack's name for one account role, in English: the translation key (#595, #626).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RoleName {
    /// The role.
    pub role: Role,
    /// Its name.
    pub name: String,
}

/// What a pack calls accounts of `role`, translated, from its `names`; the interface's own neutral word for a role the
/// pack does not name (P2: the screens name no country's account types).
pub fn role_name(names: &[RoleName], role: Role) -> String {
    use crate::i18n::tr;
    match names.iter().find(|n| n.role == role) {
        Some(named) => crate::i18n::tr_text(&named.name),
        None => match role {
            Role::PreTaxPension => tr("Pre-tax retirement accounts"),
            Role::TaxFreeWrapper => tr("Tax-free accounts"),
            Role::Taxable => tr("Taxable investments"),
            Role::Cash => tr("Cash"),
            Role::HealthWrapper => tr("Health accounts"),
            Role::Other => tr("Other accounts"),
        }
        .to_owned(),
    }
}

impl HouseholdData {
    /// The regions the household is in: where it lives and each region a scenario moves it to (docs/07 §5.6).
    pub fn regions(&self) -> Vec<&str> {
        let moves = self.scenarios.iter().flat_map(|s| s.moves.iter().map(|m| m.region.as_str()));
        self.jurisdiction.region.iter().map(String::as_str).chain(moves).collect()
    }

    /// What the household's pack calls accounts of `role` ([`role_name`]).
    pub fn role_name(&self, role: Role) -> String {
        role_name(&self.role_names, role)
    }

    /// The ids of the property and the loans that events plan to buy and take out, in the household's shared events and
    /// in every scenario's own: a new item must not take one of them.
    pub fn planned_ids(&self) -> (Vec<String>, Vec<String>) {
        let mut properties = Vec::new();
        let mut loans = Vec::new();
        let events = self.events.iter().chain(self.scenarios.iter().flat_map(|s| s.events.iter()));
        for effect in events.flat_map(|e| e.effects.iter()) {
            if let Ok(PlannedEffect::BuyProperty { property, loan }) = serde_json::from_value(effect.clone()) {
                properties.push(property.id);
                loans.extend(loan.map(|l| l.id));
            }
        }
        (properties, loans)
    }
}

/// An event, as far as the screens read it: its effects.
#[derive(Clone, Debug, Deserialize)]
pub struct EventItem {
    /// What it does, as stored.
    #[serde(default)]
    pub effects: Vec<Value>,
}

/// An effect that plans a new item: buying a property, with a loan that starts with it.
#[derive(Clone, Debug, Deserialize)]
enum PlannedEffect {
    BuyProperty { property: Planned, loan: Option<Planned> },
}

/// An item an event plans, by id.
#[derive(Clone, Debug, Deserialize)]
struct Planned {
    id: String,
}

/// A person as stored (docs/07 §5.2): what `update_person` takes back whole.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct PersonRow {
    /// Their id.
    pub id: String,
    /// Their name.
    pub name: String,
    /// Their date of birth.
    pub birth: Birth,
    /// The pack's facts about them: an empty object when the file has none.
    #[serde(default = "empty_object")]
    pub pack: Value,
}

/// A date of birth, as the household holds it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Birth {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
    /// The day of the month, 1 to 31.
    pub day: u32,
}

/// An entitlement as stored (docs/07 §5.5): what `update_entitlement` takes back whole.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct EntitlementItem {
    /// Its id.
    pub id: String,
    /// The person entitled.
    pub owner: String,
    /// Its name.
    pub name: String,
    /// The pack's entitlement kind.
    pub kind: String,
    /// The facts the pack needs, such as a forecast amount.
    #[serde(default = "empty_object")]
    pub pack: Value,
}

/// A dependant, by id and name, with their date of birth.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DependantRow {
    /// Their id.
    pub id: String,
    /// Their name.
    pub name: String,
    /// Their date of birth, which may be in the future for a planned child.
    pub birth: Birth,
}

/// An account's balance on a month.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ObservationItem {
    /// The month.
    pub as_of: Month,
    /// The balance.
    pub balance: f64,
    /// The cost basis, for an account whose role has one.
    pub cost_basis: Option<f64>,
    /// Where it came from: always typed by the user at 1.0.
    pub source: ObservationSource,
}

/// Where an observation came from (docs/07 §5.2).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum ObservationSource {
    /// Typed by the user.
    Manual,
}

/// An account's neutral role (docs/07 §5.2), which the pack sets from the kind.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A pension funded before tax.
    PreTaxPension,
    /// A wrapper whose growth and withdrawals are free of tax.
    TaxFreeWrapper,
    /// An ordinary investment account with a cost basis.
    Taxable,
    /// Cash.
    Cash,
    /// A wrapper for health costs.
    HealthWrapper,
    /// Anything else.
    Other,
}

impl Role {
    /// Every role, in the order the screen lists them.
    pub const ALL: [Role; 6] =
        [Role::PreTaxPension, Role::TaxFreeWrapper, Role::Taxable, Role::Cash, Role::HealthWrapper, Role::Other];
}

/// How an account's money is invested (docs/07 §5.2).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub enum Allocation {
    /// The most aggressive tier.
    VeryAggressive,
    /// The aggressive tier.
    Aggressive,
    /// The moderate tier.
    Moderate,
    /// The conservative tier.
    Conservative,
    /// The most conservative tier.
    VeryConservative,
    /// A fixed yearly rate, as a fraction.
    FixedRate(f64),
}

/// An account as stored: what the screen names, and the rest kept as it came.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct AccountItem {
    /// Its id.
    pub id: String,
    /// Its one owner.
    pub owner: String,
    /// Its name.
    pub name: String,
    /// The pack's kind.
    pub kind: String,
    /// The role the pack sets from the kind; read with [`AccountItem::role`].
    pub role: Value,
    /// The yearly charge, as a fraction of the balance.
    pub fee: f64,
    /// How its money is invested.
    pub allocation: Allocation,
    /// Its balances over time.
    pub observations: Vec<ObservationItem>,
    /// The kind's own facts.
    pub pack: Value,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl AccountItem {
    /// The role, or `Other` for one this build does not know.
    pub fn role(&self) -> Role {
        serde_json::from_value(self.role.clone()).unwrap_or(Role::Other)
    }

    /// The latest observation.
    pub fn latest(&self) -> Option<&ObservationItem> {
        self.observations.iter().max_by_key(|o| o.as_of)
    }
}

/// What a debt is (docs/07 §5.7).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum DebtKind {
    /// Secured on a home.
    Mortgage,
    /// A loan.
    Loan,
    /// Anything else.
    Other,
}

/// A debt's balance on a month.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DebtObservation {
    /// The month.
    pub as_of: Month,
    /// What is owed.
    pub balance: f64,
}

/// An interest rate from a month on.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct RateStep {
    /// The month it applies from.
    pub from: Month,
    /// The yearly rate, as a fraction.
    pub annual_rate: f64,
}

/// How a debt is repaid (docs/07 §5.7).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Repayment {
    /// A fixed monthly payment.
    Payment {
        /// The monthly payment.
        monthly: f64,
    },
    /// Cleared by a month.
    Term {
        /// The month it is cleared.
        ends: Month,
    },
    /// Interest only, with the balance due in full at `ends`.
    InterestOnly {
        /// The month the balance falls due.
        ends: Month,
    },
}

/// A debt as stored.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct DebtItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: DebtKind,
    /// Its owners and their shares, summing to 1.
    pub owners: Vec<(String, f64)>,
    /// Its balances over time.
    pub observations: Vec<DebtObservation>,
    /// Its interest rates over time.
    pub rate: Vec<RateStep>,
    /// How it is repaid.
    pub repayment: Repayment,
    /// The property it is secured on.
    pub secured_on: Option<String>,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl DebtItem {
    /// The latest observation.
    pub fn latest(&self) -> Option<&DebtObservation> {
        self.observations.iter().max_by_key(|o| o.as_of)
    }
}

/// What a property is used as (docs/07 §5.7).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum PropertyUse {
    /// The main home.
    MainHome,
    /// Any other property.
    Other,
}

/// A property's value on a month.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ValueObservation {
    /// The month.
    pub as_of: Month,
    /// The value.
    pub value: f64,
}

/// How an amount grows over time: a property's value or a stream's amount (docs/07 §5.4 `GrowthRule`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Growth {
    /// With the price level, held between a floor and a cap when they are given.
    Inflation {
        /// The lowest yearly rate.
        floor: Option<f64>,
        /// The highest yearly rate.
        cap: Option<f64>,
    },
    /// A fixed yearly rate, as a fraction.
    Fixed(f64),
    /// Flat in nominal money.
    None,
}

/// A property as stored.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct PropertyItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is used as.
    pub usage: PropertyUse,
    /// Its owners and their shares, summing to 1.
    pub owners: Vec<(String, f64)>,
    /// Its values over time.
    pub observations: Vec<ValueObservation>,
    /// What it cost, for the tax on a sale.
    pub cost_basis: Option<f64>,
    /// How its value grows.
    pub growth: Growth,
    /// The pack's property facts: an empty object when the file has none.
    #[serde(default = "empty_object")]
    pub pack: Value,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl PropertyItem {
    /// The latest observation.
    pub fn latest(&self) -> Option<&ValueObservation> {
        self.observations.iter().max_by_key(|o| o.as_of)
    }
}

/// A scenario: its id, name, assumptions and the decisions it makes about each account.
#[derive(Clone, Debug, Deserialize)]
pub struct ScenarioItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its assumptions.
    pub assumptions: Assumptions,
    /// Its policy for each account, by account id.
    #[serde(default)]
    pub accounts: BTreeMap<String, AccountPolicyItem>,
    /// Its own events: read only for the ids of the items they plan.
    #[serde(default)]
    pub events: Vec<EventItem>,
    /// Each person's retirement month and life expectancy, by person id.
    #[serde(default)]
    pub people: BTreeMap<String, PersonPolicyItem>,
    /// Its decisions about each entitlement, by entitlement id.
    #[serde(default)]
    pub entitlements: BTreeMap<String, EntitlementPolicyItem>,
    /// Its earnings, spending and other streams.
    #[serde(default)]
    pub streams: Vec<StreamItem>,
    /// Its annuity purchases, in order.
    #[serde(default)]
    pub annuities: Vec<AnnuityItem>,
    /// Its drawdown policy (docs/07 §7.4).
    #[serde(default)]
    pub drawdown: DrawdownData,
    /// Its conversion policies (docs/07 §7.8).
    #[serde(default)]
    pub conversions: Vec<ConversionData>,
    /// Its moves between regions (docs/07 §7.7).
    #[serde(default)]
    pub moves: Vec<RegionMoveData>,
    /// Its overrides of shared events, as stored: read only to count them.
    #[serde(default)]
    pub event_overrides: BTreeMap<String, Value>,
    /// Its spending rule.
    #[serde(default)]
    pub spending_rule: SpendingRuleItem,
    /// The pack's decisions for it, such as UK Marriage Allowance (docs/07 §11.3): what `set_scenario_pack` takes back
    /// whole.
    #[serde(default)]
    pub pack: Value,
}

/// What a guardrail measures (docs/07 §7.9 `GuardrailMeasure`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum GuardrailMeasureItem {
    /// The portfolio at a period's start over the same period's portfolio in the scenario's single path.
    #[default]
    PlannedPath,
    /// The period's planned withdrawal over the portfolio at its start, as a multiple of the same ratio at the
    /// reference point.
    WithdrawalRate {
        /// A point after which the rule stops applying.
        until: Option<Boundary>,
    },
}

/// How cut spending returns (docs/07 §7.9 `Restore`).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum RestoreItem {
    /// At once.
    #[default]
    AtOnce,
    /// In steps of this share of the cut each period.
    InSteps(f64),
}

/// A scenario's spending rule (docs/07 §7.9 `SpendingRule`). Essential expenses are never cut.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum SpendingRuleItem {
    /// No rule.
    #[default]
    None,
    /// Cut discretionary spending while the measure is past `trigger`, until it passes `release`.
    Guardrail {
        /// What it measures.
        measure: GuardrailMeasureItem,
        /// The value past which spending is cut.
        trigger: f64,
        /// The value past which it is restored.
        release: f64,
        /// The cut, as a fraction of discretionary spending.
        cut: f64,
        /// How it is restored.
        restore: RestoreItem,
    },
}

/// `set_spending_rule`: the scenario's spending rule, replaced.
#[derive(Clone, Debug, Serialize)]
pub struct SetSpendingRule<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole rule.
    pub spending_rule: &'a SpendingRuleItem,
}

/// A person's retirement month and life expectancy in a scenario (docs/07 §5.3 `PersonPolicy`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct PersonPolicyItem {
    /// The month they retire.
    pub retirement: Month,
    /// The age they are assumed to die at.
    pub life_expectancy_age: u8,
}

/// A scenario's decisions about one entitlement (docs/07 §5.3 `EntitlementPolicy`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct EntitlementPolicyItem {
    /// The pack's decision fields for the entitlement's kind.
    #[serde(default = "empty_object")]
    pub pack: Value,
}

// The point types below, and those of events and the timeline further down (docs/07 §5.4, §5.9), mirror the core's
// field for field and variant for variant, and refuse a field they do not know where the core does, so an item the
// screens send back whole loses nothing, and a core type that grows is a test failure in `tests/it/timeline.rs`, not a
// field dropped at run time.

/// Whose age or life a boundary follows (docs/07 §5.4 `Who`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub enum Who {
    /// One of the household's people.
    Person(String),
    /// A dependant.
    Dependant(String),
}

/// Which end of an event a boundary is relative to (docs/07 §5.4 `EventEdge`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventEdge {
    /// The month the event starts.
    Start,
    /// The month the event ends.
    End,
}

/// A point in a scenario's plan (docs/07 §5.4 `StreamBoundary`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Boundary {
    /// The plan's first month.
    PlanStart,
    /// The plan's last month.
    PlanEnd,
    /// A fixed month.
    Date(Month),
    /// The month a person retires.
    AtRetirement(String),
    /// The month a person dies.
    AtDeath(String),
    /// The month a person or dependant reaches a whole-year age.
    AtAge(Who, u8),
    /// A number of months before a person's death.
    BeforeDeath {
        /// The person.
        who: String,
        /// Months before the death.
        months: u32,
    },
    /// A dated age the pack derives.
    Milestone {
        /// The person.
        who: String,
        /// The pack's milestone code.
        code: String,
    },
    /// The month a debt's schedule ends.
    DebtCleared(String),
    /// A point relative to an event.
    Event {
        /// The event.
        id: String,
        /// Its start or its end.
        edge: EventEdge,
        /// Months after (positive) or before (negative) that edge.
        offset_months: i32,
    },
}

/// Whether a stream's or an event's money comes in or goes out (docs/07 §5.4 `StreamDirection`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StreamDirection {
    /// Money in.
    Income,
    /// Money out.
    Expense,
}

/// What a stream stands for, where that changes how its amount is read (docs/07 §5.4).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum StreamKind {
    /// The amount is in plan-start money and grows from the plan start.
    General,
    /// A defined-benefit pension or an annuity: the amount is the first payment, and growth runs from the stream's
    /// start.
    DefinedBenefit,
}

/// Whether a guardrail may cut spending (docs/07 §5.4 `SpendingClass`).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum SpendingClass {
    /// Never cut.
    #[default]
    Essential,
    /// Cut by a guardrail spending rule.
    Discretionary,
}

/// A dated cash flow as stored (docs/07 §5.4 `CashFlowStream`): what `update_stream` takes back whole.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct StreamItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The person it belongs to; `None` for the household.
    pub owner: Option<String>,
    /// In or out.
    pub direction: StreamDirection,
    /// The yearly amount.
    pub annual_amount: f64,
    /// When it starts.
    pub start: Boundary,
    /// When it ends.
    pub end: Boundary,
    /// How it grows.
    pub growth: Growth,
    /// The share that continues to the household after the owner dies.
    pub survivor_percentage: Option<f64>,
    /// What the stream stands for.
    pub kind: StreamKind,
    /// For income, what it is, as the core writes it (`Earnings`, `other:<pack>.<code>`), so the pack can tax it.
    pub character: String,
    /// For spending, whether a guardrail may cut it.
    pub class: SpendingClass,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How much of an account buys an annuity (docs/07 §7.11).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub enum AnnuityAmount {
    /// A share of the balance, 0 to 1.
    Share(f64),
    /// A fixed amount.
    Fixed(f64),
}

/// How an annuity's income rises (docs/07 §7.11).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub enum Escalation {
    /// Flat.
    Level,
    /// A fixed yearly rate, as a fraction.
    Fixed(f64),
    /// With prices.
    Inflation,
}

/// An annuity purchase as stored (docs/07 §7.11 `AnnuityEvent`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct AnnuityItem {
    /// The account the money comes from.
    pub from: String,
    /// When it is bought.
    pub when: Boundary,
    /// How much is used.
    pub amount: AnnuityAmount,
    /// Whether any tax-free share is taken first, as the pack allows.
    pub tax_free_first: bool,
    /// Yearly income per unit of premium, from a quote.
    pub rate: f64,
    /// How the income rises.
    pub escalation: Escalation,
    /// The person and share that continue after the owner's death.
    pub survivor: Option<(String, f64)>,
    /// Years the income is paid even if the owner dies first.
    pub guarantee_years: Option<u8>,
}

/// A scenario's assumptions (docs/07 §5.3, §7.5), as `get_household` gives them and `set_assumptions` takes them back
/// whole. Inflation, each allocation's mean and spread, and the correlation are `None` when not entered (§11.8).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Assumptions {
    /// Yearly inflation.
    pub inflation: Option<f64>,
    /// The mean yearly return of each allocation.
    pub returns: Rates,
    /// The spread of each allocation's yearly return.
    pub volatility: Rates,
    /// The shape of the yearly returns.
    pub shape: Shape,
    /// The rate the single path grows at.
    pub deterministic_rate: DeterministicRate,
    /// The correlation between the allocations.
    pub correlation: Option<Correlation>,
    /// From when leftover income is reinvested; before it, it counts as spent.
    pub sweep_surplus_from: Option<Boundary>,
    /// The account leftover income is reinvested in.
    pub reinvest_into: Option<String>,
    /// The share of a couple's expenses that continues after the first death; `None` when not entered (#431).
    pub survivor_expense_factor: Option<f64>,
    /// Where inflation, each mean and spread, the correlation and the survivor share came from. `set_assumptions` works
    /// them out again.
    pub sources: Sources,
}

/// A rate for each allocation; `None` where it is not entered.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rates {
    /// The very aggressive allocation's.
    pub very_aggressive: Option<f64>,
    /// The aggressive allocation's.
    pub aggressive: Option<f64>,
    /// The moderate allocation's.
    pub moderate: Option<f64>,
    /// The conservative allocation's.
    pub conservative: Option<f64>,
    /// The very conservative allocation's.
    pub very_conservative: Option<f64>,
}

impl Rates {
    /// Each allocation's rate, from the very aggressive to the very conservative.
    pub fn in_order(&self) -> [Option<f64>; 5] {
        [self.very_aggressive, self.aggressive, self.moderate, self.conservative, self.very_conservative]
    }

    /// Each allocation's rate moved by `by`; one not entered stays not entered.
    pub fn shifted(self, by: f64) -> Rates {
        let shift = |r: Option<f64>| r.map(|r| r + by);
        Rates {
            very_aggressive: shift(self.very_aggressive),
            aggressive: shift(self.aggressive),
            moderate: shift(self.moderate),
            conservative: shift(self.conservative),
            very_conservative: shift(self.very_conservative),
        }
    }
}

impl Assumptions {
    /// The value of `assumption`; `None` when not entered, and for a correlation given as a value for each pair, which
    /// no one number stands for ([`Assumptions::pairs`]).
    pub fn value(&self, assumption: Assumption) -> Option<f64> {
        match assumption {
            Assumption::Inflation => self.inflation,
            Assumption::Return(t) => self.returns.get(t),
            Assumption::Volatility(t) => self.volatility.get(t),
            Assumption::Correlation => match self.correlation {
                Some(Correlation::Uniform(v)) => Some(v),
                _ => None,
            },
            Assumption::SurvivorExpenseFactor => self.survivor_expense_factor,
        }
    }

    /// Whether the correlation is a value for each pair, as only a household's file can give it.
    pub fn pairs(&self) -> bool {
        matches!(self.correlation, Some(Correlation::Matrix(_)))
    }

    /// Where the value of `assumption` came from.
    pub fn source(&self, assumption: Assumption) -> &Source {
        let s = &self.sources;
        match assumption {
            Assumption::Inflation => &s.inflation,
            Assumption::Return(t) => s.returns.get(t),
            Assumption::Volatility(t) => s.volatility.get(t),
            Assumption::Correlation => &s.correlation,
            Assumption::SurvivorExpenseFactor => &s.survivor_expense_factor,
        }
    }

    /// The same assumptions with `assumption` set to `value` (`None` leaves it not entered), and its source as
    /// `source` says: `set_assumptions` works the sources out again, and reads a `Cited` one sent for a value of the
    /// user's own that is the pack's default as a request to cite it (docs/07 §9.2, #401).
    pub fn with(&self, assumption: Assumption, value: Option<f64>, source: Option<Source>) -> Assumptions {
        let mut a = self.clone();
        match assumption {
            Assumption::Inflation => a.inflation = value,
            Assumption::Return(t) => *a.returns.get_mut(t) = value,
            Assumption::Volatility(t) => *a.volatility.get_mut(t) = value,
            Assumption::Correlation => a.correlation = value.map(Correlation::Uniform),
            Assumption::SurvivorExpenseFactor => a.survivor_expense_factor = value,
        }
        if let Some(source) = source {
            let s = &mut a.sources;
            let slot = match assumption {
                Assumption::Inflation => &mut s.inflation,
                Assumption::Return(t) => s.returns.get_mut(t),
                Assumption::Volatility(t) => s.volatility.get_mut(t),
                Assumption::Correlation => &mut s.correlation,
                Assumption::SurvivorExpenseFactor => &mut s.survivor_expense_factor,
            };
            *slot = source;
        }
        a
    }
}

impl Rates {
    /// The rate of `tier`.
    pub fn get(&self, tier: Tier) -> Option<f64> {
        match tier {
            Tier::VeryAggressive => self.very_aggressive,
            Tier::Aggressive => self.aggressive,
            Tier::Moderate => self.moderate,
            Tier::Conservative => self.conservative,
            Tier::VeryConservative => self.very_conservative,
        }
    }

    /// The rate of `tier`, to change.
    pub fn get_mut(&mut self, tier: Tier) -> &mut Option<f64> {
        match tier {
            Tier::VeryAggressive => &mut self.very_aggressive,
            Tier::Aggressive => &mut self.aggressive,
            Tier::Moderate => &mut self.moderate,
            Tier::Conservative => &mut self.conservative,
            Tier::VeryConservative => &mut self.very_conservative,
        }
    }
}

impl TierSources {
    /// The source of `tier`'s figure.
    pub fn get(&self, tier: Tier) -> &Source {
        match tier {
            Tier::VeryAggressive => &self.very_aggressive,
            Tier::Aggressive => &self.aggressive,
            Tier::Moderate => &self.moderate,
            Tier::Conservative => &self.conservative,
            Tier::VeryConservative => &self.very_conservative,
        }
    }

    /// The source of `tier`'s figure, to change.
    pub fn get_mut(&mut self, tier: Tier) -> &mut Source {
        match tier {
            Tier::VeryAggressive => &mut self.very_aggressive,
            Tier::Aggressive => &mut self.aggressive,
            Tier::Moderate => &mut self.moderate,
            Tier::Conservative => &mut self.conservative,
            Tier::VeryConservative => &mut self.very_conservative,
        }
    }
}

/// Where an assumption's value came from (docs/07 §11.8).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Source {
    /// A pack's cited default.
    Cited {
        /// The pack's id.
        pack: String,
        /// The pack's id for the source.
        source: String,
        /// The figures year it was taken from.
        figures_year: i32,
    },
    /// The user's own figure.
    Entered,
    /// Not entered.
    NotEntered,
}

/// Where each allocation's figure came from.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TierSources {
    /// The very aggressive allocation's.
    pub very_aggressive: Source,
    /// The aggressive allocation's.
    pub aggressive: Source,
    /// The moderate allocation's.
    pub moderate: Source,
    /// The conservative allocation's.
    pub conservative: Source,
    /// The very conservative allocation's.
    pub very_conservative: Source,
}

/// Where each assumption that may be not entered came from.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    /// Inflation's.
    pub inflation: Source,
    /// Each mean return's.
    pub returns: TierSources,
    /// Each spread's.
    pub volatility: TierSources,
    /// The correlation's.
    pub correlation: Source,
    /// The survivor share's.
    pub survivor_expense_factor: Source,
}

/// The shape of the yearly returns' distribution.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Shape {
    /// Normal.
    Normal,
    /// Log-normal, matched to the same mean and spread.
    LogNormal,
}

/// The rate the single path grows at.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum DeterministicRate {
    /// The compound (geometric) average.
    Median,
    /// The simple (arithmetic) average.
    Arithmetic,
}

/// The correlation between the allocations' yearly returns.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Correlation {
    /// One value for every pair.
    Uniform(f64),
    /// A value for each pair.
    Matrix(Vec<Vec<f64>>),
}

/// The contributions a scenario makes to one account, as stored: what `set_policy` takes back whole.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct AccountPolicyItem {
    /// Recurring contributions.
    #[serde(default)]
    pub contributions: Vec<ContributionItem>,
    /// One-time contributions.
    #[serde(default)]
    pub one_time: Vec<OneTimeItem>,
    /// What an employer pays in.
    #[serde(default)]
    pub employer: Option<EmployerItem>,
    /// Every field the screen does not name, such as the pack's decisions, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A recurring contribution.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct ContributionItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// How its amount is worked out.
    pub rule: ContributionRule,
    /// When it starts.
    pub start: Boundary,
    /// When it ends.
    pub end: Boundary,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// How a recurring contribution's amount is worked out (docs/07 §5.3).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ContributionRule {
    /// A share of the owner's earnings.
    PercentOfEarnings {
        /// The share, as a fraction.
        percent: f64,
        /// A yearly rise of the share, kept as it came: the screen does not change it.
        #[serde(default)]
        step_up: Option<Value>,
    },
    /// A yearly amount, in plan-start money.
    FlatAmount {
        /// The amount.
        amount: f64,
        /// How it grows.
        growth: Growth,
    },
    /// The most the pack's law allows.
    PackMaximum,
}

/// A one-time contribution.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct OneTimeItem {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The amount, in plan-start money.
    pub amount: f64,
    /// How the amount grows to its date.
    pub growth: Growth,
    /// When it is paid.
    pub date: Boundary,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// What an employer pays in.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct EmployerItem {
    /// A share of earnings paid whatever the employee pays.
    pub fixed_percent: f64,
    /// Matching tiers.
    #[serde(default)]
    pub tiers: Vec<MatchTierItem>,
    /// Every field the screen does not name, kept as it came.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One tier of an employer's matching.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MatchTierItem {
    /// The slice of earnings the employee pays in, as a fraction.
    pub employee_percent: f64,
    /// The share of that slice the employer matches, as a fraction.
    pub match_percent: f64,
}

/// One choice of a pack's choice field.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ChoiceSpec {
    /// The code stored.
    pub code: String,
    /// The English label, the catalogue key.
    pub label_key: String,
}

/// A field's type and range, as a pack's schema gives it (docs/07 §5.6).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum FieldType {
    /// An amount of money.
    Money {
        /// The lowest value allowed.
        min: Option<f64>,
        /// The highest value allowed.
        max: Option<f64>,
    },
    /// A rate or share, as a fraction.
    Rate {
        /// The lowest value allowed.
        min: Option<f64>,
        /// The highest value allowed.
        max: Option<f64>,
    },
    /// A whole number.
    Integer {
        /// The lowest value allowed.
        min: Option<i64>,
        /// The highest value allowed.
        max: Option<i64>,
    },
    /// Yes or no.
    Bool,
    /// One of a list.
    Choice(Vec<ChoiceSpec>),
    /// A month.
    YearMonth,
    /// A calendar date.
    Date,
    /// A nested group of fields.
    Group {
        /// Its fields.
        fields: FieldSet,
        /// Whether the group may be left out.
        optional: bool,
    },
    /// Free text.
    Text,
    /// One of the household's people, stored as their id (#434).
    Person,
}

/// A comparison of a `shown_when` condition.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum CmpOp {
    /// Equal.
    Eq,
    /// Not equal.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

/// The value a condition compares a field with.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum FieldValue {
    /// A number.
    Number(f64),
    /// Yes or no.
    Bool(bool),
    /// A choice's code.
    Choice(String),
}

/// When a field is shown.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Condition {
    /// The other field's name.
    pub field: String,
    /// The comparison.
    pub op: CmpOp,
    /// The value compared with.
    pub value: FieldValue,
}

/// One field of a pack schema.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FieldSpec {
    /// The key in the item's `pack`.
    pub name: String,
    /// The English label, the catalogue key.
    pub label_key: String,
    /// Its type and range.
    pub ty: FieldType,
    /// Whether a value must be given.
    pub required: bool,
    /// When it is shown, if not always.
    pub shown_when: Option<Condition>,
    /// English help, the catalogue key.
    pub help_key: Option<String>,
    /// English unit, the catalogue key.
    pub unit_key: Option<String>,
    /// Whether it is advanced (docs/07 §11.3): left out of the Create form, and folded under "Advanced" elsewhere.
    #[serde(default)]
    pub advanced: bool,
    /// The region codes it applies in; empty for every region (#626).
    #[serde(default)]
    pub regions: Vec<String>,
}

impl FieldSpec {
    /// Whether the field applies to a household in `regions`: it names none, the household has none, or one matches.
    pub fn applies_in(&self, regions: &[&str]) -> bool {
        self.regions.is_empty() || regions.is_empty() || regions.iter().any(|r| self.regions.iter().any(|n| n == r))
    }
}

/// The fields of one place pack data appears.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct FieldSet {
    /// The fields, in form order.
    pub fields: Vec<FieldSpec>,
}

/// An account kind the pack offers.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct KindSpec {
    /// The pack's kind id.
    pub id: String,
    /// Its role.
    pub role: Role,
    /// The English label, the catalogue key.
    pub label_key: String,
    /// The facts of an account of this kind.
    pub fields: FieldSet,
    /// The decisions a scenario's policy for an account of this kind takes.
    pub policy_fields: FieldSet,
}

/// An entitlement kind the pack offers (docs/07 §5.6 `EntitlementSpec`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EntitlementSpec {
    /// The pack's kind id.
    pub id: String,
    /// The English label, the catalogue key.
    pub label_key: String,
    /// The facts of an entitlement of this kind.
    pub fields: FieldSet,
    /// The decisions a scenario's policy for it takes, such as when to claim.
    pub policy_fields: FieldSet,
}

/// `list_kinds`: the pack's account and entitlement kinds and the fields of a property's and a person's `pack`.
#[derive(Clone, Debug, Deserialize)]
pub struct Kinds {
    /// The pack's id.
    pub pack: String,
    /// The pack's names for its account roles (#595).
    #[serde(default)]
    pub role_names: Vec<RoleName>,
    /// Whether an annuity purchase may take its tax-free share first (#626).
    #[serde(default)]
    pub annuity_tax_free_share: bool,
    /// Its account kinds.
    pub account_kinds: Vec<KindSpec>,
    /// Its entitlement kinds.
    pub entitlement_kinds: Vec<EntitlementSpec>,
    /// The fields of a property's `pack`, in form order.
    pub property_fields: Vec<FieldSpec>,
    /// The fields of a person's `pack`: the pack's facts about them (#203).
    pub person_fields: FieldSet,
}

/// What a timeline entry marks (docs/07 §5.9 `TimelineItem`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum TimelineItem {
    /// An event starts.
    EventStart(String),
    /// An event ends.
    EventEnd(String),
    /// A person retires.
    Retirement(String),
    /// A person dies.
    Death(String),
    /// An entitlement starts paying.
    EntitlementStart(String),
    /// An annuity is bought: its index in the scenario's annuity purchases.
    Annuity(usize),
    /// The household moves: the index in the scenario's moves.
    Move(usize),
    /// A debt is cleared.
    DebtCleared(String),
    /// A pack milestone.
    Milestone {
        /// The person.
        who: String,
        /// The pack's code.
        code: String,
    },
}

/// One dated entry of `list_timeline`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TimelineEntry {
    /// The month.
    pub when: Month,
    /// What it marks.
    pub item: TimelineItem,
}

/// An event's span, clipped to the plan: `[start, end)`, `end` none for a single moment.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct EventSpan {
    /// The first month.
    pub start: Month,
    /// The month after the last.
    pub end: Option<Month>,
}

/// `list_timeline`: every dated entry of a scenario, resolved to months.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TimelineResult {
    /// The plan's first month.
    pub start: Month,
    /// The first month after the last death.
    pub end: Month,
    /// Every entry, in date order.
    pub entries: Vec<TimelineEntry>,
    /// Each event's span, by id.
    #[serde(default)]
    pub events: BTreeMap<String, EventSpan>,
    /// What resolving it warns of.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

/// One month of `debt_schedule`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DebtMonth {
    /// The month.
    pub month: Month,
    /// The interest charged.
    pub interest: f64,
    /// The payment made.
    pub payment: f64,
    /// A balance paid in full at the end of an interest-only debt.
    pub balloon: f64,
    /// What is owed after it.
    pub balance: f64,
}

/// A warning in an ops result (the `OpWarning` shape).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WarningItem {
    /// The stable code.
    pub code: String,
    /// The English message.
    pub message: String,
    /// Where in the household it points.
    #[serde(default)]
    pub path: Option<String>,
    /// The account it concerns, whose name a sentence may need.
    #[serde(default)]
    pub account: Option<String>,
    /// Its data.
    #[serde(default)]
    pub data: Option<Value>,
}

/// `debt_schedule`: one debt's months by its own terms, and the month it is cleared.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DebtSchedule {
    /// The debt's id.
    pub debt: String,
    /// The balance the schedule starts from.
    pub opening: f64,
    /// The month the debt is cleared, if it is within the plan.
    pub cleared: Option<Month>,
    /// Each month.
    pub months: Vec<DebtMonth>,
    /// Whether events' overpayments are in it: never, at 1.0.
    pub overpayments_included: bool,
    /// What it says about itself.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

/// One change a removal makes besides the item.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ChangeRow {
    /// The scenario it is in; `None` for the household's own.
    pub scenario: Option<String>,
    /// What changes, in English.
    pub item: String,
    /// How and why, in English.
    pub change: String,
}

/// What a removal names.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RemovedRef {
    /// The kind of item.
    pub kind: String,
    /// Its id.
    pub id: String,
}

/// A `remove_*` operation without `confirm`: what the removal would do, with nothing changed.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RemovalPreview {
    /// Always true: nothing changed.
    pub preview: bool,
    /// What would be removed.
    pub remove: RemovedRef,
    /// What else would change.
    pub changes: Vec<ChangeRow>,
    /// What it warns of.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

/// The warnings an edit's result carries, when it has some.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct EditResult {
    /// What it warns of.
    #[serde(default)]
    pub warnings: Vec<WarningItem>,
}

// ---- arguments ----

/// The arguments of an operation that takes only the household.
#[derive(Clone, Debug, Serialize)]
pub struct OfHousehold<'a> {
    /// The household's id.
    pub household: &'a str,
}

/// `add_account`, `update_account`.
#[derive(Clone, Debug, Serialize)]
pub struct PutAccount<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The whole account.
    pub account: &'a AccountItem,
    /// The policy every scenario is given for it, whose `pack` holds the kind's policy fields (`add_account` only;
    /// `update_account` refuses it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<&'a AccountPolicyItem>,
}

/// `add_liability`, `update_liability`.
#[derive(Clone, Debug, Serialize)]
pub struct PutDebt<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The whole debt.
    pub liability: &'a DebtItem,
}

/// `add_property`, `update_property`.
#[derive(Clone, Debug, Serialize)]
pub struct PutProperty<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The whole property.
    pub property: &'a PropertyItem,
}

/// `record_balance`.
#[derive(Clone, Debug, Serialize)]
pub struct RecordBalance<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The account's id.
    pub account: &'a str,
    /// The month.
    pub as_of: Month,
    /// The balance.
    pub balance: f64,
    /// The cost basis, for an account whose role has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_basis: Option<f64>,
}

/// `record_debt_balance`.
#[derive(Clone, Debug, Serialize)]
pub struct RecordDebt<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The debt's id.
    pub liability: &'a str,
    /// The month.
    pub as_of: Month,
    /// What is owed.
    pub balance: f64,
}

/// `record_property_value`.
#[derive(Clone, Debug, Serialize)]
pub struct RecordValue<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The property's id.
    pub property: &'a str,
    /// The month.
    pub as_of: Month,
    /// The value.
    pub value: f64,
}

/// `remove_account`, `remove_liability`, `remove_property`: without `confirm` they only preview.
#[derive(Clone, Debug, Serialize)]
pub struct Remove<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The item's id.
    pub id: &'a str,
    /// Whether to remove, rather than preview.
    pub confirm: bool,
}

/// `add_person`, `update_person`.
#[derive(Clone, Debug, Serialize)]
pub struct PutPerson<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The whole person.
    pub person: &'a PersonRow,
    /// The retirement month and life expectancy every scenario gives a new person (`add_person` only;
    /// `update_person` refuses it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<&'a PersonPolicyItem>,
}

/// `add_entitlement`, `update_entitlement`.
#[derive(Clone, Debug, Serialize)]
pub struct PutEntitlement<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The whole entitlement.
    pub entitlement: &'a EntitlementItem,
    /// The decisions every scenario is given about it (`add_entitlement` only; `update_entitlement` refuses it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<&'a EntitlementPolicyItem>,
}

/// `add_stream`, `update_stream`.
#[derive(Clone, Debug, Serialize)]
pub struct PutStream<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole stream.
    pub stream: &'a StreamItem,
}

/// `remove_stream`: without `confirm` it only previews.
#[derive(Clone, Debug, Serialize)]
pub struct RemoveStream<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The stream's id.
    pub id: &'a str,
    /// Whether to remove, rather than preview.
    pub confirm: bool,
}

/// `set_policy`: a scenario's policy for one person, account or entitlement, replaced.
#[derive(Clone, Debug, Serialize)]
pub struct SetPolicy<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// Whose policy it is.
    pub kind: PolicyKind,
    /// The person's, account's or entitlement's id.
    pub id: &'a str,
    /// The whole policy.
    pub policy: Value,
}

/// Whose policy `set_policy` replaces.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyKind {
    /// A person's retirement and life expectancy.
    Person,
    /// An account's contributions.
    Account,
    /// An entitlement's decisions.
    Entitlement,
}

/// What income a stream is, as the core names it (docs/07 §6.2 `Character`), but for a pack's own (`other:…`), which
/// is written as its code. [`IncomeCharacter::ALL`] is what a screen offers for a new income; the rest (a state
/// pension, a pension withdrawal's parts, gains) usually arise from entitlements, accounts and sales, but a stream read
/// back may have one.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub enum IncomeCharacter {
    /// Pay from work.
    Earnings,
    /// A state pension or similar public benefit.
    StatePension,
    /// A defined-benefit pension.
    DefinedBenefit,
    /// Annuity income.
    Annuity,
    /// The taxable part of a pension withdrawal.
    PensionTaxable,
    /// The tax-free part of a pension withdrawal.
    PensionTaxFree,
    /// Interest.
    Interest,
    /// Dividends.
    Dividends,
    /// A gain realised on investments.
    RealisedGain,
    /// A gain on a property sale.
    PropertyGain,
    /// Rent, net of costs.
    Rental,
    /// An inheritance or gift.
    Windfall,
    /// Income free of tax.
    TaxFree,
}

impl IncomeCharacter {
    /// Every character the core names, as a stream read back may have it.
    pub const KNOWN: [IncomeCharacter; 13] = [
        IncomeCharacter::Earnings,
        IncomeCharacter::StatePension,
        IncomeCharacter::DefinedBenefit,
        IncomeCharacter::Annuity,
        IncomeCharacter::PensionTaxable,
        IncomeCharacter::PensionTaxFree,
        IncomeCharacter::Interest,
        IncomeCharacter::Dividends,
        IncomeCharacter::RealisedGain,
        IncomeCharacter::PropertyGain,
        IncomeCharacter::Rental,
        IncomeCharacter::Windfall,
        IncomeCharacter::TaxFree,
    ];

    /// Every character "Add or change an income" offers a new income, in the order it lists them. A defined-benefit
    /// pension is offered in "Add or change a pension income", as a pension paying a fixed yearly amount (#572).
    pub const ALL: [IncomeCharacter; 7] = [
        IncomeCharacter::Earnings,
        IncomeCharacter::Annuity,
        IncomeCharacter::Rental,
        IncomeCharacter::Interest,
        IncomeCharacter::Dividends,
        IncomeCharacter::TaxFree,
        IncomeCharacter::Windfall,
    ];

    /// The name the core writes for it in a stream's `character`.
    pub fn code(self) -> String {
        serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }
}

/// `set_annuity_purchases`: the scenario's whole list, replaced.
#[derive(Clone, Debug, Serialize)]
pub struct SetAnnuities<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// Every purchase.
    pub annuities: &'a [AnnuityItem],
}

/// `list_timeline`, `list_milestones`.
#[derive(Clone, Debug, Serialize)]
pub struct OfScenario<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
}

/// `debt_schedule`.
#[derive(Clone, Debug, Serialize)]
pub struct OfDebt<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario the plan is read in.
    pub scenario: &'a str,
    /// The debt's id.
    pub liability: &'a str,
}

/// An empty JSON object: the `pack` of an item that has no pack facts.
pub fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// The arguments as the registry's JSON.
pub fn args(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

// ---- events and the timeline (docs/07 §5.9) ----
//
// Mirrors of the core's types, as the point types above are: `deny_unknown_fields` where the core has it.

/// How an event ends (§5.9 `EventEnd`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventEndData {
    /// At a point.
    Until(Boundary),
    /// After a number of months.
    For {
        /// The months it lasts.
        months: u32,
    },
}

/// An event's group (§5.9): grouping only, no behaviour depends on it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum EventCategory {
    /// Education.
    Education,
    /// Care.
    Care,
    /// Work.
    Work,
    /// Home.
    Home,
    /// Debt.
    Debt,
    /// A gift.
    Gift,
    /// An inheritance.
    Inheritance,
    /// Anything else.
    Other,
}

impl EventCategory {
    /// Every group, in the order a form lists them.
    pub const ALL: [EventCategory; 8] = [
        EventCategory::Work,
        EventCategory::Home,
        EventCategory::Education,
        EventCategory::Care,
        EventCategory::Debt,
        EventCategory::Gift,
        EventCategory::Inheritance,
        EventCategory::Other,
    ];
}

/// What income is, for tax (§6.1 `Character`), as the core writes it: its name, or `other:<pack>.<code>`. The screens
/// keep it as text, so a character this build has no name for comes back unchanged.
pub type CharacterCode = String;

/// How much of a debt an overpayment pays (§5.9 `Overpayment`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum OverpaymentData {
    /// A fixed amount.
    Fixed(f64),
    /// The whole balance.
    ClearInFull,
}

/// A property a planned purchase creates (§5.9 `PlannedProperty`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlannedPropertyData {
    /// The new property's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is used as.
    pub usage: PropertyUse,
    /// Owners' shares, summing to 1.
    pub owners: Vec<(String, f64)>,
    /// How its value grows.
    pub growth: Growth,
    /// Its pack facts.
    pub pack: Value,
}

/// A loan a planned purchase starts (§5.9 `PlannedLoan`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlannedLoanData {
    /// The new debt's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The amount borrowed.
    pub amount: f64,
    /// The yearly interest rate, as a fraction.
    pub annual_rate: f64,
    /// How it is repaid.
    pub repayment: Repayment,
}

/// What an event does to the plan's money (§5.9 `Effect`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum EffectData {
    /// Income or spending for the event's span.
    Flow {
        /// In or out.
        direction: StreamDirection,
        /// The yearly amount, in plan-start money.
        annual_amount: f64,
        /// How it grows.
        growth: Growth,
        /// For spending: whether a guardrail may cut it.
        class: SpendingClass,
        /// For income: what it is.
        character: CharacterCode,
        /// Who pays or receives it outside the household.
        counterparty: Option<Who>,
    },
    /// One amount at the event's start.
    LumpSum {
        /// In or out.
        direction: StreamDirection,
        /// The amount.
        amount: f64,
        /// In today's money, raised with prices to the date.
        real: bool,
        /// For money in: what it is.
        character: CharacterCode,
        /// The account it lands in or leaves.
        account: Option<String>,
        /// Who pays or receives it outside the household.
        counterparty: Option<Who>,
    },
    /// Multiplies a stream for the span; 0 stops it.
    ScaleStream {
        /// The stream.
        stream: String,
        /// The factor.
        factor: f64,
    },
    /// Multiplies the member's own contributions to one account.
    ScaleContribution {
        /// The account.
        account: String,
        /// The factor.
        factor: f64,
    },
    /// Pays off part or all of a debt early.
    Overpay {
        /// The debt.
        liability: String,
        /// How much.
        amount: OverpaymentData,
        /// The account it is paid from; `None` for the drawdown order.
        from: Option<String>,
    },
    /// Sells all or part of a property.
    SellProperty {
        /// The property.
        property: String,
        /// The share sold, 0 to 1.
        share: f64,
        /// Selling costs.
        costs: f64,
        /// The account the proceeds land in.
        proceeds_to: String,
    },
    /// Buys a property.
    BuyProperty {
        /// The property bought.
        property: PlannedPropertyData,
        /// The price.
        price: f64,
        /// Buying costs.
        costs: f64,
        /// The account it is paid from; `None` for the drawdown order.
        from: Option<String>,
        /// A loan that starts with it.
        loan: Option<PlannedLoanData>,
    },
}

/// An event (§5.9 `Event`): its dates and its effects.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EventData {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its group.
    pub category: EventCategory,
    /// The person or dependant it is about.
    pub about: Option<Who>,
    /// When it starts.
    pub start: Boundary,
    /// When it ends; `None` for a single moment.
    pub end: Option<EventEndData>,
    /// What it does.
    pub effects: Vec<EffectData>,
    /// A note.
    pub note: String,
}

/// A scenario's change to a shared event (§5.9 `EventOverride`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EventOverrideData {
    /// Switches it on or off.
    pub enabled: Option<bool>,
    /// Moves its start.
    pub start: Option<Boundary>,
    /// Changes its end.
    pub end: Option<EventEndData>,
    /// Multiplies the amounts of its `Flow` and `LumpSum` effects.
    pub scale: Option<f64>,
}

/// Where an event lives: the household's shared events, or one scenario's own.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventScope {
    /// Shared by every scenario.
    Household,
    /// One scenario's own.
    Scenario,
}

/// One row of `list_events`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EventRow {
    /// Where it lives.
    pub scope: EventScope,
    /// Whether it happens in the scenario listed: a shared event the scenario switches off does not.
    pub enabled: bool,
    /// Whether the scenario overrides it.
    pub overridden: bool,
    /// The scenario's override, as stored.
    #[serde(rename = "override")]
    pub over: Option<EventOverrideData>,
    /// The event, with the scenario's override applied.
    pub event: EventData,
}

/// `list_events`.
#[derive(Clone, Debug, Deserialize)]
pub struct EventsResult {
    /// The shared events, then the scenario's own.
    pub events: Vec<EventRow>,
}

/// The law that sets a milestone.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CitationData {
    /// The document's title.
    pub document: String,
    /// The section within it.
    pub section: String,
}

/// A later change of a milestone that a scheduled change of law makes.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MilestoneChangeData {
    /// The month it changes.
    pub when: Month,
    /// What changes.
    pub label: crate::format::LabelOut,
}

/// One milestone of `list_milestones`: a dated age the pack sets for a person.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MilestoneData {
    /// The person.
    pub who: String,
    /// The pack's code.
    pub code: String,
    /// The month.
    pub when: Month,
    /// What it is.
    pub label: crate::format::LabelOut,
    /// The law that sets it.
    pub citation: CitationData,
    /// Later changes.
    #[serde(default)]
    pub changes: Vec<MilestoneChangeData>,
}

/// `list_milestones`.
#[derive(Clone, Debug, Deserialize)]
pub struct MilestonesResult {
    /// Each person's milestones.
    pub milestones: Vec<MilestoneData>,
}

/// `list_events`: the shared events, and with a scenario its own, overrides applied.
#[derive(Clone, Debug, Serialize)]
pub struct ListEvents<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<&'a str>,
}

/// `add_event`, `update_event`.
#[derive(Clone, Debug, Serialize)]
pub struct PutEvent<'a> {
    /// The household's id.
    pub household: &'a str,
    /// Where the event lives.
    pub scope: EventScope,
    /// The scenario, for a scenario's own event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<&'a str>,
    /// The whole event.
    pub event: &'a EventData,
}

/// `remove_event`: without `confirm` it only previews.
#[derive(Clone, Debug, Serialize)]
pub struct RemoveEvent<'a> {
    /// The household's id.
    pub household: &'a str,
    /// Where the event lives.
    pub scope: EventScope,
    /// The scenario, for a scenario's own event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario: Option<&'a str>,
    /// The event's id.
    pub id: &'a str,
    /// Whether to remove, rather than preview.
    pub confirm: bool,
}

/// `set_event_override`.
#[derive(Clone, Debug, Serialize)]
pub struct SetOverride<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The shared event's id.
    pub event: &'a str,
    /// The whole override.
    #[serde(rename = "override")]
    pub over: &'a EventOverrideData,
}

/// `clear_event_override`, `detach_event`.
#[derive(Clone, Debug, Serialize)]
pub struct OfEvent<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The shared event's id.
    pub event: &'a str,
}

// ---- a scenario's drawdown, conversions and moves (docs/07 §7.4, §7.7, §7.8) ----
//
// Mirrors of the core's types, as the point types above are: `deny_unknown_fields` where the core has it, so a policy the
// Withdrawals screen sends back whole loses nothing.

/// A scenario's drawdown policy (§7.4 `DrawdownPolicy`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum DrawdownData {
    /// In proportion to balances, in the role order.
    #[default]
    Proportional,
    /// A list of phases, each with its own order.
    Phased(Vec<PhaseData>),
}

/// One phase of a phased policy (§7.4 `DrawdownPhase`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PhaseData {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// When it starts; it runs until the next phase starts.
    pub start: PhaseStartData,
    /// How it draws.
    pub rule: PhaseRuleData,
    /// The order it draws in.
    pub stack: Vec<StackEntryData>,
}

/// When a phase starts (§7.4 `PhaseStart`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum PhaseStartData {
    /// At a point in the plan.
    Boundary(Boundary),
    /// When the pack's rules first open accounts of this kind.
    AccessOpens(String),
}

/// How a phase draws (§7.4 `PhaseRule`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum PhaseRuleData {
    /// Down the stack until the period's need is met.
    #[default]
    Stack,
    /// Pension income until a pack target is reached.
    FillTarget {
        /// The pack's target.
        target: String,
        /// Whose target; `None` for one that belongs to the household.
        person: Option<String>,
    },
}

/// One entry in a phase's order (§7.4 `StackEntry`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StackEntryData {
    /// Where the money comes from.
    pub source: StackSourceData,
    /// A balance the phase leaves in the source.
    pub floor: f64,
}

/// The account or kind a stack entry draws from (§7.4 `StackSource`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum StackSourceData {
    /// One account.
    Account(String),
    /// Every account of a pack kind.
    Kind(String),
}

/// How much a conversion moves (§7.8 `ConversionRule`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum ConversionRuleData {
    /// Until taxable income reaches a pack target.
    FillTarget {
        /// The pack's target.
        target: String,
        /// Whose target; `None` for the household's.
        person: Option<String>,
    },
    /// A yearly amount.
    Fixed {
        /// The amount, in plan-start money.
        amount: f64,
        /// How it grows.
        growth: Growth,
    },
    /// A total spread evenly over a number of years.
    Spread {
        /// The total.
        total: f64,
        /// The years.
        years: u32,
    },
}

/// A yearly policy for moving money between wrappers, with tax paid on the move (§7.8 `ConversionPolicy`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ConversionData {
    /// The account the money leaves.
    pub from: String,
    /// The account it enters.
    pub to: String,
    /// How much moves.
    pub rule: ConversionRuleData,
    /// When it starts.
    pub start: Boundary,
    /// When it ends, inclusive.
    pub end: Boundary,
    /// An account the tax on the move is paid from; `None` for the drawdown order.
    pub pay_tax_from: Option<String>,
}

/// A dated change of region (§7.7 `RegionMove`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RegionMoveData {
    /// When the move happens.
    pub from: Boundary,
    /// The pack region moved to.
    pub region: String,
}

/// Whether a target belongs to a person or the household (§7.4 `TargetScope`).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum TargetScopeData {
    /// Each person has their own.
    Person,
    /// One for the household.
    Household,
}

/// A band or allowance a phase or a conversion may fill (§7.4 `TargetSpec`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TargetData {
    /// The pack-namespaced id.
    pub id: String,
    /// Whose it is.
    pub scope: TargetScopeData,
    /// The English label, the catalogue key.
    pub label_key: String,
}

/// `list_targets`.
#[derive(Clone, Debug, Deserialize)]
pub struct TargetsResult {
    /// The pack's id.
    pub pack: String,
    /// The targets.
    pub targets: Vec<TargetData>,
}

/// A conversion a pack allows, from one account kind to another (§7.8 `ConversionSpec`).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ConversionPairData {
    /// The kind the money leaves.
    pub from: String,
    /// The kind it enters.
    pub to: String,
    /// The English name of the panel for it, the catalogue key.
    pub label_key: String,
}

/// `list_conversion_pairs`.
#[derive(Clone, Debug, Deserialize)]
pub struct PairsResult {
    /// The pack's id.
    pub pack: String,
    /// The pairs.
    pub conversion_pairs: Vec<ConversionPairData>,
}

/// `set_drawdown`.
#[derive(Clone, Debug, Serialize)]
pub struct SetDrawdown<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole policy.
    pub drawdown: &'a DrawdownData,
}

/// `set_conversions`.
#[derive(Clone, Debug, Serialize)]
pub struct SetConversions<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole list.
    pub conversions: &'a [ConversionData],
}

/// `set_moves`.
#[derive(Clone, Debug, Serialize)]
pub struct SetMoves<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole list.
    pub moves: &'a [RegionMoveData],
}

/// `set_assumptions`.
#[derive(Clone, Debug, Serialize)]
pub struct SetAssumptions<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
    /// The whole assumptions.
    pub assumptions: &'a Assumptions,
}

/// `clone_scenario`.
#[derive(Clone, Debug, Serialize)]
pub struct CloneScenario<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario copied.
    pub from: &'a str,
    /// The copy's id.
    pub id: &'a str,
    /// The copy's name.
    pub name: &'a str,
}

/// `rename_scenario`.
#[derive(Clone, Debug, Serialize)]
pub struct RenameScenario<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub id: &'a str,
    /// The new name.
    pub name: &'a str,
}

/// `list_targets` and `list_conversion_pairs` of one scenario's plan.
#[derive(Clone, Debug, Serialize)]
pub struct PackListsOf<'a> {
    /// The household's id.
    pub household: &'a str,
    /// The scenario's id.
    pub scenario: &'a str,
}
