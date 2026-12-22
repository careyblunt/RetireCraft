//! The pack's regions, account kinds, entitlement kinds and the schemas of its data (docs/07 §5.6,
//! §6.1; uk.md §2.7, §3, §5, §11–§16). Labels and help are English catalogue keys (R14); legal
//! proper nouns such as "ISA" and "State Pension" are the pack's (docs/07 §12.2).

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    ChoiceSpec, CmpOp, Condition, EntitlementSpec, FieldSet, FieldSpec, FieldType, FieldValue, KindSpec, RegionSpec,
};

/// England.
pub const ENGLAND: &str = "eng";
/// Wales.
pub const WALES: &str = "wls";
/// Northern Ireland.
pub const NORTHERN_IRELAND: &str = "nir";
/// Scotland.
pub const SCOTLAND: &str = "sct";

/// A workplace defined contribution pension.
pub const DC_WORKPLACE: &str = "uk.dc_workplace";
/// A self-invested personal pension.
pub const SIPP: &str = "uk.sipp";
/// A beneficiary's drawdown fund: a pension inherited by a surviving partner (uk.md §6.4, §9 Q15).
pub const BENEFICIARY_DRAWDOWN: &str = "uk.beneficiary_drawdown";
/// An ISA, cash or stocks and shares (uk.md §13.1–§13.2).
pub const ISA: &str = "uk.isa";
/// A Lifetime ISA (uk.md §13.3).
pub const LIFETIME_ISA: &str = "uk.lifetime_isa";
/// A general investment account (uk.md §14.2).
pub const GIA: &str = "uk.gia";
/// Cash savings at a bank or building society (uk.md §16.1).
pub const CASH: &str = "uk.cash";

/// The new State Pension, or an old State Pension in payment (uk.md §11).
pub const STATE_PENSION: &str = "uk.state_pension";
/// A defined benefit scheme (uk.md §12).
pub const DEFINED_BENEFIT: &str = "uk.defined_benefit";

/// The regions (uk.md §2.7 "Model at 1.0": `regions()` lists `eng`, `wls`, `nir`, `sct`). Only
/// Scotland has rates of its own for 2026/27; Wales is treated as the rest of the UK (§2.6), and
/// Northern Ireland follows Great Britain's timetables (§9 Q21).
pub fn regions() -> Vec<RegionSpec> {
    let region = |id: &str, label_key| RegionSpec { id: id.to_owned(), label_key };
    vec![
        region(ENGLAND, "England"),
        region(WALES, "Wales"),
        region(NORTHERN_IRELAND, "Northern Ireland"),
        region(SCOTLAND, "Scotland"),
    ]
}

/// The pack's names for its account roles, which the interface groups accounts under (docs/07 §6.1, #595). The UK
/// has no health account and no kind with the other role, so names neither.
pub const ROLE_NAMES: &[(Role, &str)] = &[
    (Role::PreTaxPension, "Pensions"),
    (Role::TaxFreeWrapper, "Tax-free savings"),
    (Role::Taxable, "Taxable investments"),
    (Role::Cash, "Cash"),
];

fn field(name: &'static str, label_key: &'static str, ty: FieldType, required: bool) -> FieldSpec {
    FieldSpec {
        name,
        label_key,
        ty,
        required,
        shown_when: None,
        help_key: None,
        unit_key: None,
        advanced: false,
        regions: &[],
    }
}

fn money() -> FieldType {
    FieldType::Money { min: Some(0.0), max: None }
}

fn rate() -> FieldType {
    FieldType::Rate { min: Some(0.0), max: Some(1.0) }
}

fn choice(options: &[(&'static str, &'static str)]) -> FieldType {
    FieldType::Choice(options.iter().map(|(code, label_key)| ChoiceSpec { code, label_key }).collect())
}

fn when(field: &'static str, code: &'static str) -> Option<Condition> {
    Some(Condition { field, op: CmpOp::Eq, value: FieldValue::Choice(code) })
}

