//! The pack's account kinds, its entitlement kind, its regions and the schemas of its data
//! (docs/07 §5.6, §6.1; us.md §4.1, §11, §12.1, §17.2). Every label and help text is an English
//! catalogue key (R14).

use retirecraft_core::model::account::Role;
use retirecraft_core::{ChoiceSpec, EntitlementSpec, FieldSet, FieldSpec, FieldType, KindSpec, RegionSpec};

/// Traditional 401(k) or 403(b) (us.md §4.1).
pub const TRAD_401K: &str = "us.trad_401k";
/// Roth 401(k) or 403(b), a designated Roth account (us.md §4.1).
pub const ROTH_401K: &str = "us.roth_401k";
/// Governmental 457(b) (us.md §4.1).
pub const GOV_457B: &str = "us.457b";
/// Traditional IRA (us.md §4.1).
pub const TRAD_IRA: &str = "us.trad_ira";
/// SEP IRA (us.md §4.1).
pub const SEP_IRA: &str = "us.sep_ira";
/// SIMPLE IRA (us.md §4.1).
pub const SIMPLE_IRA: &str = "us.simple_ira";
/// Roth IRA (us.md §4.1).
pub const ROTH_IRA: &str = "us.roth_ira";
/// Health savings account (us.md §4.1).
pub const HSA: &str = "us.hsa";
/// Taxable brokerage account (us.md §4.1).
pub const TAXABLE: &str = "us.taxable";
/// Savings (us.md §4.1).
pub const SAVINGS: &str = "us.savings";

/// Social Security, the pack's one entitlement kind (us.md §12.1).
pub const SOCIAL_SECURITY: &str = "us.social_security";

/// The kinds with lifetime required minimum distributions (us.md §5.1).
pub const RMD_KINDS: &[&str] = &[TRAD_401K, GOV_457B, TRAD_IRA, SEP_IRA, SIMPLE_IRA];

/// The Roth kinds, whose contribution basis comes out first (us.md §4.4).
pub const ROTH_KINDS: &[&str] = &[ROTH_401K, ROTH_IRA];

/// The employer-plan kinds, to which the Rule of 55 applies (us.md §4.3; not an IRA, §72(t)(3)(A)).
pub const PLAN_KINDS: &[&str] = &[TRAD_401K, ROTH_401K];

/// The owner's own non-Roth IRAs, whose required distributions are worked out for each and may be
/// taken from any of them (us.md §5.2 [S25 (e)(1)(i), (e)(2)(i)]).
pub const IRA_RMD_KINDS: &[&str] = &[TRAD_IRA, SEP_IRA, SIMPLE_IRA];

/// The pre-tax kinds that bear the §72(t) additional tax before 59½ (us.md §4.3): every
/// qualified retirement plan and IRA [S13 §4974(c)]; not a governmental 457(b) [S12 §72(t)(9)].
pub const PENALISED_KINDS: &[&str] = &[TRAD_401K, TRAD_IRA, SEP_IRA, SIMPLE_IRA];

/// The kinds a person's being an active participant turns on for the IRA deduction (us.md §11.4).
pub const ACTIVE_PARTICIPANT_KINDS: &[&str] = &[TRAD_401K, ROTH_401K, SEP_IRA, SIMPLE_IRA];

/// The kinds whose money may buy an annuity (docs/07 §7.11): traditional IRAs and 401(k)-type
/// accounts, whose annuity pays ordinary income (us.md §4.1 [S31 "Fully Taxable Payments"]).
pub const ANNUITY_SOURCES: &[&str] = &[TRAD_401K, TRAD_IRA, SEP_IRA, SIMPLE_IRA];

