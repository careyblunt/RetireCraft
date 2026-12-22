//! The pack's account kinds, its entitlement kind, its regions and the schemas of its data
//! (docs/07 §5.6, §6.1; us.md §4.1, §11, §12.1, §17.2). Every label and help text is an English
//! catalogue key (R14).

use crate::state::{NORTH_CAROLINA, USER_RATE_STATES};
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
/// `is_403b`: a traditional 401(k) account that is a 403(b) plan. New Jersey takes only 401(k)
/// deferrals off wages (us.md §17.13).
pub const IS_403B: &str = "is_403b";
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
/// Person fact: receives a government pension, so New York subtracts their `DefinedBenefit` income
/// and North Carolina's Bailey deduction can cover it (us.md §17.5, §17.11). A person with both a
/// government and a private pension has all of it treated as government (us.md §10).
pub const GOVERNMENT_PENSION: &str = "government_pension";
/// Person fact: vested in a Bailey plan, so North Carolina leaves their government pension out of
/// income (us.md §17.11, decided §9 Q46(a)). A person fact, as the government pension is, because a
/// defined benefit pension is a stream, which carries no pack facts (Orchestrator's ruling on #83).
/// It covers the `DefinedBenefit` income of a person who also receives a government pension.
pub const BAILEY_VESTED: &str = "nc_bailey_vested";
/// Scenario decision: the flat state income tax rate for a state outside the verified set (us.md
/// §17.9).
pub const STATE_INCOME_TAX_RATE: &str = "state_income_tax_rate";
/// `buys_marketplace_coverage`: for the ACA ceiling warning (us.md §15.3).
pub const BUYS_MARKETPLACE_COVERAGE: &str = "buys_marketplace_coverage";

/// Property fact: every owner owned the home and lived in it as their main home for 2 of the 5 years
/// before the sale, the §121 tests (us.md §13.2). Yes unless said otherwise.
pub const MAIN_HOME_TESTS_MET: &str = "main_home_tests_met";
/// Property fact: held for investment or rental, so a loss on its sale counts (us.md §13.3, §9 Q25).
pub const INVESTMENT_OR_RENTAL: &str = "investment_or_rental";

/// Person fact: a net capital loss carried in from before the plan starts (us.md §13.1).
pub const CAPITAL_LOSS_CARRYFORWARD: &str = "capital_loss_carryforward";

/// Person fact: what the year has already brought, for a plan that starts part way through it
/// (docs/07 §7.7, us.md §3.8 "Stub period"). A group; each field in it is optional.
pub const YEAR_TO_DATE: &str = "year_to_date";
/// In `year_to_date`: wages so far this year, before pre-tax contributions.
pub const YTD_EARNINGS: &str = "earnings";
/// In `year_to_date`: interest so far this year.
pub const YTD_INTEREST: &str = "interest";
/// In `year_to_date`: dividends so far this year.
pub const YTD_DIVIDENDS: &str = "dividends";
/// In `year_to_date`: net capital gains so far this year (a loss is negative).
pub const YTD_GAINS: &str = "capital_gains";
/// In `year_to_date`: net rent so far this year.
pub const YTD_RENTAL: &str = "rental_income";
/// In `year_to_date`: taxable pensions, annuities and retirement-account withdrawals so far.
pub const YTD_PENSIONS: &str = "pensions_and_withdrawals";
/// In `year_to_date`: Social Security benefits received so far this year.
pub const YTD_SOCIAL_SECURITY: &str = "social_security";
/// In `year_to_date`: any other taxable income so far this year.
pub const YTD_OTHER: &str = "other_income";
/// In `year_to_date`: federal income tax already paid or withheld this year.
pub const YTD_TAX_PAID: &str = "federal_tax_paid";
/// In `year_to_date`: IRA distributions already taken this year, which count toward the IRA
/// required distribution.
pub const YTD_IRA_DISTRIBUTIONS: &str = "ira_distributions_taken";
/// In `year_to_date`: distributions from 401(k), 403(b) and 457(b) plans already taken this year.
pub const YTD_PLAN_DISTRIBUTIONS: &str = "plan_distributions_taken";
/// In `year_to_date`: pre-tax 401(k) or 403(b) deferrals so far this year.
pub const YTD_PRE_TAX_DEFERRALS: &str = "pre_tax_deferrals";
/// In `year_to_date`: Roth 401(k) or 403(b) deferrals so far this year.
pub const YTD_ROTH_DEFERRALS: &str = "roth_deferrals";
/// In `year_to_date`: traditional IRA contributions so far this year, which are deducted.
pub const YTD_IRA_DEDUCTIBLE: &str = "traditional_ira_contributions";
/// In `year_to_date`: Roth IRA contributions so far this year.
pub const YTD_ROTH_IRA: &str = "roth_ira_contributions";
/// In `year_to_date`: HSA contributions so far this year.
pub const YTD_HSA: &str = "hsa_contributions";