/// The person field for the share of the lifetime allowance used before 6 April 2024 (uk.md §3.3).
pub const LIFETIME_ALLOWANCE_USED: &str = "lifetime_allowance_used_before_2024";

/// Per-person facts (docs/07 §5.6 `UkPersonFacts`; uk.md §3.3, §3.7): the allowances a person has
/// used across all schemes, the pre-2024 lifetime allowance percentage the standard transitional
/// rule converts, and when they first took money flexibly. All four are advanced (docs/07 §11.3,
/// #428): a technical fact most people won't know offhand, asked only after the household exists.
pub fn person_fields() -> FieldSet {
    FieldSet {
        fields: vec![
            FieldSpec {
                advanced: true,
                regions: &[],
                help_key: Some(
                    "The tax-free cash you have already taken from pensions since 6 April 2024, which counts against \
                     your lump sum allowance.",
                ),
                ..field("lump_sum_allowance_used", "Lump sum allowance used", money(), false)
            },
            FieldSpec {
                advanced: true,
                regions: &[],
                help_key: Some(
                    "Tax-free lump sums already counted against your lump sum and death benefit allowance since 6 \
                     April 2024.",
                ),
                ..field(
                    "lump_sum_and_death_benefit_allowance_used",
                    "Lump sum and death benefit allowance used",
                    money(),
                    false,
                )
            },
            FieldSpec {
                advanced: true,
                regions: &[],
                help_key: Some(
                    "If you took pension benefits before 6 April 2024: the percentage of the lifetime allowance \
                     they used, from your scheme's statements. A quarter of the allowance this used comes off both \
                     allowances above. At 100% or more, the lump sum and death benefit allowance counts as used \
                     in full.",
                ),
                ..field(
                    LIFETIME_ALLOWANCE_USED,
                    "Lifetime allowance used before 6 April 2024",
                    FieldType::Rate { min: Some(0.0), max: None },
                    false,
                )
            },
            FieldSpec {
                advanced: true,
                regions: &[],
                help_key: Some(
                    "The month you first took taxable money flexibly from a pension, if you have. From then on the \
                     money purchase annual allowance applies.",
                ),
                ..field("mpaa_triggered", "First flexible pension withdrawal", FieldType::YearMonth, false)
            },
        ],
    }
}

/// `relief` on a workplace pension: how its contributions get tax relief (uk.md §5.1).
pub const RELIEF: &str = "relief";

/// The relief method on a workplace pension (uk.md §5.1: a fact of the scheme, entered per account).
/// Optional and advanced: not entered, the plan assumes relief at source and says so (§23.1).
fn relief_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some(
            "Your scheme decides this. With relief at source you pay in after tax and the scheme claims basic-rate \
             relief; with net pay your employer takes the contribution before tax. If you don't say, the plan \
             assumes relief at source.",
        ),
        ..field(
            RELIEF,
            "How tax relief is given",
            choice(&[("relief_at_source", "Relief at source"), ("net_pay", "Net pay")]),
            false,
        )
    }
}

/// The amount already in drawdown at the balance date (docs/07 §5.6 `crystallised`; uk.md §3.2).
fn crystallised_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some("How much of the balance was already in drawdown on the date of the balance."),
        ..field("crystallised", "Amount already in drawdown", money(), false)
    }
}

/// `dividend_yield` on a general investment account: the share of its value paid as dividends each
/// year, an assumption on the scenario, not law (uk.md §14.2).
pub const DIVIDEND_YIELD: &str = "dividend_yield";
/// `interest_yield` on a general investment account: the share of its value paid as interest each
/// year (uk.md §14.2).
pub const INTEREST_YIELD: &str = "interest_yield";

fn dividend_yield_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some(
            "The share of the account's value paid out as dividends each year. Dividends are taxed in the year \
             they are paid, as dividend income.",
        ),
        ..field(DIVIDEND_YIELD, "Dividend yield", rate(), false)
    }
}