/// `prior_year_end_balance`: the first year's RMD base (us.md §5.3).
pub const PRIOR_YEAR_END_BALANCE: &str = "prior_year_end_balance";
/// `contribution_basis`: what has gone into a Roth account and comes out first (us.md §4.4).
pub const CONTRIBUTION_BASIS: &str = "contribution_basis";
/// `higher_limit`: a SIMPLE IRA with the higher deferral limit (us.md §11.5).
pub const HIGHER_LIMIT: &str = "higher_limit";
/// `coverage`: an HSA's HDHP coverage, self-only or family (us.md §11.6).
pub const COVERAGE: &str = "coverage";
/// `hdhp_coverage`: whether the owner has HDHP coverage (us.md §11.6).
pub const HDHP_COVERAGE: &str = "hdhp_coverage";
/// The code for self-only HDHP coverage (us.md §11.6).
pub const SELF_ONLY: &str = "self_only";
/// The code for family HDHP coverage (us.md §11.6).
pub const FAMILY: &str = "family";
/// `dividend_yield`: the share of a brokerage account's balance paid as dividends each year, an
/// assumption on the scenario, not law (us.md §4.1).
pub const DIVIDEND_YIELD: &str = "dividend_yield";

/// `filing_status`, the scenario's one decision here (us.md §2).
pub const FILING_STATUS: &str = "filing_status";
/// The code for single.
pub const SINGLE: &str = "single";
/// The code for married filing jointly.
pub const MARRIED_FILING_JOINTLY: &str = "married_filing_jointly";

/// `prior_year_wages_over_roth_threshold`: the Roth catch-up test for the plan's first year
/// (us.md §11.1).
pub const PRIOR_WAGES_OVER_THRESHOLD: &str = "prior_year_wages_over_roth_threshold";
/// Person fact: an active participant in an employer plan, for the IRA deduction (us.md §11.4).
/// A year with money paid into their 401(k), 403(b), SEP or SIMPLE IRA always counts; otherwise
/// yes holds while they work, and empty or no means not one.
pub const ACTIVE_PARTICIPANT: &str = "active_participant";
/// `buys_marketplace_coverage`: for the ACA ceiling warning (us.md §15.3).
pub const BUYS_MARKETPLACE_COVERAGE: &str = "buys_marketplace_coverage";

/// `benefit_at_full_retirement_age`: the entered PIA, monthly, in today's money (us.md §12.1, §9 Q17).
pub const BENEFIT_AT_FRA: &str = "benefit_at_full_retirement_age";
/// `in_payment`: the monthly amount already being paid (us.md §12.1).
pub const IN_PAYMENT: &str = "in_payment";
/// `claim_month`: when the benefit is claimed, 62 to 70 (us.md §12.1, §12.3, §12.4).
pub const CLAIM_MONTH: &str = "claim_month";
/// `cola_rate`: a fixed yearly cost-of-living rise in place of the inflation path (us.md §12.5).
pub const COLA_RATE: &str = "cola_rate";

fn field(name: &'static str, label_key: &'static str, ty: FieldType, help_key: &'static str) -> FieldSpec {
    FieldSpec { name, label_key, ty, required: false, shown_when: None, help_key: Some(help_key), unit_key: None }
}

fn money() -> FieldType {
    FieldType::Money { min: Some(0.0), max: None }
}

fn prior_year_end_balance() -> FieldSpec {
    field(
        PRIOR_YEAR_END_BALANCE,
        "Balance on 31 December last year",
        money(),
        "The account's balance at the end of the year before the plan starts. The first year's required \
         minimum distribution is worked out from it. Leave it empty to use the balance you entered.",
    )
}

fn contribution_basis() -> FieldSpec {
    field(
        CONTRIBUTION_BASIS,
        "Contributions and conversions to date",
        money(),
        "What has been paid or converted into this Roth account, less what has come out. Before 59½ this part \
         comes out first, with no tax. Leave it empty if you don't know it: then every early withdrawal is \
         treated as earnings.",
    )
}