/// `benefit_at_full_retirement_age`: the entered PIA, monthly, in today's money (us.md §12.1, §9 Q17).
pub const BENEFIT_AT_FRA: &str = "benefit_at_full_retirement_age";
/// `in_payment`: the monthly amount already being paid (us.md §12.1).
pub const IN_PAYMENT: &str = "in_payment";
/// `claim_month`: when the benefit is claimed, 62 to 70 (us.md §12.1, §12.3, §12.4).
pub const CLAIM_MONTH: &str = "claim_month";
/// `cola_rate`: a fixed yearly cost-of-living rise in place of the inflation path (us.md §12.5).
pub const COLA_RATE: &str = "cola_rate";

fn field(name: &'static str, label_key: &'static str, ty: FieldType, help_key: &'static str) -> FieldSpec {
    FieldSpec {
        name,
        label_key,
        ty,
        required: false,
        shown_when: None,
        help_key: Some(help_key),
        unit_key: None,
        advanced: false,
        regions: &[],
    }
}

/// [`field`], advanced (docs/07 §11.3, #428): a technical fact most people won't know offhand, which the form
/// creating a household leaves out and other forms fold away (#429's table, #432).
fn advanced(name: &'static str, label_key: &'static str, ty: FieldType, help_key: &'static str) -> FieldSpec {
    FieldSpec { advanced: true, ..field(name, label_key, ty, help_key) }
}

fn money() -> FieldType {
    FieldType::Money { min: Some(0.0), max: None }
}

fn prior_year_end_balance() -> FieldSpec {
    advanced(
        PRIOR_YEAR_END_BALANCE,
        "Balance on 31 December last year",
        money(),
        "The account's balance at the end of the year before the plan starts. The first year's required \
         minimum distribution is worked out from it. Leave it empty to use the balance you entered.",
    )
}