fn interest_yield_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some(
            "The share of the account's value paid out as interest each year, from bonds or cash held in it. \
             Interest is taxed in the year it is paid, as savings income.",
        ),
        ..field(INTEREST_YIELD, "Interest yield", rate(), false)
    }
}

/// `access_method` on a workplace pension or SIPP: how money comes out of it (uk.md §3.5).
pub const ACCESS_METHOD: &str = "access_method";

/// How money comes out of a defined contribution pension (uk.md §3.5): a scenario decision.
/// Optional and advanced: not entered, the plan assumes flexi-access drawdown and says so (§23.2).
fn access_method_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some(
            "With drawdown, tax-free cash comes first and later withdrawals are taxed. With an uncrystallised funds \
             pension lump sum, a quarter of each withdrawal is tax-free. If you don't say, the plan assumes \
             drawdown.",
        ),
        ..field(
            ACCESS_METHOD,
            "How money is taken out",
            choice(&[("drawdown", "Flexi-access drawdown"), ("ufpls", "Uncrystallised funds pension lump sums")]),
            false,
        )
    }
}

/// `annuity_fall` on a workplace pension or SIPP: how far a price-linked annuity bought from it
/// may fall, which decides whether buying it triggers the MPAA (uk.md §3.6).
pub const ANNUITY_FALL: &str = "annuity_fall";

/// How far the contract of a price-linked annuity lets its income fall (uk.md §3.6): a scenario
/// fact, since the annuity is a scenario decision.
fn annuity_fall_field() -> FieldSpec {
    FieldSpec {
        advanced: true,
        regions: &[],
        help_key: Some(
            "For an annuity bought from this pension that rises with prices. One whose income can fall by more \
             than the retail prices index starts the money purchase annual allowance. If you don't say, the plan \
             assumes it can.",
        ),
        ..field(
            ANNUITY_FALL,
            "How far a price-linked annuity can fall",
            choice(&[
                ("never", "Never falls (a floor of 0%)"),
                ("within_rpi", "Linked to the retail prices index, or never falling by more than it does"),
                ("beyond_rpi", "By more than the retail prices index, such as CPI with no floor"),
            ]),
            false,
        )
    }
}

/// The account kinds (uk.md §16.1 table; docs/07 Appendix C "Kinds and their rules").
pub fn kind_specs() -> Vec<KindSpec> {
    let kind = |id: &str, role, label_key, fields: Vec<FieldSpec>, policy: Vec<FieldSpec>| KindSpec {
        id: id.to_owned(),
        role,
        label_key,
        fields: FieldSet { fields },
        policy_fields: FieldSet { fields: policy },
    };
    vec![
        kind(
            DC_WORKPLACE,
            Role::PreTaxPension,
            "Workplace pension",
            vec![relief_field(), crystallised_field()],
            vec![access_method_field(), annuity_fall_field()],
        ),
        // uk.md §5.1: net pay is described only for an employer's occupational scheme, so a SIPP
        // takes relief at source and has no relief field.
        kind(
            SIPP,
            Role::PreTaxPension,
            "SIPP",
            vec![crystallised_field()],
            vec![access_method_field(), annuity_fall_field()],
        ),
        kind(
            BENEFICIARY_DRAWDOWN,
            Role::PreTaxPension,
            "Inherited pension (beneficiary's drawdown)",
            vec![FieldSpec {
                help_key: Some(
                    "Yes when the person who left it died before 75: withdrawals are then tax-free. Otherwise they \
                     are taxed as your pension income.",
                ),
                ..field("tax_free", "Tax-free withdrawals", FieldType::Bool, true)
            }],
            Vec::new(),
        ),
        kind(ISA, Role::TaxFreeWrapper, "ISA", Vec::new(), Vec::new()),
        kind(LIFETIME_ISA, Role::TaxFreeWrapper, "Lifetime ISA", Vec::new(), Vec::new()),
        kind(
            GIA,
            Role::Taxable,
            "General investment account",
            Vec::new(),
            vec![dividend_yield_field(), interest_yield_field()],
        ),
        kind(CASH, Role::Cash, "Cash savings", Vec::new(), Vec::new()),
    ]
}

