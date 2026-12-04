//! The typed results and arguments of the household operations the screens call (docs/07 §11.7 C2): `get_household`,
//! which the Overview reads too, `list_kinds`, `debt_schedule` and a removal's preview, and the household's accounts,
//! debts and property as the `add_*` and `update_*` operations take them back.
//!
//! An item a screen sends back whole (an account, a debt, a property) keeps every field it does not name in `rest`, so
//! an update never drops what the screen does not show. A result that no longer matches is a test failure in
//! `tests/it/accounts.rs`, not a surprise at run time.

use crate::shell::results::Month;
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
    /// The month its facts describe.
    pub as_of: Month,
    /// Its people.
    pub people: Vec<PersonRow>,
    /// Its accounts.
    pub accounts: Vec<AccountItem>,
    /// Its entitlements, by id and name.
    #[serde(default)]
    pub entitlements: Vec<EntitlementRow>,
    /// Its debts.
    pub liabilities: Vec<DebtItem>,
    /// Its property.
    pub properties: Vec<PropertyItem>,
    /// Its scenarios.
    pub scenarios: Vec<ScenarioItem>,
    /// Its shared events: read only for the ids of the items they plan.
    #[serde(default)]
    pub events: Vec<EventItem>,
}

impl HouseholdData {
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

/// A person, by id and name, with their date of birth.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PersonRow {
    /// Their id.
    pub id: String,
    /// Their name.
    pub name: String,
    /// Their date of birth.
    pub birth: Birth,
}

/// A date of birth, as the household holds it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub struct Birth {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
}

/// An entitlement, by id and name.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EntitlementRow {
    /// Its id.
    pub id: String,
    /// Its name.
    pub name: String,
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

/// How a property's value grows (docs/07 §5.4).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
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
}

/// A scenario's assumptions (docs/07 §5.3, §7.5), as `get_household` gives them.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Assumptions {
    /// Yearly inflation.
    pub inflation: f64,
    /// The mean yearly return of each allocation.
    pub returns: Rates,
    /// The spread of each allocation's yearly return.
    pub volatility: Rates,
    /// The shape of the yearly returns.
    pub shape: Shape,
    /// The rate the single path grows at.
    pub deterministic_rate: DeterministicRate,
    /// The correlation between the allocations.
    pub correlation: Correlation,
}

/// A rate for each allocation.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Rates {
    /// The very aggressive allocation's.
    pub very_aggressive: f64,
    /// The aggressive allocation's.
    pub aggressive: f64,
    /// The moderate allocation's.
    pub moderate: f64,
    /// The conservative allocation's.
    pub conservative: f64,
    /// The very conservative allocation's.
    pub very_conservative: f64,
}

/// The shape of the yearly returns' distribution.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Shape {
    /// Normal.
    Normal,
    /// Log-normal, matched to the same mean and spread.
    LogNormal,
}

/// The rate the single path grows at.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum DeterministicRate {
    /// The compound (geometric) average.
    Median,
    /// The simple (arithmetic) average.
    Arithmetic,
}

/// The correlation between the allocations' yearly returns.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub enum Correlation {
    /// One value for every pair.
    Uniform(f64),
    /// A value for each pair.
    Matrix(Vec<Vec<f64>>),
}

/// The contributions a scenario makes to one account.
#[derive(Clone, Debug, Default, Deserialize)]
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
}

/// A recurring contribution.
#[derive(Clone, Debug, Deserialize)]
pub struct ContributionItem {
    /// Its name.
    pub name: String,
    /// How its amount is worked out.
    pub rule: ContributionRule,
    /// When it starts.
    pub start: Value,
    /// When it ends.
    pub end: Value,
}

/// How a recurring contribution's amount is worked out (docs/07 §5.3).
#[derive(Clone, Debug, Deserialize)]
pub enum ContributionRule {
    /// A share of the owner's earnings.
    PercentOfEarnings {
        /// The share, as a fraction.
        percent: f64,
    },
    /// A yearly amount, in plan-start money.
    FlatAmount {
        /// The amount.
        amount: f64,
    },
    /// The most the pack's law allows.
    PackMaximum,
}

/// A one-time contribution.
#[derive(Clone, Debug, Deserialize)]
pub struct OneTimeItem {
    /// Its name.
    pub name: String,
    /// The amount, in plan-start money.
    pub amount: f64,
    /// When it is paid.
    pub date: Value,
}

/// What an employer pays in.
#[derive(Clone, Debug, Deserialize)]
pub struct EmployerItem {
    /// A share of earnings paid whatever the employee pays.
    pub fixed_percent: f64,
    /// Matching tiers.
    #[serde(default)]
    pub tiers: Vec<Value>,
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
}

/// `list_kinds`: the pack's account kinds and the fields of a property's `pack`.
#[derive(Clone, Debug, Deserialize)]
pub struct Kinds {
    /// The pack's id.
    pub pack: String,
    /// Its account kinds.
    pub account_kinds: Vec<KindSpec>,
    /// The fields of a property's `pack`, in form order.
    pub property_fields: Vec<FieldSpec>,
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