fn contribution_basis() -> FieldSpec {
    advanced(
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
        kind(
            TRAD_401K,
            Role::PreTaxPension,
            "Traditional 401(k) or 403(b)",
            vec![
                prior_year_end_balance(),
                advanced(
                    IS_403B,
                    "This is a 403(b) plan",
                    FieldType::Bool,
                    "Whether this account is a 403(b) plan rather than a 401(k). New Jersey taxes 403(b) \
                     deferrals when they are earned, and 401(k) deferrals only when they are paid out.",
                ),
            ],
        ),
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
                advanced(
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
                fields: vec![advanced(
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
                advanced(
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
            advanced(
                PRIOR_WAGES_OVER_THRESHOLD,
                "Last year's wages were over the Roth catch-up threshold",
                FieldType::Bool,
                "Whether your wages last year from the employer that runs your workplace plan were over the \
                 threshold above which catch-up contributions must go to a Roth account.",
            ),
            advanced(
                ACTIVE_PARTICIPANT,
                "Active participant in a workplace retirement plan",
                FieldType::Bool,
                "Whether you take part in a workplace retirement plan, such as a 401(k), 403(b), SEP or SIMPLE \
                 IRA, while you work. It decides whether a traditional IRA contribution's deduction is limited \
                 by income. A year with money paid into such a plan for you always counts, whatever you choose; \
                 a 457(b) doesn't count.",
            ),
            advanced(
                CAPITAL_LOSS_CARRYFORWARD,
                "Capital loss carried forward to the plan's first year",
                money(),
                "A net capital loss from earlier years that your last tax return carries forward, as a positive \
                amount. On a joint return, enter the couple's amount once, for either of you.",
            ),
            FieldSpec {
                name: YEAR_TO_DATE,
                label_key: "Already this year",
                ty: FieldType::Group { fields: year_to_date_fields(), optional: true },
                required: false,
                shown_when: None,
                help_key: Some(
                    "For a plan that starts part way through the tax year: what the year has already brought. With \
                     it for everyone in the household, the first year is taxed on the whole year's figures with \
                     these amounts counted first, instead of scaling the year's figures to the months the plan \
                     covers. Leave a field empty for nothing so far.",
                ),
                unit_key: None,
                advanced: true,
                regions: &[],
            },
            field(
                GOVERNMENT_PENSION,
                "Receives a government pension",
                FieldType::Bool,
                "Whether you receive a pension from a government employer, such as a federal, state or local \
                 government. Some states leave government pensions out of income. If you have both a government \
                 and a private pension, answer yes only if you accept that all of your defined benefit pension \
                 income is treated as government.",
            ),
            // Asked only of a household in North Carolina (docs/07 §5.6, #626).
            FieldSpec {
                regions: &[NORTH_CAROLINA],
                ..advanced(
                    BAILEY_VESTED,
                    "Vested in a North Carolina government pension by 12 August 1989",
                    FieldType::Bool,
                    "Whether you had five or more years of creditable service on 12 August 1989 in a defined \
                     benefit plan of North Carolina, one of its local governments, or the federal government, \
                     including the military. North Carolina then leaves that pension out of income. It applies only \
                     if you also say you receive a government pension. Plans of other states and the State's 401(k) \
                     and 457 plans are not covered here.",
                )
            },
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

/// What the tax year has already brought, before the plan starts (docs/07 §7.7, us.md §3.8, §5.3,
/// §11.8). Income is counted in the year's tax; contributions use up the year's limits.
fn year_to_date_fields() -> FieldSet {
    let signed = FieldType::Money { min: None, max: None };
    FieldSet {
        fields: vec![
            field(
                YTD_EARNINGS,
                "Wages so far this year",
                money(),
                "Wages and self-employment income so far this year, before any pre-tax contributions you list \
                 below.",
            ),
            field(YTD_INTEREST, "Interest so far this year", money(), "Taxable interest so far this year."),
            field(
                YTD_DIVIDENDS,
                "Dividends so far this year",
                money(),
                "Dividends so far this year, all taxed as qualified dividends.",
            ),
            field(
                YTD_GAINS,
                "Capital gains so far this year",
                signed,
                "Net gains from selling investments so far this year. A net loss is a negative amount.",
            ),
            field(
                YTD_RENTAL,
                "Net rental income so far this year",
                money(),
                "Rent received less expenses so far this year.",
            ),
            field(
                YTD_PENSIONS,
                "Pensions and withdrawals so far this year",
                money(),
                "The taxable part of pensions, annuities and withdrawals from retirement accounts so far this \
                 year, required distributions included.",
            ),
            field(
                YTD_SOCIAL_SECURITY,
                "Social Security received so far this year",
                money(),
                "The benefits you received so far this year, before any is counted as taxable.",
            ),
            field(
                YTD_OTHER,
                "Other taxable income so far this year",
                money(),
                "Any other income that is taxed as ordinary income.",
            ),
            field(
                YTD_TAX_PAID,
                "Federal income tax paid so far this year",
                money(),
                "Federal income tax withheld or paid in estimated payments so far this year. It is taken off \
                 the year's tax.",
            ),
            field(
                YTD_IRA_DISTRIBUTIONS,
                "IRA distributions taken so far this year",
                money(),
                "What you have already taken from your traditional, SEP and SIMPLE IRAs this year. It \
                reduces the year's required \
                distribution from them; list the taxable part again under pensions and withdrawals.",
            ),
            field(
                YTD_PLAN_DISTRIBUTIONS,
                "401(k), 403(b) and 457(b) distributions taken so far",
                money(),
                "What you have already taken from your workplace plans this year. It reduces the year's \
                required distribution from them; list the taxable part again under pensions and withdrawals.",
            ),
            field(
                YTD_PRE_TAX_DEFERRALS,
                "Pre-tax 401(k) or 403(b) deferrals so far",
                money(),
                "What you have deferred this year to a traditional 401(k) or 403(b). It comes off taxable wages \
                 and uses up the year's deferral limit.",
            ),
            field(
                YTD_ROTH_DEFERRALS,
                "Roth 401(k) or 403(b) deferrals so far",
                money(),
                "What you have deferred this year to a Roth 401(k) or 403(b). It uses up the year's deferral \
                 limit but not taxable wages.",
            ),
            field(
                YTD_IRA_DEDUCTIBLE,
                "Traditional IRA contributions so far",
                money(),
                "What you have paid into a traditional IRA this year and deduct. It uses up the year's IRA limit.",
            ),
            field(
                YTD_ROTH_IRA,
                "Roth IRA contributions so far",
                money(),
                "What you have paid into a Roth IRA this year. It uses up the year's IRA limit.",
            ),
            field(
                YTD_HSA,
                "HSA contributions so far",
                money(),
                "What you and your employer have paid into your HSA this year. It uses up the year's HSA limit.",
            ),
        ],
    }
}

/// A property's facts (us.md §13.2, §13.3): what the main-home exclusion and the loss rule need.
pub fn property_fields() -> Vec<FieldSpec> {
    vec![
        advanced(
            MAIN_HOME_TESTS_MET,
            "Owners lived in it as their main home for 2 of the last 5 years",
            FieldType::Bool,
            "For a main home: whether the owners owned it and lived in it as their main home for at least 2 of \
             the 5 years before the sale. Leave it empty for yes. With no, none of the gain is left out of \
             income.",
        ),
        advanced(
            INVESTMENT_OR_RENTAL,
            "Held for investment or rent",
            FieldType::Bool,
            "For a property that is not your main home: whether it is held for investment or rent. A loss on \
             selling it then counts against your other gains; a loss on a second home you use yourself does not.",
        ),
    ]
}

/// The scenario's decisions (us.md §2.1): the filing status. Married filing jointly needs two
/// people; two unmarried people each file single.
pub fn scenario_fields() -> FieldSet {
    FieldSet {
        fields: vec![
            FieldSpec {
                required: true,
                ..field(
                    FILING_STATUS,
                    "Filing status",
                    FieldType::Choice(vec![
                        ChoiceSpec { code: SINGLE, label_key: "Single" },
                        ChoiceSpec { code: MARRIED_FILING_JOINTLY, label_key: "Married filing jointly" },
                    ]),
                    "How the household files its federal tax return. After a spouse dies, the survivor files single \
                 from the next tax year. The other filing statuses, head of household and married filing \
                 separately, are not modelled yet.",
                )
            },
            // Asked only of a household in a state the plan does not work out (docs/07 §5.6, #626).
            FieldSpec {
                regions: USER_RATE_STATES,
                ..advanced(
                    STATE_INCOME_TAX_RATE,
                    "State income tax rate",
                    FieldType::Rate { min: Some(0.0), max: Some(1.0) },
                    "For a state the plan does not work out (Ohio and any state not listed): the flat rate to charge \
                     on your federal adjusted gross income less the taxable part of Social Security. It is your \
                     estimate, not the state's law. Leave it empty for no state tax. One rate is used for every such \
                     state in the plan.",
                )
            },
        ],
    }
}

/// The pack's names for its account roles, which the interface groups accounts under (docs/07 §6.1, #595). Each
/// is true of every US kind with the role: the traditional 401(k) and 403(b), governmental 457(b), traditional,
/// SEP and SIMPLE IRAs are all taxed when withdrawn; the Roth 401(k) and Roth IRA are the Roth accounts; the HSA is
/// the only health kind.
pub const ROLE_NAMES: &[(Role, &str)] = &[
    (Role::PreTaxPension, "Tax-deferred retirement accounts"),
    (Role::TaxFreeWrapper, "Roth accounts"),
    (Role::Taxable, "Taxable investments"),
    (Role::Cash, "Cash"),
    (Role::HealthWrapper, "Health savings accounts"),
    (Role::Other, "Other accounts"),
];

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
/// AK, FL, NV, SD, TN, TX and WY. Washington taxes capital gains (§17.3.1, `state::Treatment`); New
/// Hampshire is `other` (§9 Q54).
pub const NO_INCOME_TAX_STATES: &[&str] = &["ak", "fl", "nv", "sd", "tn", "tx", "wy"];

/// New Jersey's code, for the age-62 milestone (us.md §17.13, §9 Q51(c)).
pub const NEW_JERSEY: &str = "nj";
