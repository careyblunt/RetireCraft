//! A household with every kind of nested value survives writing and reading back (docs/07 §8.2).
//! It guards the model's serde shape: a type that writes but can't be read (a `&'static str`, an
//! untagged enum that reads back as another variant) fails here before it reaches the store.

use std::collections::BTreeMap;

use retirecraft_core::model::account::{
    Account, AccountPolicy, AllocationRef, Contribution, ContributionRule, EmployerRule, MatchTier, Observation,
    ObservationSource, OneTimeContribution, Role, StepUp,
};
use retirecraft_core::model::assumptions::{
    AssumptionSources, Assumptions, Correlation, DeterministicRate, ReturnShape, StrategyRates,
};
use retirecraft_core::model::dependant::{Dependant, Relationship};
use retirecraft_core::model::drawdown::{
    DrawdownPhase, DrawdownPolicy, PhaseRule, PhaseStart, StackEntry, StackSource,
};
use retirecraft_core::model::event::{
    Effect, Event, EventCategory, EventEnd, EventOverride, Overpayment, PlannedLoan, PlannedProperty,
};
use retirecraft_core::model::household::{
    DisplayPrefs, Entitlement, EntitlementPolicy, Household, JurisRef, PersonPolicy, Scenario,
};
use retirecraft_core::model::person::Person;
use retirecraft_core::model::policy::{
    AnnuityAmount, AnnuityEvent, ConversionPolicy, ConversionRule, Escalation, RegionMove,
};
use retirecraft_core::model::stream::{
    CashFlowStream, EventEdge, GrowthRule, SpendingClass, StreamBoundary, StreamDirection, StreamKind, Who,
};
use retirecraft_core::returns::{ReturnBasis, StressReturns, StressSequence, StressStart};
use retirecraft_core::spending::{GuardrailMeasure, Restore, SpendingRule};
use retirecraft_core::{
    Character, Date, DebtObservation, IncomeBreakdown, Liability, LiabilityKind, PackData, Property, PropertyUse,
    RateStep, Repayment, ValueObservation, YearMonth,
};