/// The account kinds and their facts (us.md §4.1, §4.4, §5.3, §11.5, §11.6).
pub fn kind_specs() -> Vec<KindSpec> {
    let kind = |id: &str, role, label_key, fields: Vec<FieldSpec>| KindSpec {
        id: id.to_owned(),
        role,
        label_key,
        fields: FieldSet { fields },
        policy_fields: FieldSet::default(),
    };
    vec![
        kind(TRAD_401K, Role::PreTaxPension, "Traditional 401(k) or 403(b)", vec![prior_year_end_balance()]),
        kind(ROTH_401K, Role::TaxFreeWrapper, "Roth 401(k) or 403(b)", vec![contribution_basis()]),
        kind(GOV_457B, Role::PreTaxPension, "Governmental 457(b)", vec![prior_year_end_balance()]),
        kind(TRAD_IRA, Role::PreTaxPension, "Traditional IRA", vec![prior_year_end_balance()]),
        kind(SEP_IRA, Role::PreTaxPension, "SEP IRA", vec![prior_year_end_balance()]),
        kind(
            SIMPLE_IRA,
            Role::PreTaxPension,
            "SIMPLE IRA",
            vec![
                prior_year_end_balance(),
                field(
                    HIGHER_LIMIT,
                    "Plan has the higher deferral limit",
                    FieldType::Bool,
                    "Some employers' SIMPLE plans allow a higher yearly deferral. Your plan's documents say \
                     whether yours does.",
                ),
            ],
        ),
        kind(ROTH_IRA, Role::TaxFreeWrapper, "Roth IRA", vec![contribution_basis()]),
        kind(
            HSA,
            Role::HealthWrapper,
            "Health savings account (HSA)",
            vec![
                field(
                    COVERAGE,
                    "Health plan coverage",
                    FieldType::Choice(vec![
                        ChoiceSpec { code: SELF_ONLY, label_key: "Self-only" },
                        ChoiceSpec { code: FAMILY, label_key: "Family" },
                    ]),
                    "Whether the high-deductible health plan covers only you or your family. It sets the \
                     yearly contribution limit.",
                ),
                field(
                    HDHP_COVERAGE,
                    "Covered by a high-deductible health plan",
                    FieldType::Bool,
                    "Contributions to an HSA are allowed only while you are covered by a high-deductible \
                     health plan.",
                ),
            ],
        ),
        KindSpec {
            policy_fields: FieldSet {
                fields: vec![field(
                    DIVIDEND_YIELD,
                    "Dividend yield",
                    FieldType::Rate { min: Some(0.0), max: Some(1.0) },
                    "The share of the account's value paid out as dividends each year. Dividends are taxed in the \
                     year they are paid, as qualified dividends.",
                )],
            },
            ..kind(TAXABLE, Role::Taxable, "Taxable brokerage account", Vec::new())
        },
        kind(SAVINGS, Role::Cash, "Savings", Vec::new()),
    ]
}

/// Social Security (us.md §12.1).
pub fn entitlement_specs() -> Vec<EntitlementSpec> {
    vec![EntitlementSpec {
        id: SOCIAL_SECURITY.to_owned(),
        label_key: "Social Security",
        fields: FieldSet {
            fields: vec![
                FieldSpec {
                    required: true,
                    ..field(
                        BENEFIT_AT_FRA,
                        "Monthly benefit at full retirement age",
                        money(),
                        "The monthly benefit your Social Security statement shows at your full retirement age, \
                         in today's money.",
                    )
                },
                field(
                    IN_PAYMENT,
                    "Monthly amount paid now",
                    money(),
                    "If you already receive Social Security, the monthly amount you are paid now. Leave it empty \
                     if you haven't claimed yet.",
                ),
            ],
        },
        policy_fields: FieldSet {
            fields: vec![
                field(
                    CLAIM_MONTH,
                    "Month you claim",
                    FieldType::YearMonth,
                    "The month your benefit starts, from the month after you turn 62 up to the month you turn 70. \
                     Claiming before full retirement age lowers the benefit for life; claiming after it raises it. \
                     Leave it empty to claim at full retirement age.",
                ),
                field(
                    COLA_RATE,
                    "Yearly cost-of-living rise",
                    FieldType::Rate { min: Some(0.0), max: Some(0.2) },
                    "A fixed yearly rise for your benefit. Leave it empty for the benefit to rise with the plan's \
                     inflation.",
                ),
            ],
        },
    }]
}