/// How a stream is uprated, with a fixed rate when chosen (uk.md §11.4, §12.2, §12.3). Optional and
/// advanced: not entered, it rises with inflation and the run says so (§23.3, §23.4). The stored
/// code for "with inflation" stays `prices`, so files saved before #430 still load.
fn growth_fields(name: &'static str, label_key: &'static str, rate_name: &'static str) -> [FieldSpec; 2] {
    [
        FieldSpec {
            advanced: true,
            regions: &[],
            help_key: Some("If you don't say, the plan assumes it rises with inflation."),
            ..field(
                name,
                label_key,
                choice(&[("prices", "With inflation"), ("fixed", "A fixed rate"), ("none", "Not at all")]),
                false,
            )
        },
        FieldSpec { shown_when: when(name, "fixed"), ..field(rate_name, "Yearly rate", rate(), true) },
    ]
}

/// The entitlement kinds (uk.md §11, §12).
pub fn entitlement_specs() -> Vec<EntitlementSpec> {
    let [sp_uprating, sp_uprating_rate] = growth_fields("uprating", "How it rises each year", "uprating_rate");
    let [db_revaluation, db_revaluation_rate] =
        growth_fields("revaluation", "How it grows before it is paid", "revaluation_rate");
    let [db_indexation, db_indexation_rate] = growth_fields("indexation", "How it rises once paid", "indexation_rate");
    vec![
        EntitlementSpec {
            id: STATE_PENSION.to_owned(),
            label_key: "State Pension",
            // uk.md §11.1, §11.5, §11.6: a forecast, qualifying years, or an amount already in
            // payment for someone who reached State Pension age before 6 April 2016.
            fields: FieldSet {
                fields: vec![
                    field(
                        "basis",
                        "What you know",
                        choice(&[
                            ("forecast", "A State Pension forecast"),
                            ("qualifying_years", "My qualifying years"),
                            ("in_payment", "The amount I am paid now"),
                        ]),
                        true,
                    ),
                    FieldSpec {
                        shown_when: when("basis", "forecast"),
                        help_key: Some(
                            "The weekly amount from your forecast, in today's money. It is taken as the amount at \
                             State Pension age, uprated from today by the scenario's assumption.",
                        ),
                        ..field("weekly_forecast", "Weekly forecast", money(), true)
                    },
                    FieldSpec {
                        shown_when: when("basis", "qualifying_years"),
                        unit_key: Some("years"),
                        help_key: Some("Qualifying years on your National Insurance record, all from 6 April 2016."),
                        ..field(
                            "qualifying_years",
                            "Qualifying years so far",
                            FieldType::Integer { min: Some(0), max: Some(70) },
                            true,
                        )
                    },
                    FieldSpec {
                        shown_when: when("basis", "qualifying_years"),
                        unit_key: Some("years"),
                        ..field(
                            "further_years",
                            "Further years you expect",
                            FieldType::Integer { min: Some(0), max: Some(70) },
                            false,
                        )
                    },
                    FieldSpec {
                        shown_when: when("basis", "in_payment"),
                        ..field("weekly_in_payment", "Weekly amount paid now", money(), true)
                    },
                    FieldSpec {
                        advanced: true,
                        regions: &[],
                        help_key: Some("Any protected payment shown on your forecast, paid on top of the full rate."),
                        ..field("protected_payment", "Weekly protected payment", money(), false)
                    },
                ],
            },
            policy_fields: FieldSet {
                fields: vec![
                    FieldSpec {
                        help_key: Some(
                            "Leave empty to claim at State Pension age. A later month defers it, which raises the \
                             weekly amount.",
                        ),
                        ..field("claim", "Month you claim", FieldType::YearMonth, false)
                    },
                    sp_uprating,
                    sp_uprating_rate,
                ],
            },
        },
        EntitlementSpec {
            id: DEFINED_BENEFIT.to_owned(),
            label_key: "Defined benefit pension",
            // uk.md §12.1: everything here is the scheme's, entered by the user.
            fields: FieldSet {
                fields: vec![
                    FieldSpec {
                        help_key: Some("The yearly pension at the scheme's normal pension age, in today's money."),
                        ..field("annual_pension", "Yearly pension", money(), true)
                    },
                    FieldSpec {
                        unit_key: Some("years"),
                        ..field(
                            "normal_pension_age",
                            "Scheme's normal pension age",
                            FieldType::Integer { min: Some(50), max: Some(75) },
                            true,
                        )
                    },
                    db_revaluation,
                    db_revaluation_rate,
                    db_indexation,
                    db_indexation_rate,
                    FieldSpec {
                        advanced: true,
                        regions: &[],
                        help_key: Some("The share of the pension a surviving partner receives."),
                        ..field("survivor_fraction", "Survivor's pension", rate(), false)
                    },
                    FieldSpec {
                        advanced: true,
                        regions: &[],
                        help_key: Some("The lump sum the scheme pays for each £1 a year of pension given up."),
                        ..field(
                            "commutation_factor",
                            "Commutation factor",
                            FieldType::Money { min: Some(0.0), max: Some(100.0) },
                            false,
                        )
                    },
                    FieldSpec {
                        advanced: true,
                        regions: &[],
                        help_key: Some("A yearly amount paid on top until State Pension age, then stopped."),
                        ..field("bridging_pension", "Bridging pension", money(), false)
                    },
                ],
            },
            policy_fields: FieldSet {
                fields: vec![
                    FieldSpec {
                        help_key: Some("Leave empty to start at the scheme's normal pension age."),
                        ..field("start", "Month it starts", FieldType::YearMonth, false)
                    },
                    field(
                        "lump_sum",
                        "Tax-free lump sum",
                        choice(&[("none", "None"), ("chosen", "An amount I choose"), ("maximum", "The most allowed")]),
                        true,
                    ),
                    FieldSpec {
                        shown_when: when("lump_sum", "chosen"),
                        ..field("lump_sum_amount", "Lump sum", money(), true)
                    },
                ],
            },
        },
    ]
}