fn ym(year: i32, month: u8) -> YearMonth {
    YearMonth { year, month }
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn household() -> Household {
    let pack = PackData(serde_json::json!({ "relief": "at_source", "used": 1200.5 }));
    let event = Event {
        id: "uni".into(),
        name: "University".into(),
        category: EventCategory::Education,
        about: Some(Who::Dependant("kid".into())),
        start: StreamBoundary::AtAge(Who::Dependant("kid".into()), 18),
        end: Some(EventEnd::For { months: 36 }),
        effects: vec![
            Effect::Flow {
                direction: StreamDirection::Expense,
                annual_amount: 9000.0,
                growth: GrowthRule::Inflation { floor: Some(0.0), cap: Some(0.05) },
                class: SpendingClass::Discretionary,
                character: Character::Other("flat.custom".into()),
                counterparty: Some(Who::Dependant("kid".into())),
            },
            Effect::Overpay {
                liability: "mortgage".into(),
                amount: Overpayment::ClearInFull,
                from: Some("cash".into()),
            },
            Effect::BuyProperty {
                property: PlannedProperty {
                    id: "flat".into(),
                    name: "Flat".into(),
                    usage: PropertyUse::Other,
                    owners: vec![("a".into(), 1.0)],
                    growth: GrowthRule::Fixed(0.02),
                    pack: PackData::default(),
                },
                price: 150_000.0,
                costs: 5_000.0,
                from: None,
                loan: Some(PlannedLoan {
                    id: "loan".into(),
                    name: "Loan".into(),
                    amount: 50_000.0,
                    annual_rate: 0.05,
                    repayment: Repayment::Term { ends: ym(2040, 3) },
                }),
            },
        ],
        note: String::new(),
    };
    let scenario = Scenario {
        id: "base".into(),
        name: "Base".into(),
        people: BTreeMap::from([("a".into(), PersonPolicy { retirement: ym(2031, 9), life_expectancy_age: 92 })]),
        accounts: BTreeMap::from([(
            "pot".into(),
            AccountPolicy {
                contributions: vec![Contribution {
                    id: "c1".into(),
                    name: "Monthly".into(),
                    rule: ContributionRule::PercentOfEarnings {
                        percent: 0.05,
                        step_up: Some(StepUp { points_per_year: 0.01, cap: 0.1 }),
                    },
                    start: StreamBoundary::PlanStart,
                    end: StreamBoundary::AtRetirement("a".into()),
                }],
                one_time: vec![OneTimeContribution {
                    id: "o1".into(),
                    name: "Bonus".into(),
                    amount: 1000.0,
                    growth: GrowthRule::None,
                    date: StreamBoundary::Date(ym(2027, 1)),
                }],
                employer: Some(EmployerRule {
                    fixed_percent: 0.03,
                    tiers: vec![MatchTier { employee_percent: 0.05, match_percent: 0.5 }],
                }),
                pack: PackData::default(),
            },
        )]),
        entitlements: BTreeMap::from([("ent".into(), EntitlementPolicy { pack: pack.clone() })]),
        streams: vec![CashFlowStream {
            id: "pay".into(),
            name: "Pay".into(),
            owner: Some("a".into()),
            direction: StreamDirection::Income,
            annual_amount: 40_000.0,
            start: StreamBoundary::PlanStart,
            end: StreamBoundary::Event { id: "uni".into(), edge: EventEdge::End, offset_months: -2 },
            growth: GrowthRule::Inflation { floor: None, cap: None },
            survivor_percentage: Some(0.5),
            kind: StreamKind::DefinedBenefit,
            character: Character::Earnings,
            class: SpendingClass::Essential,
        }],
        events: vec![],
        event_overrides: BTreeMap::from([(
            "uni".into(),
            EventOverride {
                enabled: Some(true),
                start: Some(StreamBoundary::Milestone { who: "a".into(), code: "flat.milestone".into() }),
                end: Some(EventEnd::Until(StreamBoundary::BeforeDeath { who: "a".into(), months: 24 })),
                scale: Some(1.5),
            },
        )]),
        assumptions: Assumptions {
            inflation: Some(0.025),
            returns: StrategyRates { moderate: 0.05, ..StrategyRates::default() }.into(),
            volatility: StrategyRates { moderate: 0.1, ..StrategyRates::default() }.into(),
            shape: ReturnShape::LogNormal,
            deterministic_rate: DeterministicRate::Median,
            correlation: Some(Correlation::Matrix(vec![vec![1.0, 0.3], vec![0.3, 1.0]])),
            sweep_surplus_from: Some(StreamBoundary::DebtCleared("mortgage".into())),
            reinvest_into: Some("cash".into()),
            survivor_expense_factor: Some(0.7),
            sources: AssumptionSources::entered(),
        },
        drawdown: DrawdownPolicy::Phased(vec![DrawdownPhase {
            id: "p1".into(),
            name: "Fill".into(),
            start: PhaseStart::AccessOpens("flat.pension".into()),
            rule: PhaseRule::FillTarget { target: "flat.band".into(), person: Some("a".into()) },
            stack: vec![StackEntry { source: StackSource::Kind("flat.pension".into()), floor: 0.0 }],
        }]),
        moves: vec![RegionMove { from: StreamBoundary::AtDeath("a".into()), region: "north".into() }],
        annuities: vec![AnnuityEvent {
            from: "pot".into(),
            when: StreamBoundary::AtAge(Who::Person("a".into()), 75),
            amount: AnnuityAmount::Share(0.5),
            tax_free_first: true,
            rate: 0.06,
            escalation: Escalation::Fixed(0.03),
            survivor: Some(("a".into(), 0.5)),
            guarantee_years: Some(5),
        }],
        conversions: vec![ConversionPolicy {
            from: "pot".into(),
            to: "cash".into(),
            rule: ConversionRule::Spread { total: 10_000.0, years: 4 },
            start: StreamBoundary::PlanStart,
            end: StreamBoundary::PlanEnd,
            pay_tax_from: None,
        }],
        spending_rule: SpendingRule::Guardrail {
            measure: GuardrailMeasure::WithdrawalRate {
                until: Some(StreamBoundary::AtAge(Who::Person("a".into()), 85)),
            },
            trigger: 1.2,
            release: 0.9,
            cut: 0.1,
            restore: Restore::InSteps(0.5),
        },
        stress: vec![StressSequence {
            name: "Fall".into(),
            enabled: true,
            start: StressStart::Offset(3),
            years: 3,
            returns: StressReturns::AllTiers(-0.15),
            basis: ReturnBasis::Real,
            inflation: Some(0.06),
        }],
        pack: pack.clone(),
        display: DisplayPrefs { real: true },
    };
    Household {
        schema_version: 1,
        id: "h1".into(),
        name: "Test household".into(),
        sample: true,
        jurisdiction: JurisRef { pack: "flat".into(), region: Some("north".into()) },
        currency: "EUR".into(),
        as_of: ym(2026, 12),
        people: vec![Person { id: "a".into(), name: "A".into(), birth: date(1966, 4, 6), pack: pack.clone() }],
        dependants: vec![Dependant {
            id: "kid".into(),
            name: "Kid".into(),
            birth: date(2012, 9, 1),
            relationship: Relationship::Child,
            pack: PackData::default(),
        }],
        accounts: vec![Account {
            id: "pot".into(),
            owner: "a".into(),
            name: "Pot".into(),
            kind: "flat.pension".into(),
            role: Role::PreTaxPension,
            fee: 0.004,
            allocation: AllocationRef::FixedRate(0.04),
            observations: vec![Observation {
                as_of: ym(2026, 12),
                balance: 250_000.0,
                cost_basis: None,
                source: ObservationSource::Manual,
            }],
            pack,
        }],
        liabilities: vec![Liability {
            id: "mortgage".into(),
            name: "Mortgage".into(),
            kind: LiabilityKind::Mortgage,
            owners: vec![("a".into(), 1.0)],
            observations: vec![DebtObservation { as_of: ym(2026, 12), balance: 80_000.0 }],
            rate: vec![RateStep { from: ym(2026, 12), annual_rate: 0.045 }],
            repayment: Repayment::Payment { monthly: 900.0 },
            secured_on: Some("home".into()),
        }],
        properties: vec![Property {
            id: "home".into(),
            name: "Home".into(),
            usage: PropertyUse::MainHome,
            owners: vec![("a".into(), 1.0)],
            observations: vec![ValueObservation { as_of: ym(2026, 12), value: 400_000.0 }],
            cost_basis: None,
            growth: GrowthRule::Inflation { floor: None, cap: None },
            pack: PackData::default(),
        }],
        events: vec![event],
        entitlements: vec![Entitlement {
            id: "ent".into(),
            owner: "a".into(),
            name: "Pension".into(),
            kind: "flat.entitlement".into(),
            pack: PackData::default(),
        }],
        sources: vec![],
        scenarios: vec![scenario],
    }
}

#[test]
fn a_household_reads_back_as_it_was_written() {
    let written = household();
    let text = serde_json::to_string(&written).expect("serialise");
    let read: Household = serde_json::from_str(&text).expect("deserialise");
    assert_eq!(read, written);
}

#[test]
fn income_with_a_pack_character_reads_back() {
    let written = IncomeBreakdown {
        by_person: BTreeMap::from([(
            "a".into(),
            BTreeMap::from([(Character::Earnings, 1000.0), (Character::Other("flat.custom".into()), 250.0)]),
        )]),
    };
    let text = serde_json::to_string(&written).expect("serialise");
    let read: IncomeBreakdown = serde_json::from_str(&text).expect("deserialise");
    assert_eq!(read, written);
}

#[test]
fn unknown_fields_are_refused() {
    let mut value = serde_json::to_value(household()).expect("serialise");
    value["people"][0]["nickname"] = serde_json::json!("Al");
    assert!(serde_json::from_value::<Household>(value).is_err(), "a misspelt person field was accepted");

    let mut boundary = serde_json::json!({ "Event": { "id": "uni", "edge": "End", "offset_months": 0 } });
    assert!(serde_json::from_value::<StreamBoundary>(boundary.clone()).is_ok(), "the well-formed variant failed");
    boundary["Event"]["offset"] = serde_json::json!(1);
    assert!(serde_json::from_value::<StreamBoundary>(boundary).is_err(), "a misspelt variant field was accepted");
}