/// Facts on a person (us.md §11.1, §15.3).
pub fn person_fields() -> FieldSet {
    FieldSet {
        fields: vec![
            field(
                PRIOR_WAGES_OVER_THRESHOLD,
                "Last year's wages were over the Roth catch-up threshold",
                FieldType::Bool,
                "Whether your wages last year from the employer that runs your workplace plan were over the \
                 threshold above which catch-up contributions must go to a Roth account.",
            ),
            field(
                ACTIVE_PARTICIPANT,
                "Active participant in a workplace retirement plan",
                FieldType::Bool,
                "Whether you take part in a workplace retirement plan, such as a 401(k), 403(b), SEP or SIMPLE \
                 IRA, while you work. It decides whether a traditional IRA contribution's deduction is limited \
                 by income. A year with money paid into such a plan for you always counts, whatever you choose; \
                 a 457(b) doesn't count.",
            ),
            field(
                BUYS_MARKETPLACE_COVERAGE,
                "Buys health coverage on the Marketplace",
                FieldType::Bool,
                "Whether you buy health coverage through the Health Insurance Marketplace before Medicare. If \
                 so, the plan warns when income comes near the premium tax credit's limit.",
            ),
        ],
    }
}

/// The scenario's decisions (us.md §2.1): the filing status. Married filing jointly needs two
/// people; two unmarried people each file single.
pub fn scenario_fields() -> FieldSet {
    FieldSet {
        fields: vec![FieldSpec {
            required: true,
            ..field(
                FILING_STATUS,
                "Filing status",
                FieldType::Choice(vec![
                    ChoiceSpec { code: SINGLE, label_key: "Single" },
                    ChoiceSpec { code: MARRIED_FILING_JOINTLY, label_key: "Married filing jointly" },
                ]),
                "How the household files its federal tax return. After a spouse dies, the survivor files single \
                 from the next tax year.",
            )
        }],
    }
}

/// The region for any state outside the verified set: state tax at a rate the user enters
/// (us.md §17.9).
pub const OTHER_STATE: &str = "other";

/// The regions (us.md §17.2): the states of the verified set and `other`. The set is the nine
/// states with no tax on wages less New Hampshire (§9 Q54), and CA, NY, PA, IL, GA, NC, NJ, VA and
/// OH (§17.1; Ohio on a user rate until its 2026 figures are published, §9 Q32). Michigan and New
/// Hampshire are `other` (§9 Q47, Q54). Codes are the postal codes in lower case.
pub fn region_specs() -> Vec<RegionSpec> {
    let region = |id: &str, label_key| RegionSpec { id: id.to_owned(), label_key };
    vec![
        region("ak", "Alaska"),
        region("ca", "California"),
        region("fl", "Florida"),
        region("ga", "Georgia"),
        region("il", "Illinois"),
        region("nc", "North Carolina"),
        region("nj", "New Jersey"),
        region("nv", "Nevada"),
        region("ny", "New York"),
        region("oh", "Ohio"),
        region("pa", "Pennsylvania"),
        region("sd", "South Dakota"),
        region("tn", "Tennessee"),
        region("tx", "Texas"),
        region("va", "Virginia"),
        region("wa", "Washington"),
        region("wy", "Wyoming"),
        region(OTHER_STATE, "Another state"),
    ]
}

/// The states with no tax on wages or retirement income, whose state line is zero (us.md §17.3):
/// AK, FL, NV, SD, TN, TX and WY. Washington taxes capital gains (§17.3.1); New Hampshire is
/// `other` (§9 Q54).
pub const NO_INCOME_TAX_STATES: &[&str] = &["ak", "fl", "nv", "sd", "tn", "tx", "wy"];

/// New Jersey's code, for the age-62 milestone (us.md §17.13, §9 Q51(c)).
pub const NEW_JERSEY: &str = "nj";