/// The scenario field that elects Marriage Allowance (uk.md §16.3, §9 Q29a).
pub const MARRIAGE_ALLOWANCE_FROM: &str = "marriage_allowance_from";

/// The scenario's decisions (docs/07 §5.6): what happens to frozen thresholds once the freeze in
/// law ends (uk.md §2.12), and who, if anyone, transfers Marriage Allowance (§16.3). The household
/// doesn't record marriage, so electing it is the scenario's decision (§16.3 "Decided").
pub fn scenario_fields() -> FieldSet {
    FieldSet {
        fields: vec![
            FieldSpec {
                advanced: true,
                regions: &[],
                help_key: Some(
                    "The personal allowance and the basic rate limit are frozen in law until 2030/31. After that the \
                     law indexes them with prices; you can assume instead that they stay frozen.",
                ),
                ..field(
                    "after_freeze",
                    "When the threshold freeze ends",
                    choice(&[("indexed", "Indexed with prices, as the law says"), ("held", "Still frozen")]),
                    false,
                )
            },
            FieldSpec {
                help_key: Some(
                    "For a married couple or civil partners: the person who transfers part of their personal \
                     allowance to the other. It applies in each year their income is below the personal allowance, \
                     the other pays no more than a basic rate, and it doesn't raise the couple's tax. Choose that \
                     person; leave it empty if you don't claim it.",
                ),
                ..field(MARRIAGE_ALLOWANCE_FROM, "Marriage Allowance: who transfers it", FieldType::Person, false)
            },
        ],
    }
}
