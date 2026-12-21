//! The US pack's compiled rules for one plan (docs/07 §6.1). Every hook is a pure function of its
//! arguments (R3); pack state changes only through [`UsEffects`].
//!
//! **What it does.** Filing status, and the survivor's change to single (us.md §2); federal income
//! tax (§3, [`crate::federal`]); the account rules (#81): access and the §72(t) additional tax
//! (§4.3, §4.4), withdrawals' characters (§4.1), required minimum distributions (§5.1–§5.3), Roth
//! conversions (§5.4), what happens to each account at a death (§6), contributions within their
//! limits with pre-tax relief and the employer's share (§11, [`crate::contributions`]), the
//! `PackMaximum` amount (§11.8), the targets a drawdown phase or conversion may fill (§15.1), a
//! brokerage account's dividends (§4.1), and Social Security and its taxable part (§12,
//! [`crate::social_security`]).
//! **Losses, the main home and a part year (#109).** A net capital loss is carried forward in pack
//! state (§13.1); a main home's sale gets the §121 exclusion (§13.2); a plan that starts part way
//! through a year can be given what the year has already brought (§3.8 "Stub period").
//! **State tax (#83).** Each state of the verified set is its own line, worked in [`crate::state`]
//! (us.md §17).
//! **What it does not do, and says so** (rule 15): each simplification of the account rules, of
//! Social Security and of the state rules that bears on the plan has its own warning (us.md §10).
//! Each run warning is raised once, through `entitlement_streams`.
//!
//! **The #66 approach.** §72(t) charges its 10% on the part of an early withdrawal that is income,
//! not on the gross, and for a Roth account that part depends on how much basis is left (us.md
//! §8 U1). So a Roth account stays `Access::Open`, and `characterise` gives the early, taxable part
//! its own character, [`EARLY_DISTRIBUTION`]: ordinary income on which `tax` also charges the
//! additional tax. The basis part is `TaxFree`, and the basis used is an effect, so a second
//! withdrawal sees what the first left. A traditional account has no basis in the model (§4.1,
//! §10), so the whole withdrawal is income and `Access::Penalised { rate: 0.10 }` on the gross is
//! exact (§4.3).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::{EmployerRule, Role, StepUp};
use retirecraft_core::model::policy::AnnuityEvent;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackData,
    PackEffects, PackState, PeriodCtx, PeriodEnd, PersonId, PropertyId, PropertySale, PropertyUse, Rules, StateLine,
    Succession, SurvivorChanges, TargetId, TargetScope, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};
use serde_json::json;

use crate::accounts;
use crate::federal::{self, ReturnFigures, ReturnIncome};
use crate::figures::{BRACKETS_JOINT, BRACKETS_SINGLE, HOME_EXCLUSION_JOINT, HOME_EXCLUSION_SINGLE, YearFigures};
use crate::kinds::{
    self, ANNUITY_SOURCES, GOV_457B, HSA, IRA_RMD_KINDS, PENALISED_KINDS, PLAN_KINDS, RMD_KINDS, ROTH_401K, ROTH_IRA,
    ROTH_KINDS, SEP_IRA, SIMPLE_IRA, TRAD_401K, TRAD_IRA,
};
use crate::milestones;
use crate::schema::issue;
use crate::social_security::SocialSecurity;
use crate::state;

/// The character of the part of an early withdrawal that is income and bears the §72(t)
/// additional tax (us.md §4.3, §4.4, §8 U1; #66).
pub const EARLY_DISTRIBUTION: &str = "us.early_distribution";

/// Raised once a run if the plan names a region whose tax the pack does not compute. `prepare`
/// refuses a region the pack does not list, and every listed one is computed, so a run that gets
/// this far never raises it; it stays so that such a region could never pass in silence (rule 15).
pub const STATE_TAX_NOT_COMPUTED: &str = "us.state_tax_not_computed";
/// Raised once a run for a plan in Georgia that runs past 2026: whether the 2027 rate and standard
/// deduction steps are made turns on the 1 December 2026 determination, not read, so 2026's carry on
/// (us.md §17.10, decided §9 Q44).
pub const GA_2027_STEP_UNDETERMINED: &str = "us.ga_2027_step_undetermined";
/// Raised once a run for a plan in North Carolina that runs past 2026: the rate from 2027 is not
/// settled, so 2026's 3.99% carries on (us.md §17.11, decided §9 Q45).
pub const NC_RATE_AFTER_2026_UNSETTLED: &str = "us.nc_rate_after_2026_unsettled";
/// Raised once a run for a plan in New Jersey with a pre-tax retirement account: New Jersey taxed
/// some contributions when they were made, but the pack taxes withdrawals at the federal amounts
/// (us.md §17.13, decided §9 Q50(b)).
pub const NJ_BASIS_NOT_TRACKED: &str = "us.nj_basis_not_tracked";
/// Raised for a period in which New Jersey's other retirement income exclusion is a share of total
/// income above $100,000, as the Division's Worksheet D has it; the statute was not read (us.md
/// §17.13, decided §9 Q49).
pub const NJ_EXCLUSION_STATUTE_UNREAD: &str = "us.nj_exclusion_statute_unread";
/// Raised for a period in which a Roth conversion of someone 62 or over is left out of New Jersey
/// income by the pension exclusion, as the forms allow; no Division statement says so (us.md
/// §17.13, decided §9 Q50(a)).
pub const NJ_CONVERSION_EXCLUDED: &str = "us.nj_conversion_excluded";
/// Raised once a run when a state in the plan is taxed at the rate the user enters: Ohio until its
/// 2026 figures are published, and any state outside the verified set (us.md §17.8, §17.9, §9 Q32,
/// Q33). It names the states and the rate used.
pub const STATE_RATE_USER_ENTERED: &str = "us.state_rate_user_entered";
/// Raised once a run when a state taxed at the user's rate is in the plan and no rate is entered:
/// its state tax is nil (us.md §17.9, rule 15).
pub const STATE_RATE_NOT_ENTERED: &str = "us.state_rate_not_entered";
/// Raised once a run when anyone in the plan has pay: Social Security and Medicare tax on pay is not taken off
/// (us.md §10, #608; modelling it is #609).
pub const PAY_TAX_NOT_MODELLED: &str = "us.pay_tax_not_modelled";
/// Raised once a run for each figure the pack derived because the source has published none for the
/// year, when the plan is in the state it belongs to (us.md §17.4, §9 Q29): the figures show the
/// published value and the run uses the derived one. Data: the figure, the published value and its
/// year, the value used and whether later years are held.
pub const FIGURE_DERIVED: &str = "us.figure_derived";
/// Raised once a run when two or more states taxed at the user's rate are in the plan: the one
/// rate is used for all of them (us.md §17.9).
pub const STATE_RATE_SHARED: &str = "us.state_rate_shared_by_states";
/// Raised once a run when the plan starts after January and not everyone in the household has
/// year-to-date facts, so its first tax year is a stub whose bands, deductions, thresholds and
/// contribution limits are scaled by its share of the year (us.md §3.8 "Stub period", §11.8,
/// docs/07 §7.7). With year-to-date facts for everyone it is not raised. The first year's required
/// distribution is the full year's either way (§5.3, §9 Q12).
pub const STUB_YEAR_PRORATED: &str = "us.stub_year_prorated";
/// Raised once a run for each person with year-to-date facts in a plan that starts in January: the
/// first year is whole, so the facts are not used (us.md §3.8 "Stub period").
pub const YEAR_TO_DATE_IGNORED: &str = "us.year_to_date_ignored";
/// Raised for a person whose year-to-date contributions are over a limit, or whose deferrals are
/// over the base limit with no catch-up for their age (us.md §11.1, §11.4, §11.6).
pub const YEAR_TO_DATE_OVER_LIMIT: &str = "us.year_to_date_over_limit";
/// Raised for a person with a SIMPLE IRA or governmental 457(b) when year-to-date facts are used:
/// their contributions to date are not asked for, so those limits start the year unused (us.md §10).
pub const YEAR_TO_DATE_NOT_ASKED: &str = "us.year_to_date_contributions_not_asked";
/// Raised at a death in a joint household whose capital-loss carry-forward is more than nil: the
/// survivor keeps half and the other half is lost, a convention (us.md §13.1, §9 Q24, §10).
pub const CAPITAL_LOSS_CARRY_HALVED: &str = "us.capital_loss_carry_halved";
/// Raised at a death for each property the deceased owned a share of: the share's basis is not
/// reset to its value at death, so a later sale may overstate the gain (us.md §13.2, §9 Q25).
pub const PROPERTY_BASIS_NOT_STEPPED_UP: &str = "us.property_basis_not_stepped_up";
/// Raised once a run for each brokerage account with no dividend yield entered: its dividends are
/// taken as nil (us.md §4.1).
pub const DIVIDENDS_NOT_MODELLED: &str = "us.dividends_not_modelled";
/// Raised for each person born in 1959, whose RMD age is unsettled in law (us.md §5.1, §9 Q1).
pub const RMD_AGE_1959_UNSETTLED: &str = "us.rmd_age_1959_unsettled";
/// Raised when an early Roth withdrawal is treated as earnings because no basis was entered.
pub const ROTH_BASIS_UNKNOWN: &str = "us.roth_basis_unknown";
/// Raised when someone dies and no one is left to inherit (never, while the core calls `on_death`
/// only with a survivor).
pub const NO_SURVIVOR: &str = "us.no_survivor";
/// A property sold with no cost basis entered: its basis is taken as zero, which overstates the
/// gain (us.md §13.2, §9 Q25).
pub const NO_COST_BASIS: &str = "us.no_cost_basis";

/// Raised once a run for each account whose first-year required distribution is worked out from
/// the balance entered, because no 31 December balance was given (us.md §5.3).
pub const RMD_PRIOR_BALANCE_ESTIMATED: &str = "us.rmd_prior_balance_estimated";
/// Raised once a run for an owner whose spouse is more than 10 years younger: the Uniform Lifetime
/// Table is used, not the Joint and Last Survivor Table, which gives a smaller distribution
/// (us.md §5.2, §9 Q7).
pub const RMD_JOINT_TABLE_NOT_USED: &str = "us.rmd_joint_table_not_used";
/// Raised once a run when the plan has a Roth account: the five-year periods are assumed met
/// (us.md §4.1, §5.4, §10).
pub const ROTH_FIVE_YEARS_ASSUMED: &str = "us.roth_five_year_periods_assumed_met";
/// Raised for a Roth 401(k) withdrawal before 59½: its basis comes out first by the Roth IRA's
/// ordering rule; the pro-rata rule for a designated Roth account (§72(e)(8)) was not read
/// (us.md §4.4; the Orchestrator's note on #81).
pub const ROTH_401K_ORDERING_ASSUMED: &str = "us.roth_401k_ordering_assumed";
/// Raised once a run when the plan has an HSA: every withdrawal is assumed to pay qualified
/// medical expenses, so none is taxed (us.md §4.2, §9 Q9).
pub const HSA_WITHDRAWALS_ASSUMED_MEDICAL: &str = "us.hsa_withdrawals_assumed_medical";
/// Raised once a run when the plan has a SIMPLE IRA: the 25% rate in the first two years of
/// participation, and the bar on converting in them, are not applied (us.md §4.3, §5.4).
pub const SIMPLE_FIRST_TWO_YEARS_NOT_MODELLED: &str = "us.simple_ira_first_two_years_not_modelled";
/// Raised once a run for a SIMPLE IRA whose employer rule is above the statute's 3% match or 2%
/// non-elective contribution; the amount is credited as asked (us.md §11.3, §9 Q37(d)).
pub const SIMPLE_EMPLOYER_ABOVE_STATUTE: &str = "us.simple_employer_above_statute";
/// Raised at a death for each retirement account the survivor treats as their own while under
/// 59½: as a beneficiary they could withdraw without the 10% additional tax (us.md §6.3, §9 Q16).
pub const INHERITED_AS_OWN_UNDER_59_HALF: &str = "us.inherited_as_own_under_59_half";
/// Raised at the end of a year when the settled income would have allowed less IRA contribution
/// than was made at the start of it; the contribution is not unwound (us.md §11.4, §9 Q21).
pub const IRA_LIMIT_AFTER_WITHDRAWALS: &str = "us.ira_limit_after_withdrawals";
/// A `PackMaximum` account's maximum is estimated without some of the period's other planned
/// contributions that share its limit: their dates couldn't be resolved, or an event scales them
/// (us.md §11.8).
pub const PACK_MAXIMUM_ESTIMATED: &str = "us.pack_maximum_estimated";
/// A person said they are not an active participant, but the year has money into their 401(k),
/// 403(b), SEP or SIMPLE IRA, so they are one (us.md §11.4 [S42 §219(g)(5)]).
pub const ACTIVE_PARTICIPANT_OVERRIDDEN: &str = "us.active_participant_overridden";

/// The filing status (us.md §2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilingStatus {
    /// Single.
    Single,
    /// Married filing jointly.
    MarriedFilingJointly,
}

/// What the rules know about a person, fixed for the run.
#[derive(Clone, Debug)]
pub struct PersonFacts {
    /// The date of birth.
    pub birth: Date,
    /// The month they retire (`PersonPolicy::retirement`).
    pub retirement: YearMonth,
    /// The month access opens at 59½ (us.md §1.2, §9 Q5).
    pub age_59_half: Option<YearMonth>,
    /// The month they die. This mirrors the core's death rule (`sim::death_months`: the month they
    /// reach their life-expectancy age, alive in it), which the core doesn't expose; if that rule
    /// changes, this must change with it.
    pub death: Option<YearMonth>,
    /// Whether they receive a government pension: all their `DefinedBenefit` income counts as one
    /// for the states that subtract it (us.md §17.5, §17.11, §10).
    pub government_pension: bool,
    /// Whether they are vested in a Bailey plan: North Carolina leaves their government pension out
    /// of income (us.md §17.11, §9 Q46(a)).
    pub bailey_vested: bool,
}

impl PersonFacts {
    /// Whether the person counts as 65 for `tax_year` (us.md §1.2): they attain 65 before the year
    /// closes, the IRS counting an age as reached on the day before the birthday, so for 2026
    /// someone "born before January 2, 1962" [S26; S29 lines 42a–42b]. In the year they die, only
    /// if they were 65 at death (§2.2 [S26; S28 Schedule 1-A Part V example]).
    pub fn counts_as_65(&self, tax_year: i32) -> bool {
        let year = tax_year.saturating_sub(64);
        let by_year_end =
            self.birth.year < year || (self.birth.year == year && self.birth.month == 1 && self.birth.day == 1);
        let at_death = match self.death {
            Some(death) if death.year == tax_year => self.birth.month_reaching_age(65).is_some_and(|m| m <= death),
            _ => true,
        };
        by_year_end && at_death
    }
}

/// HDHP coverage for an HSA (us.md §11.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// Self-only.
    SelfOnly,
    /// Family.
    Family,
}

/// What the rules read about an account, fixed for the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountFacts {
    /// The owner.
    pub owner: PersonId,
    /// The kind.
    pub kind: KindId,
    /// The employer's rule, so the match can follow the member's accepted amount (#50) and a
    /// SEP's limit can be tested (us.md §11.3).
    pub employer: Option<EmployerRule>,
    /// A SIMPLE IRA with the higher deferral limit (us.md §11.5).
    pub higher_limit: bool,
    /// A traditional 401(k) account that is a 403(b) plan: its deferrals stay in New Jersey wages
    /// (us.md §17.13).
    pub is_403b: bool,
    /// An HSA's coverage (us.md §11.6).
    pub coverage: Option<Coverage>,
    /// Whether the HSA's owner has HDHP coverage (us.md §11.6).
    pub hdhp: bool,
    /// A brokerage account's dividend yield, a scenario assumption (us.md §4.1).
    pub dividend_yield: Option<f64>,
    /// Whether the scenario pays anything in: recurring, one-time, or from the employer.
    pub contributions: bool,
}

/// What the plan says that the rules read, beside the people and figures.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanFacts {
    /// Each account's facts.
    pub accounts: BTreeMap<AccountId, AccountFacts>,
    /// People whose wages last year were over the Roth catch-up threshold, for the plan's first
    /// tax year (us.md §11.1).
    pub prior_wages_over: BTreeSet<PersonId>,
    /// The plan's first tax year.
    pub first_tax_year: i32,
    /// The people who said whether they are active participants for the IRA deduction (us.md
    /// §11.4); anyone else is one in a year with money into a 401(k), 403(b), SEP or SIMPLE IRA.
    pub active_participant: BTreeMap<PersonId, bool>,
    /// The scenario's recurring contributions, in plan order, so `contribution_maximum` can see
    /// what the period's other requests will take (us.md §11.8).
    pub planned: Vec<Planned>,
    /// What the plan's Social Security pays (us.md §12).
    pub social_security: SocialSecurity,
    /// What each person's first tax year has already brought, when it is a stub and everyone gave
    /// year-to-date facts; `None` otherwise (us.md §3.8 "Stub period").
    pub year_to_date: Option<BTreeMap<PersonId, YearToDate>>,
    /// Each property's owners by share, for the warning at a death (us.md §13.2).
    pub properties: Vec<(PropertyId, Vec<(PersonId, f64)>)>,
}

/// What one person's first tax year has already brought, before the plan starts (docs/07 §7.7,
/// us.md §3.8, §5.3, §11.8): the `year_to_date` person fact, each missing field as nil.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct YearToDate {
    /// Wages, before pre-tax contributions.
    pub earnings: f64,
    /// Interest.
    pub interest: f64,
    /// Dividends.
    pub dividends: f64,
    /// Net capital gains; a loss is negative.
    pub gains: f64,
    /// Net rent.
    pub rental: f64,
    /// Taxable pensions, annuities and withdrawals.
    pub pensions: f64,
    /// Social Security received.
    pub benefits: f64,
    /// Other ordinary income.
    pub other: f64,
    /// Federal income tax already paid or withheld.
    pub tax_paid: f64,
    /// IRA distributions already taken, which count toward the IRA required distribution.
    pub ira_distributions: f64,
    /// Plan distributions already taken, which count toward the plan required distributions.
    pub plan_distributions: f64,
    /// Pre-tax 401(k) or 403(b) deferrals.
    pub pre_tax_deferrals: f64,
    /// Roth 401(k) or 403(b) deferrals.
    pub roth_deferrals: f64,
    /// Traditional IRA contributions, deducted.
    pub ira_deducted: f64,
    /// Roth IRA contributions.
    pub ira_roth: f64,
    /// HSA contributions.
    pub hsa: f64,
}

impl YearToDate {
    /// Adds the income to a return's (us.md §3.8 steps 1–3).
    pub(crate) fn add_to(&self, out: &mut ReturnIncome) {
        out.ordinary += self.earnings + self.interest + self.rental + self.pensions + self.other;
        out.interest_and_rent += self.interest + self.rental;
        out.dividends += self.dividends;
        out.gains += self.gains;
        out.benefits += self.benefits;
    }
}

/// A recurring contribution the scenario plans, as the pack reads it to estimate a period's
/// requests before the core makes them (us.md §11.8).
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    /// The account.
    pub account: AccountId,
    /// The first month, and the month after the last; or why the pack couldn't resolve them.
    pub window: Result<(YearMonth, YearMonth), &'static str>,
    /// How the member's amount is set.
    pub amount: PlannedAmount,
    /// Whether an event scales the account's contributions, which the pack can't follow.
    pub scaled: bool,
}

/// How a planned contribution's member amount is set (docs/07 §5.3).
#[derive(Clone, Debug, PartialEq)]
pub enum PlannedAmount {
    /// A yearly amount: for each tax year, in that year's money.
    Flat(BTreeMap<i32, f64>),
    /// A share of the owner's earnings, with its yearly rise from `from`.
    Percent {
        /// The share, as a fraction.
        percent: f64,
        /// Its yearly rise.
        step_up: Option<StepUp>,
        /// The month the rise counts from: the contribution's first month.
        from: YearMonth,
    },
    /// The pack's own maximum.
    Maximum,
}

/// What a plan has that the run's warnings speak of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunNotes {
    /// Anyone has pay in the run, so the tax on pay that is not taken off is said (#608).
    pub pays_wages: bool,
    /// The share of a year the first tax year covers, when it is a stub (us.md §3.8 "Stub period").
    pub stub_fraction: Option<f64>,
    /// The regions in the plan, at the start or after a move, whose tax is not computed
    /// ([`crate::state::Treatment::Unlisted`]).
    pub state_not_computed: Vec<String>,
    /// The states in the plan taxed at the user's rate (us.md §17.9).
    pub user_rate_states: Vec<String>,
    /// Every state in the plan, at the start and after each move (us.md §17.2).
    pub regions: Vec<String>,
    /// The rate the user entered for those states, if any (us.md §17.9).
    pub state_rate: Option<f64>,
    /// Brokerage accounts with no dividend yield entered (us.md §4.1).
    pub no_dividend_yield: Vec<AccountId>,
    /// Accounts whose first-year RMD base is the balance entered (us.md §5.3).
    pub rmd_estimated: Vec<AccountId>,
    /// Owners of RMD accounts with a spouse more than 10 years younger (us.md §5.2, §9 Q7).
    pub joint_table: Vec<PersonId>,
    /// SIMPLE IRAs whose employer rule is above the statute (us.md §11.3).
    pub simple_employer_above: Vec<AccountId>,
    /// A Roth account (us.md §10).
    pub roth: bool,
    /// An HSA (us.md §4.2).
    pub hsa: bool,
    /// A SIMPLE IRA (us.md §4.3).
    pub simple: bool,
    /// A stub first year has an RMD due, taken in full: distributions earlier in that year, before
    /// the plan starts, don't reduce it because no year-to-date facts say what they were (us.md
    /// §5.3, §9 Q12).
    pub stub_rmd_due: bool,
    /// People with some, but not all, of the household's year-to-date facts missing: the stub is
    /// prorated until everyone has them (us.md §3.8 "Stub period").
    pub year_to_date_missing: Vec<PersonId>,
    /// People with year-to-date facts in a plan that starts in January.
    pub year_to_date_ignored: Vec<PersonId>,
}

/// One person's contributions in one tax year (us.md §11), what each limit counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// §402(g) elective deferrals other than catch-ups: 401(k), 403(b) and SIMPLE (§11.1).
    pub deferrals: f64,
    /// §414(v) catch-ups in 401(k) and 403(b) plans (§11.1).
    pub catch_up: f64,
    /// Governmental 457(b) deferrals other than catch-ups (§11.1).
    pub deferrals_457: f64,
    /// Catch-ups in a governmental 457(b) (§11.1).
    pub catch_up_457: f64,
    /// SIMPLE IRA deferrals other than catch-ups; also counted in `deferrals` (§11.5).
    pub simple: f64,
    /// SIMPLE IRA catch-ups (§11.5).
    pub simple_catch_up: f64,
    /// §415(c) annual additions: deferrals other than catch-ups, and employer money, to 401(k),
    /// 403(b) and SEP accounts (§11.2).
    pub additions: f64,
    /// Employer money to a SEP (§11.3).
    pub sep: f64,
    /// IRA contributions, traditional and Roth together (§11.4).
    pub ira: f64,
    /// Of which to a Roth IRA.
    pub ira_roth: f64,
    /// Of which deducted, to a traditional IRA.
    pub ira_deducted: f64,
    /// HSA contributions within the limit under self-only coverage (§11.6).
    pub hsa_self: f64,
    /// HSA contributions within the limit under family coverage; one limit per household (§11.6).
    pub hsa_family: f64,
    /// HSA contributions within the additional amount at 55 (§11.6).
    pub hsa_catch_up: f64,
    /// What comes off income: pre-tax deferrals, the IRA deduction and the HSA deduction (§11.7).
    pub pre_tax: f64,
    /// Roth conversion income, which the Roth IRA phase-out leaves out (§11.4 [S43 §408A(c)(3)(B)(i)]).
    pub converted: f64,
    /// Money paid into the person's 401(k), 403(b), SEP or SIMPLE: an active participant (§11.4).
    pub plan_active: bool,
    /// Pre-tax elective deferrals, which come off wages: to a traditional 401(k) or 403(b), a 457(b)
    /// or a SIMPLE IRA (§11.7). Georgia's earned income is wages after them (§17.10).
    pub deferred_wages: f64,
    /// Of which to a traditional 401(k) or 403(b), the deferrals New Jersey leaves out of wages
    /// (§17.13 [S121 p. 8 line 15]).
    pub deferred_401k: f64,
    /// Withdrawals and conversions Pennsylvania taxes: from an account whose access is `Penalised`,
    /// or from an employer plan before the owner's retirement month (§17.6).
    pub pa_taxable: f64,
}

impl Ledger {
    /// The two added together.
    pub fn plus(&self, other: &Ledger) -> Ledger {
        Ledger {
            deferrals: self.deferrals + other.deferrals,
            catch_up: self.catch_up + other.catch_up,
            deferrals_457: self.deferrals_457 + other.deferrals_457,
            catch_up_457: self.catch_up_457 + other.catch_up_457,
            simple: self.simple + other.simple,
            simple_catch_up: self.simple_catch_up + other.simple_catch_up,
            additions: self.additions + other.additions,
            sep: self.sep + other.sep,
            ira: self.ira + other.ira,
            ira_roth: self.ira_roth + other.ira_roth,
            ira_deducted: self.ira_deducted + other.ira_deducted,
            hsa_self: self.hsa_self + other.hsa_self,
            hsa_family: self.hsa_family + other.hsa_family,
            hsa_catch_up: self.hsa_catch_up + other.hsa_catch_up,
            pre_tax: self.pre_tax + other.pre_tax,
            converted: self.converted + other.converted,
            plan_active: self.plan_active || other.plan_active,
            deferred_wages: self.deferred_wages + other.deferred_wages,
            deferred_401k: self.deferred_401k + other.deferred_401k,
            pa_taxable: self.pa_taxable + other.pa_taxable,
        }
    }

    /// Every elective deferral, catch-ups included: what the pay cap counts (§11.1).
    pub fn paid_from_pay(&self) -> f64 {
        self.deferrals + self.catch_up + self.deferrals_457 + self.catch_up_457 + self.simple_catch_up
    }
}

/// The pack's state through a run (docs/07 §6.1 "Pack state").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsState {
    /// The tax year from which the survivor files single (us.md §2.3), once someone has died.
    pub single_from: Option<i32>,
    /// Each Roth account's contribution basis left (us.md §4.4).
    pub roth_basis: BTreeMap<AccountId, f64>,
    /// Roth accounts whose basis was not entered.
    pub basis_unknown: BTreeSet<AccountId>,
    /// Each RMD account's balance on 31 December of the year before (us.md §5.2, §5.3).
    pub prior_year_end: BTreeMap<AccountId, f64>,
    /// Each person's contributions by tax year (us.md §11).
    pub ledger: BTreeMap<(PersonId, i32), Ledger>,
    /// Each person's earnings by tax year: the previous year's wages for the Roth catch-up test
    /// (us.md §11.1).
    pub wages: BTreeMap<(PersonId, i32), f64>,
    /// Each person's net capital loss carried forward (us.md §13.1). A joint return's is kept half
    /// for each of the two, so that a death takes half of it (§9 Q24).
    pub loss_carry: BTreeMap<PersonId, f64>,
    /// The tax year of each person's last main-home exclusion, for the two-year rule (us.md §13.2).
    pub exclusion_year: BTreeMap<PersonId, i32>,
}

/// The changes a hook makes to [`UsState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsEffects {
    /// File single from this tax year.
    pub single_from: Option<i32>,
    /// Roth basis used, by account.
    pub basis_used: Vec<(AccountId, f64)>,
    /// Roth basis added by a contribution or a conversion, by account.
    pub basis_added: Vec<(AccountId, f64)>,
    /// Contributions to add to a person's ledger for a tax year.
    pub ledger: Vec<(PersonId, i32, Ledger)>,
    /// Year-end balances, replacing the old.
    pub prior_year_end: Vec<(AccountId, f64)>,
    /// A person's earnings for a tax year, replacing the old.
    pub wages: Vec<(PersonId, i32, f64)>,
    /// A person's capital loss carried forward, replacing the old; nil clears it.
    pub loss_carry: Vec<(PersonId, f64)>,
    /// The tax year in which a person took a main-home exclusion.
    pub exclusion_year: Vec<(PersonId, i32)>,
    /// People who have died: their carry-forward and exclusion year are removed (us.md §13.1).
    pub drop: Vec<PersonId>,
}

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct UsRules {
    pub(crate) filing: FilingStatus,
    pub(crate) people: BTreeMap<PersonId, PersonFacts>,
    pub(crate) figures: BTreeMap<i32, YearFigures>,
    pub(crate) initial: UsState,
    pub(crate) facts: PlanFacts,
    state_rate: Option<f64>,
    run_warnings: Vec<Warning>,
    conversions: Vec<ConversionSpec>,
    annuity_sources: Vec<KindId>,
    targets: Vec<TargetSpec>,
}

/// What the year-to-date facts get wrong or leave out (rule 15; us.md §10, §11, §5.3).
fn year_to_date_warnings(
    ytd: &BTreeMap<PersonId, YearToDate>,
    people: &BTreeMap<PersonId, PersonFacts>,
    year: &YearFigures,
    facts: &PlanFacts,
) -> Vec<Warning> {
    let mut out = Vec::new();
    let (mut family_paid, mut family_limit, mut family_catch_up) = (0.0, 0.0, 0.0);
    for (id, y) in ytd {
        let Some(person) = people.get(id) else { continue };
        let catch_up = accounts::catch_up(person.birth.year, facts.first_tax_year);
        let over = |what: &str, amount: f64, limit: f64| {
            (amount > limit + 1e-9).then(|| {
                warning(
                    YEAR_TO_DATE_OVER_LIMIT,
                    Some(id.clone()),
                    json!({ "what": what, "paid": amount, "limit": limit }),
                )
            })
        };
        let base = year.get("elective_deferral_limit");
        let catch_up_limit = match catch_up {
            accounts::CatchUp::None => 0.0,
            accounts::CatchUp::From50 => year.get("catch_up_50"),
            accounts::CatchUp::From60To63 => year.get("catch_up_60_63"),
        };
        let deferred = y.pre_tax_deferrals.max(0.0) + y.roth_deferrals.max(0.0);
        out.extend(over("deferrals", deferred, base + catch_up_limit));
        let ira_catch_up = if catch_up == accounts::CatchUp::None { 0.0 } else { year.get("ira_catch_up") };
        out.extend(over("ira", y.ira_deducted.max(0.0) + y.ira_roth.max(0.0), year.get("ira_limit") + ira_catch_up));
        let family =
            facts.accounts.values().any(|a| a.owner == *id && a.kind == HSA && a.coverage == Some(Coverage::Family));
        let hsa_catch_up = if facts.first_tax_year.saturating_sub(person.birth.year) >= 55 {
            year.get("hsa_catch_up_55")
        } else {
            0.0
        };
        if family {
            // One family limit for the household (§11.6, §9 Q22): checked once, below.
            family_paid += y.hsa.max(0.0);
            family_limit = year.get("hsa_family");
            family_catch_up += hsa_catch_up;
        } else {
            out.extend(over("hsa", y.hsa.max(0.0), year.get("hsa_self_only") + hsa_catch_up));
        }
        let others: Vec<&str> = facts
            .accounts
            .values()
            .filter(|a| a.owner == *id && matches!(a.kind.as_str(), SIMPLE_IRA | GOV_457B))
            .map(|a| a.kind.as_str())
            .collect();
        if !others.is_empty() {
            out.push(warning(YEAR_TO_DATE_NOT_ASKED, Some(id.clone()), json!({ "kinds": others })));
        }
    }
    if family_paid > family_limit + family_catch_up + 1e-9 {
        out.push(warning(
            YEAR_TO_DATE_OVER_LIMIT,
            None,
            json!({ "what": "hsa_family", "paid": family_paid, "limit": family_limit + family_catch_up }),
        ));
    }
    out
}

pub(crate) fn warning(code: &'static str, person: Option<PersonId>, data: serde_json::Value) -> Warning {
    Warning { code, period: None, person, account: None, data }
}

/// A warning about one account in a period.
pub(crate) fn about(
    ctx: &PeriodCtx,
    code: &'static str,
    owner: &PersonId,
    account: &AccountId,
    data: serde_json::Value,
) -> Warning {
    Warning { code, period: Some(ctx.period), person: Some(owner.clone()), account: Some(account.clone()), data }
}

fn parts_for(owner: &PersonId, pairs: &[(Character, f64)]) -> IncomeParts {
    IncomeParts {
        parts: pairs.iter().filter(|(_, a)| *a != 0.0).map(|(c, a)| (owner.clone(), c.clone(), *a)).collect(),
        ..IncomeParts::default()
    }
}

/// The targets (us.md §15.1): one level of ordinary taxable income each, except `us.gains_zero_top`,
/// on total taxable income. Each is the household's under joint filing, a person's under single.
const TARGETS: [(&str, &str); 8] = [
    ("us.zero_taxable", "Income the standard deduction covers"),
    ("us.top_of_10", "Top of the 10% bracket"),
    ("us.top_of_12", "Top of the 12% bracket"),
    ("us.top_of_22", "Top of the 22% bracket"),
    ("us.top_of_24", "Top of the 24% bracket"),
    ("us.top_of_32", "Top of the 32% bracket"),
    ("us.top_of_35", "Top of the 35% bracket"),
    ("us.gains_zero_top", "Most taxable income with gains still taxed at 0%"),
];

/// The targets with `scope`: the household's under joint filing, a person's under single (us.md
/// §15.1). `Rules` calls it with the plan's filing status, and `Jurisdiction::targets`, with no
/// plan, with the per-person default (#106).
pub(crate) fn target_specs(scope: TargetScope) -> Vec<TargetSpec> {
    TARGETS.iter().map(|(id, label_key)| TargetSpec { id: (*id).to_owned(), scope, label_key }).collect()
}

/// The conversions the pack allows (us.md §5.4 "Model at 1.0"): traditional, SEP and SIMPLE IRAs
/// to a Roth IRA; a 401(k) or 403(b) to a Roth 401(k) or 403(b) in the plan, or to a Roth IRA; a
/// governmental 457(b) to a Roth IRA. The pack has no Roth 457(b) kind, so no in-plan pair for it.
/// `Rules` and `Jurisdiction::conversion_pairs` both call it (#106).
pub(crate) fn conversion_pairs() -> Vec<ConversionSpec> {
    let pair = |from: &str, to: &str, label_key| ConversionSpec { from: from.to_owned(), to: to.to_owned(), label_key };
    vec![
        pair(TRAD_IRA, ROTH_IRA, "Convert to a Roth IRA"),
        pair(SEP_IRA, ROTH_IRA, "Convert to a Roth IRA"),
        pair(SIMPLE_IRA, ROTH_IRA, "Convert to a Roth IRA"),
        pair(TRAD_401K, ROTH_401K, "Convert to Roth in the plan"),
        pair(TRAD_401K, ROTH_IRA, "Convert to a Roth IRA"),
        pair(GOV_457B, ROTH_IRA, "Convert to a Roth IRA"),
    ]
}

impl UsRules {
    /// The rules, from what `prepare` resolved. `notes` say what the plan has that the run's
    /// warnings speak of.
    pub fn new(
        filing: FilingStatus,
        people: BTreeMap<PersonId, PersonFacts>,
        figures: BTreeMap<i32, YearFigures>,
        initial: UsState,
        notes: RunNotes,
        facts: PlanFacts,
    ) -> Self {
        let mut run_warnings = Vec::new();
        let account_warning = |code, account: &AccountId, data| Warning {
            code,
            period: None,
            person: None,
            account: Some(account.clone()),
            data,
        };
        if !notes.state_not_computed.is_empty() {
            run_warnings.push(warning(
                STATE_TAX_NOT_COMPUTED,
                None,
                json!({ "not_computed": ["state_income_tax"], "states": notes.state_not_computed }),
            ));
        }
        // us.md §17.9: a state on the user's rate says so, and says when there is no rate (rule 15).
        if !notes.user_rate_states.is_empty() {
            run_warnings.push(warning(
                STATE_RATE_USER_ENTERED,
                None,
                json!({ "states": notes.user_rate_states, "rate": notes.state_rate }),
            ));
            if notes.state_rate.is_none() {
                run_warnings.push(warning(STATE_RATE_NOT_ENTERED, None, json!({ "states": notes.user_rate_states })));
            }
            if notes.user_rate_states.len() > 1 {
                run_warnings.push(warning(STATE_RATE_SHARED, None, json!({ "states": notes.user_rate_states })));
            }
        }
        if notes.pays_wages {
            run_warnings.push(warning(PAY_TAX_NOT_MODELLED, None, json!({ "not_computed": ["payroll_tax"] })));
        }
        for account in &notes.no_dividend_yield {
            run_warnings.push(account_warning(DIVIDENDS_NOT_MODELLED, account, json!({ "dividend_yield": 0.0 })));
        }
        if let (Some(ytd), Some(year)) = (&facts.year_to_date, figures.get(&facts.first_tax_year)) {
            run_warnings.extend(year_to_date_warnings(ytd, &people, year, &facts));
        }
        for person in &notes.year_to_date_ignored {
            run_warnings.push(warning(YEAR_TO_DATE_IGNORED, Some(person.clone()), serde_json::Value::Null));
        }
        // us.md §3.8 "Stub period": with year-to-date facts for everyone the first year is taxed on
        // the whole year's figures and nothing is prorated.
        if let Some(fraction) = notes.stub_fraction.filter(|_| facts.year_to_date.is_none()) {
            run_warnings.push(warning(
                STUB_YEAR_PRORATED,
                None,
                json!({
                    "prorated": [
                        "brackets", "standard_deduction", "senior_deduction", "gains_limits", "niit_threshold",
                        "contribution_limits", "ira_phaseouts", "social_security_base_amounts",
                    ],
                    "fraction": fraction,
                    "rmd_not_reduced_by_distributions_to_date": notes.stub_rmd_due,
                    "year_to_date_missing": notes.year_to_date_missing,
                }),
            ));
        }
        // us.md §17.10, §17.11, §17.13: what a plan in Georgia, North Carolina or New Jersey leaves
        // unsettled (§9 Q44, Q45, Q50(b)).
        let in_region = |code: &str| notes.regions.iter().any(|r| r == code);
        let past_2026 = figures.keys().any(|y| *y > 2026);
        if in_region(state::GEORGIA) && past_2026 {
            run_warnings.push(warning(GA_2027_STEP_UNDETERMINED, None, json!({ "carried_from": 2026 })));
        }
        if in_region(state::NORTH_CAROLINA) && past_2026 {
            run_warnings.push(warning(NC_RATE_AFTER_2026_UNSETTLED, None, json!({ "carried_from": 2026 })));
        }
        if in_region(kinds::NEW_JERSEY) && facts.accounts.values().any(|a| RMD_KINDS.contains(&a.kind.as_str())) {
            run_warnings.push(warning(NJ_BASIS_NOT_TRACKED, None, json!({ "not_tracked": ["nj_basis"] })));
        }
        // us.md §17.4, §9 Q29: a figure the run derived is said, for a plan in the state it is for.
        let mut said = BTreeSet::new();
        for year in figures.values() {
            for d in year.derived().iter().filter(|d| notes.regions.iter().any(|r| r == d.region)) {
                if said.insert(d.figure) {
                    run_warnings.push(warning(
                        FIGURE_DERIVED,
                        None,
                        json!({
                            "figure": d.figure, "published": d.published, "published_year": d.published_year,
                            "used": year.get(d.figure), "held": d.held,
                        }),
                    ));
                }
            }
        }
        for (id, p) in &people {
            if milestones::rmd_age_unsettled(p.birth) {
                run_warnings.push(warning(RMD_AGE_1959_UNSETTLED, Some(id.clone()), json!({ "age_used": 73 })));
            }
        }
        for account in &notes.rmd_estimated {
            run_warnings.push(account_warning(RMD_PRIOR_BALANCE_ESTIMATED, account, serde_json::Value::Null));
        }
        for owner in &notes.joint_table {
            run_warnings.push(warning(RMD_JOINT_TABLE_NOT_USED, Some(owner.clone()), json!({ "table": "uniform" })));
        }
        if notes.roth {
            run_warnings.push(warning(ROTH_FIVE_YEARS_ASSUMED, None, json!({ "not_modelled": ["five_year_periods"] })));
        }
        if notes.hsa {
            run_warnings.push(warning(HSA_WITHDRAWALS_ASSUMED_MEDICAL, None, serde_json::Value::Null));
        }
        if notes.simple {
            run_warnings.push(warning(
                SIMPLE_FIRST_TWO_YEARS_NOT_MODELLED,
                None,
                json!({ "not_modelled": ["rate_25_percent", "conversion_bar"] }),
            ));
        }
        for account in &notes.simple_employer_above {
            run_warnings.push(account_warning(
                SIMPLE_EMPLOYER_ABOVE_STATUTE,
                account,
                json!({ "match": 0.03, "non_elective": 0.02 }),
            ));
        }
        // us.md §11.8: a `PackMaximum` account's maximum takes off what the period's other planned
        // contributions of the owner, or of the household on a joint return, will take first; one
        // the pack can't follow is named.
        let joint = filing == FilingStatus::MarriedFilingJointly;
        for target in facts.planned.iter().filter(|p| p.amount == PlannedAmount::Maximum) {
            let mut unknown: Vec<(&AccountId, &str)> = facts
                .planned
                .iter()
                .filter(|p| shares_limit(&facts, joint, &target.account, &p.account))
                .filter_map(|p| match (p.window, p.scaled) {
                    (Err(why), _) => Some((&p.account, why)),
                    (_, true) => Some((&p.account, "scaled_by_event")),
                    _ => None,
                })
                .collect();
            unknown.dedup();
            if !unknown.is_empty() {
                let others: Vec<serde_json::Value> =
                    unknown.iter().map(|(a, why)| json!({ "account": a, "reason": why })).collect();
                run_warnings.push(account_warning(
                    PACK_MAXIMUM_ESTIMATED,
                    &target.account,
                    json!({ "others": others }),
                ));
            }
        }
        let scope = match filing {
            FilingStatus::MarriedFilingJointly => TargetScope::Household,
            FilingStatus::Single => TargetScope::Person,
        };
        Self {
            filing,
            people,
            figures,
            initial,
            facts,
            state_rate: notes.state_rate,
            run_warnings,
            conversions: conversion_pairs(),
            annuity_sources: ANNUITY_SOURCES.iter().map(|k| (*k).to_owned()).collect(),
            targets: target_specs(scope),
        }
    }

    /// The filing status for the period (us.md §2): the scenario's, until the tax year after a
    /// spouse's death, from which the survivor files single (§2.3, §9 Q6).
    pub fn filing_status(&self, ctx: &PeriodCtx) -> FilingStatus {
        let single_from = ctx.state.get::<UsState>().and_then(|s| s.single_from);
        match (self.filing, single_from) {
            (FilingStatus::MarriedFilingJointly, Some(year)) if ctx.tax_year >= year => FilingStatus::Single,
            (status, _) => status,
        }
    }

    /// Whether the period is the first tax year of a stub, taxed on the whole year's figures with
    /// the year-to-date facts counted first (us.md §3.8 "Stub period").
    pub(crate) fn full_year(&self, ctx: &PeriodCtx) -> bool {
        self.facts.year_to_date.is_some() && ctx.tax_year == self.facts.first_tax_year
    }

    /// The share of a year the period's figures and limits cover: 1 for a full year, and for a stub
    /// with year-to-date facts, whose figures are the whole year's; the period's `fraction` for a
    /// stub without them (us.md §3.8 "Stub period", docs/07 §7.7).
    pub(crate) fn share(&self, ctx: &PeriodCtx) -> f64 {
        if self.full_year(ctx) || !(ctx.fraction.is_finite() && ctx.fraction > 0.0) {
            1.0
        } else {
            ctx.fraction.min(1.0)
        }
    }

    /// The period's share of a year, as the core scales a flat amount (docs/07 §5.3): `fraction`
    /// whatever year-to-date facts say, since the amount is for the period's own months.
    pub(crate) fn period_fraction(ctx: &PeriodCtx) -> f64 {
        if ctx.fraction.is_finite() && ctx.fraction > 0.0 { ctx.fraction.min(1.0) } else { 1.0 }
    }

    /// What a person's first tax year has already brought, when it counts in the period.
    pub(crate) fn year_to_date(&self, ctx: &PeriodCtx, person: &PersonId) -> Option<&YearToDate> {
        if self.full_year(ctx) { self.facts.year_to_date.as_ref()?.get(person) } else { None }
    }

    /// The figures for a tax year of the plan, resolved in `prepare` (docs/07 §6.4).
    pub fn figures_for(&self, tax_year: i32) -> Option<&YearFigures> {
        self.figures.get(&tax_year)
    }

    /// Whether the owner is 59½ for the whole period (us.md §1.2, §4.3): one answer for the
    /// period, decided from its first month, so access opens from the first period that starts on
    /// or after the milestone and never before it (us.md §1.3).
    pub(crate) fn reached_59_half(&self, owner: &PersonId, ctx: &PeriodCtx) -> bool {
        self.people.get(owner).and_then(|p| p.age_59_half).is_some_and(|m| m <= ctx.start)
    }

    /// Whether the owner has left work for the whole period: it starts on or after the month after
    /// the retirement month (us.md §1.3, §4.3). The model has one retirement month per person, for
    /// every employer (§8 U5).
    fn separated(&self, owner: &PersonId, ctx: &PeriodCtx) -> bool {
        self.people.get(owner).is_some_and(|p| p.retirement.add_months(1) <= ctx.start)
    }

    /// Whether Pennsylvania taxes a withdrawal from `acct` in the period, for a plan in Pennsylvania
    /// (us.md §17.6): the account's access is `Penalised` [S74, citing PIT Bulletin 2008-01], or it
    /// is an employer plan and the owner has not retired, the retirement month standing for
    /// "retired from that employer" [S74 Gross Compensation] (§8 U5). A 403(b) shares the 401(k)'s
    /// kind (§4.1).
    fn pa_taxes(&self, ctx: &PeriodCtx, acct: &AccountView) -> bool {
        ctx.region == Some(state::PENNSYLVANIA)
            && (matches!(self.access(ctx, acct), Access::Penalised { .. })
                || ([TRAD_401K, GOV_457B].contains(&acct.kind.as_str()) && !self.separated(acct.owner, ctx)))
    }

    /// The effect that records a withdrawal Pennsylvania taxes ([`UsRules::pa_taxes`]).
    fn pa_taxable(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> PackEffects {
        if self.pa_taxes(ctx, acct) && gross > 0.0 {
            let ledger = Ledger { pa_taxable: gross, ..Ledger::default() };
            PackEffects::new(UsEffects {
                ledger: vec![(acct.owner.clone(), ctx.tax_year, ledger)],
                ..UsEffects::default()
            })
        } else {
            PackEffects::none()
        }
    }

    /// The Rule of 55 (us.md §4.3, [S12 §72(t)(2)(A)(v)]): the owner retired in or after the
    /// calendar year they turned 55, and the whole period is after retirement. A plan account
    /// only: it doesn't apply to an IRA [S12 §72(t)(3)(A)].
    fn rule_of_55(&self, owner: &PersonId, kind: &str, ctx: &PeriodCtx) -> bool {
        PLAN_KINDS.contains(&kind)
            && self.separated(owner, ctx)
            && self.people.get(owner).is_some_and(|p| p.retirement.year >= p.birth.year.saturating_add(55))
    }

    /// Whether a governmental 457(b) may pay in the period because of age (us.md §1.2, §4.3
    /// [S18 §457(d)(1)(A)(i)]): from the calendar year in which the owner attains 59½.
    fn plan_age_457(&self, owner: &PersonId, ctx: &PeriodCtx) -> bool {
        self.people
            .get(owner)
            .and_then(|p| p.birth.month_reaching_age(59))
            .is_some_and(|m| m.add_months(6).year <= ctx.start.year)
    }

    /// A Roth withdrawal (us.md §4.4): basis first, as `TaxFree`, then earnings. From 59½ the
    /// earnings are a qualified distribution, `TaxFree` too (the five-year period is assumed met,
    /// §10). Before it they are income: [`EARLY_DISTRIBUTION`], or `PensionTaxable` where the Rule
    /// of 55 lifts the additional tax from a Roth 401(k). The ordering rule is the Roth IRA's
    /// [S17 §408A(d)(4)(B)]; a Roth 401(k)'s pro-rata rule (§72(e)(8)) was not read (§4.4), so an
    /// early Roth 401(k) withdrawal raises [`ROTH_401K_ORDERING_ASSUMED`].
    fn characterise_roth(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let state = ctx.state.get::<UsState>();
        let left = state.and_then(|s| s.roth_basis.get(acct.id)).copied().unwrap_or(0.0).max(0.0);
        let from_basis = gross.clamp(0.0, left);
        let earnings = gross - from_basis;
        let qualified = self.reached_59_half(acct.owner, ctx);
        let earnings_character = if qualified {
            Character::TaxFree
        } else if self.rule_of_55(acct.owner, acct.kind, ctx) {
            Character::PensionTaxable
        } else {
            Character::Other(EARLY_DISTRIBUTION.to_owned())
        };
        let early = earnings > 0.0 && earnings_character != Character::TaxFree;
        let mut parts = parts_for(acct.owner, &[(Character::TaxFree, from_basis)]);
        if earnings > 0.0 {
            parts.parts.push((acct.owner.clone(), earnings_character, earnings));
        }
        if from_basis > 0.0 {
            parts.effects =
                PackEffects::new(UsEffects { basis_used: vec![(acct.id.clone(), from_basis)], ..UsEffects::default() });
        }
        if early && state.is_some_and(|s| s.basis_unknown.contains(acct.id)) {
            parts.warnings.push(about(ctx, ROTH_BASIS_UNKNOWN, acct.owner, acct.id, serde_json::Value::Null));
        }
        if !qualified && gross > 0.0 && acct.kind == ROTH_401K {
            parts.warnings.push(about(
                ctx,
                ROTH_401K_ORDERING_ASSUMED,
                acct.owner,
                acct.id,
                json!({ "basis_first": from_basis, "earnings": earnings }),
            ));
        }
        parts
    }

    /// The figures for a tax year: its own, resolved in `prepare`, or the nearest year resolved.
    pub(crate) fn year_figures(&self, tax_year: i32) -> Option<&YearFigures> {
        self.figures.range(..=tax_year).next_back().or_else(|| self.figures.iter().next()).map(|(_, f)| f)
    }

    /// The income of the people on one return, by what the computation needs (us.md §3.1, §3.8
    /// steps 1–2), and how many of them count as 65 (§1.2, §2.2). Only people alive in the period
    /// count for age: the deceased is alive through the period of death (§2.3). This is gross of
    /// contributions; [`UsRules::pre_tax`] says what comes off.
    pub(crate) fn return_income(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        members: &[&PersonId],
    ) -> ReturnIncome {
        let mut out = ReturnIncome::default();
        for member in members {
            let amounts = income.by_person.get(*member).into_iter().flatten();
            for (character, amount) in amounts {
                let amount = *amount;
                match character {
                    // Ordinary income (§3.1).
                    Character::Earnings
                    | Character::DefinedBenefit
                    | Character::Annuity
                    | Character::PensionTaxable => out.ordinary += amount,
                    // Ordinary income that is also net investment income (§3.1, §3.7).
                    Character::Interest | Character::Rental => {
                        out.ordinary += amount;
                        out.interest_and_rent += amount;
                    }
                    // Every dividend is qualified (§3.1, §9 Q11).
                    Character::Dividends => out.dividends += amount,
                    // Every gain is long-term (§3.1, §8 U4); gains and losses net on the return
                    // (§13.1).
                    Character::RealisedGain | Character::PropertyGain => out.gains += amount,
                    // The early part of a withdrawal: ordinary income that also bears the §72(t)
                    // additional tax (§4.3, §4.4; #66).
                    Character::Other(code) if code == EARLY_DISTRIBUTION => {
                        out.ordinary += amount;
                        out.early += amount;
                    }
                    // Any other pack character is other ordinary income (§3.1).
                    Character::Other(_) => out.ordinary += amount,
                    // Social Security: its taxable part by the provisional-income rule (§12.7).
                    Character::StatePension => out.benefits += amount,
                    // Not income (§3.1).
                    Character::PensionTaxFree | Character::TaxFree | Character::Windfall => {}
                }
            }
            let aged =
                ctx.alive.contains(*member) && self.people.get(*member).is_some_and(|p| p.counts_as_65(ctx.tax_year));
            out.aged += u32::from(aged);
            // The year's earlier income counts first (§3.8 "Stub period").
            if let Some(ytd) = self.year_to_date(ctx, member) {
                ytd.add_to(&mut out);
            }
            // A loss carried from earlier years is netted with the year's gains (§13.1).
            out.gains -= ctx.state.get::<UsState>().and_then(|s| s.loss_carry.get(*member)).copied().unwrap_or(0.0);
        }
        out
    }

    /// Whether `person` is an active participant for the IRA deduction in the period (us.md §11.4
    /// [S42 §219(g)(1), (g)(5)]), status being the year's: always in a year with `plan_money`, money
    /// into their 401(k), 403(b), SEP or SIMPLE IRA (a 457(b) doesn't count); otherwise only if
    /// they said yes and work in the period, before their retirement month. A "no" never overrides
    /// a year with plan money (`contribute` warns, [`ACTIVE_PARTICIPANT_OVERRIDDEN`]).
    pub(crate) fn is_active_participant(&self, ctx: &PeriodCtx, person: &PersonId, plan_money: bool) -> bool {
        plan_money
            || (self.facts.active_participant.get(person) == Some(&true)
                && self.people.get(person).is_some_and(|p| ctx.start < p.retirement))
    }

    /// The members' ledger for the period's tax year, as the state holds it.
    pub(crate) fn ledger(&self, ctx: &PeriodCtx, person: &PersonId) -> Ledger {
        ctx.state
            .get::<UsState>()
            .and_then(|s| s.ledger.get(&(person.clone(), ctx.tax_year)))
            .copied()
            .unwrap_or_default()
    }

    /// What the members' contributions take off their income this tax year (us.md §11.7).
    fn pre_tax(&self, ctx: &PeriodCtx, members: &[&PersonId]) -> f64 {
        members.iter().map(|m| self.ledger(ctx, m).pre_tax).sum()
    }

    /// The people on each return, and whose return it is (`None`: the household's joint return).
    fn returns<'a>(
        &self,
        ctx: &PeriodCtx,
        people: BTreeSet<&'a PersonId>,
    ) -> Vec<(Option<&'a PersonId>, Vec<&'a PersonId>)> {
        match self.filing_status(ctx) {
            FilingStatus::MarriedFilingJointly => vec![(None, people.into_iter().collect())],
            FilingStatus::Single => people.into_iter().map(|p| (Some(p), vec![p])).collect(),
        }
    }

    /// What a state's rules need of the return's people (us.md §17.2–§17.14): their income by kind,
    /// with the year's earlier amounts counted first (§3.8 "Stub period") and a loss brought in
    /// netted with the gains (§13.1); what their contributions take off; their ages and facts; and
    /// the part of their withdrawals Pennsylvania taxes (§17.6).
    fn state_input(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        region: &str,
        members: &[&PersonId],
    ) -> state::Input {
        let people = members
            .iter()
            .map(|member| {
                let facts = self.people.get(*member);
                let government = facts.is_some_and(|p| p.government_pension);
                let ledger = self.ledger(ctx, member);
                // us.md §17.6: an annuity, and a pension of the year to date, are taxed in
                // Pennsylvania while the person has not retired (an employer plan's payment before
                // the retirement month); the year to date also before 59½, when a withdrawal would
                // have been early. The withdrawals the plan makes say for themselves (`pa_taxable`).
                let at_work = !self.separated(member, ctx);
                let early_years = at_work || !self.reached_59_half(member, ctx);
                let mut out = state::Member {
                    over_59_half: self.reached_59_half(member, ctx),
                    birth: facts.map(|p| p.birth),
                    bailey_vested: facts.is_some_and(|p| p.bailey_vested),
                    deferred_wages: ledger.deferred_wages,
                    deferred_401k: ledger.deferred_401k,
                    pre_tax: ledger.pre_tax,
                    converted: ledger.converted,
                    ..state::Member::default()
                };
                let mut pension_taxable = 0.0;
                for (character, amount) in income.by_person.get(*member).into_iter().flatten() {
                    let amount = *amount;
                    match character {
                        Character::PensionTaxable => {
                            out.pension += amount;
                            pension_taxable += amount;
                        }
                        Character::Annuity => {
                            out.pension += amount;
                            if at_work {
                                out.pa_taxable += amount;
                            }
                        }
                        Character::DefinedBenefit if government => out.government += amount,
                        Character::DefinedBenefit => out.pension += amount,
                        Character::RealisedGain => out.realised_gain += amount,
                        Character::PropertyGain => out.property_gain += amount,
                        Character::Earnings => out.earnings += amount,
                        Character::Interest => out.interest += amount,
                        Character::Dividends => out.dividends += amount,
                        Character::Rental => out.rental += amount,
                        Character::Other(code) if code == EARLY_DISTRIBUTION => out.early += amount,
                        Character::Other(_) => out.other += amount,
                        Character::StatePension
                        | Character::PensionTaxFree
                        | Character::TaxFree
                        | Character::Windfall => {}
                    }
                }
                // What the period's withdrawals and conversions recorded, no more than they are.
                out.pa_taxable += ledger.pa_taxable.clamp(0.0, pension_taxable.max(0.0));
                if let Some(ytd) = self.year_to_date(ctx, member) {
                    out.pension += ytd.pensions;
                    out.realised_gain += ytd.gains;
                    out.earnings += ytd.earnings;
                    out.interest += ytd.interest;
                    out.dividends += ytd.dividends;
                    out.rental += ytd.rental;
                    out.other += ytd.other;
                    if early_years {
                        out.pa_taxable += ytd.pensions;
                    }
                }
                let carried = ctx.state.get::<UsState>().and_then(|s| s.loss_carry.get(*member)).copied();
                out.carried = carried.unwrap_or(0.0);
                out.realised_gain -= out.carried;
                out
            })
            .collect();
        state::Input {
            region: region.to_owned(),
            status: self.filing_status(ctx),
            tax_year: ctx.tax_year,
            aged: members
                .iter()
                .filter(|m| {
                    ctx.alive.contains(**m) && self.people.get(**m).is_some_and(|p| p.counts_as_65(ctx.tax_year))
                })
                .count()
                .try_into()
                .unwrap_or(0),
            members: people,
            share: self.share(ctx),
            rate: self.state_rate,
        }
    }

    /// The return's income net of contributions (us.md §11.7) and its figures.
    fn net_return(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        members: &[&PersonId],
    ) -> Option<(ReturnFigures, ReturnIncome, f64)> {
        let year = self.year_figures(ctx.tax_year)?;
        let fig = ReturnFigures::new(year, self.filing_status(ctx), self.share(ctx));
        let mut on_return = self.return_income(ctx, income, members);
        let pre_tax = self.pre_tax(ctx, members);
        on_return.ordinary -= pre_tax;
        Some((fig, on_return, pre_tax))
    }

    /// The person's other half on a joint return, if alive in the period.
    pub(crate) fn spouse<'a>(&self, ctx: &'a PeriodCtx, person: &PersonId) -> Option<&'a PersonId> {
        match self.filing_status(ctx) {
            FilingStatus::MarriedFilingJointly => ctx.alive.iter().find(|p| *p != person),
            FilingStatus::Single => None,
        }
    }

    /// The members of `person`'s return in the period.
    pub(crate) fn members<'a>(&self, ctx: &'a PeriodCtx, person: &'a PersonId) -> Vec<&'a PersonId> {
        let mut out = vec![person];
        out.extend(self.spouse(ctx, person));
        out
    }

    /// The return's modified AGI for the IRA limits (us.md §11.4 [S42 §219(g)(3)(A)]): AGI less
    /// deferrals and the HSA deduction, but not the IRA deduction itself. `extra` is ledger the
    /// state doesn't hold yet. For the Roth IRA, conversion income is left out
    /// [S43 §408A(c)(3)(B)(i)]. The adjustments go into the computation, not after it, so the
    /// taxable part of Social Security (§12.7), which isn't linear, is worked from the right *M*.
    pub(crate) fn ira_magi(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        members: &[&PersonId],
        extra: &BTreeMap<PersonId, Ledger>,
        roth: bool,
    ) -> f64 {
        let Some(year) = self.year_figures(ctx.tax_year) else { return 0.0 };
        let fig = ReturnFigures::new(year, self.filing_status(ctx), self.share(ctx));
        let off: f64 = members
            .iter()
            .map(|m| {
                let l = self.ledger(ctx, m).plus(&extra.get(*m).copied().unwrap_or_default());
                l.pre_tax - l.ira_deducted + if roth { l.converted } else { 0.0 }
            })
            .sum();
        federal::compute(&fig, &self.return_income(ctx, income, members), -off).agi
    }

    /// A property's owners with the share of anyone no longer alive given to those alive: equally
    /// among the owners still alive, or if none is, among the people alive (us.md §13.2).
    fn surviving_owners(&self, ctx: &PeriodCtx, owners: &[(PersonId, f64)]) -> Vec<(PersonId, f64)> {
        let dead: f64 = owners.iter().filter(|(p, _)| !ctx.alive.contains(p)).map(|(_, s)| s).sum();
        let mut out: Vec<(PersonId, f64)> = owners.iter().filter(|(p, _)| ctx.alive.contains(p)).cloned().collect();
        if dead <= 0.0 {
            return if out.is_empty() { owners.to_vec() } else { out };
        }
        if out.is_empty() {
            out = ctx.alive.iter().map(|p| (p.clone(), 0.0)).collect();
        }
        let each = dead / out.len().max(1) as f64;
        for (_, share) in &mut out {
            *share += each;
        }
        out
    }

    /// The §121 exclusion applied to a main home's gain, by owner (us.md §13.2 [S48 §121]): what
    /// is still taxed, and the exclusions to record. The ownership and use tests are the property's
    /// fact (the pack counts no months of residence). Each owner's exclusion is up to $250,000; a
    /// joint return gets $500,000 if neither spouse is barred by the two-year rule, and otherwise
    /// $250,000 for each spouse who is not barred; a surviving spouse who sells within 2 years of
    /// the death gets $500,000 if neither spouse was barred (§121(b)(2)–(4)). The two-year rule bars
    /// anyone who took an exclusion in the 2 years before, counted in whole tax years and
    /// against the taxpayer where the month is not known: someone who took one in 2026 is barred
    /// through 2028 (§9 Q25, the Orchestrator's ruling on #133). The 2 years after a death are
    /// counted the same way, so they end with the next tax year. An excluded gain is not income,
    /// so it is not net investment income either (§3.7).
    fn home_exclusion(&self, ctx: &PeriodCtx, gains: Vec<(PersonId, f64)>) -> (Vec<(PersonId, f64)>, PackEffects) {
        let state = ctx.state.get::<UsState>();
        let barred = |p: &PersonId| {
            state.and_then(|s| s.exclusion_year.get(p)).is_some_and(|y| ctx.tax_year.saturating_sub(*y) <= 2)
        };
        let owners: Vec<&PersonId> = gains.iter().map(|(p, _)| p).collect();
        let year = self.year_figures(ctx.tax_year);
        let exclusion = |name| year.map_or(0.0, |y| y.get(name));
        let (exclusion_single, exclusion_joint) = (exclusion(HOME_EXCLUSION_SINGLE), exclusion(HOME_EXCLUSION_JOINT));
        // The groups taxed together: each has the owners in it, the people who take the exclusion
        // (who record it), and its limit.
        let survivor = self.filing == FilingStatus::MarriedFilingJointly
            && state.and_then(|s| s.single_from).is_some_and(|from| ctx.tax_year <= from);
        let groups: Vec<(Vec<&PersonId>, Vec<&PersonId>, f64)> = match (self.filing_status(ctx), survivor) {
            (FilingStatus::MarriedFilingJointly, _) => {
                let spouses: Vec<&PersonId> = ctx.alive.iter().collect();
                let limit = if spouses.iter().all(|p| !barred(p)) {
                    exclusion_joint
                } else {
                    exclusion_single * spouses.iter().filter(|p| !barred(p)).count() as f64
                };
                vec![(owners.clone(), spouses, limit)]
            }
            (FilingStatus::Single, true) => {
                let couple: Vec<&PersonId> = self.people.keys().collect();
                let limit = if couple.iter().all(|p| !barred(p)) {
                    exclusion_joint
                } else if ctx.alive.iter().all(|p| !barred(p)) {
                    exclusion_single
                } else {
                    0.0
                };
                vec![(owners.clone(), ctx.alive.iter().collect(), limit)]
            }
            (FilingStatus::Single, false) => {
                owners.iter().map(|p| (vec![*p], vec![*p], if barred(p) { 0.0 } else { exclusion_single })).collect()
            }
        };
        let mut taxed = gains.clone();
        let mut took: Vec<(PersonId, i32)> = Vec::new();
        for (in_group, claimants, limit) in groups {
            let total: f64 = gains.iter().filter(|(p, _)| in_group.contains(&p)).map(|(_, g)| g).sum();
            let excluded = total.min(limit);
            if excluded <= 0.0 {
                continue;
            }
            for ((person, own), slot) in gains.iter().zip(taxed.iter_mut()) {
                if in_group.contains(&person) {
                    slot.1 = own - excluded * own / total;
                }
            }
            // Someone already barred took no exclusion now (§13.2).
            took.extend(claimants.into_iter().filter(|p| !barred(p)).map(|p| (p.clone(), ctx.tax_year)));
        }
        let effects = if took.is_empty() {
            PackEffects::none()
        } else {
            PackEffects::new(UsEffects { exclusion_year: took, ..UsEffects::default() })
        };
        (taxed, effects)
    }

    /// The required minimum distributions for the period (us.md §5.1–§5.3): for each owner alive
    /// in it and each RMD account, from the first distribution calendar year, the balance on the
    /// previous 31 December over the Uniform Lifetime divisor. A plan account starts from the later
    /// of the applicable-age year and the year of the owner's retirement (§9 Q13). An owner's IRAs
    /// are added together and taken pro rata to their balances (§5.2). The full year's amount, also
    /// in a stub first period (§9 Q12).
    fn rmds(&self, ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        let state = ctx.state.get::<UsState>();
        let mut out = Vec::new();
        let mut ira_total: BTreeMap<&PersonId, f64> = BTreeMap::new();
        let mut plan_amounts: Vec<(&PersonId, AccountId, f64)> = Vec::new();
        // What each owner took earlier in a stub first year, which the year's requirement is net
        // of (us.md §5.3, §9 Q12).
        let taken_by = |pick: fn(&YearToDate) -> f64| -> BTreeMap<&PersonId, f64> {
            accts.iter().filter_map(|a| Some((a.owner, pick(self.year_to_date(ctx, a.owner)?).max(0.0)))).collect()
        };
        // Each kind's distributions satisfy only its own requirement (§5.2).
        let mut taken_ira = taken_by(|y| y.ira_distributions);
        let mut taken_plan = taken_by(|y| y.plan_distributions);
        for a in accts.iter().filter(|a| RMD_KINDS.contains(&a.kind.as_str()) && ctx.alive.contains(a.owner)) {
            let Some(person) = self.people.get(a.owner) else { continue };
            let Some(mut first) = milestones::rmd_first_year(person.birth) else { continue };
            let plan = !IRA_RMD_KINDS.contains(&a.kind.as_str());
            if plan {
                first = first.max(person.retirement.year);
            }
            if ctx.tax_year < first {
                continue;
            }
            let prior = state.and_then(|s| s.prior_year_end.get(a.id)).copied().unwrap_or(a.balance);
            let amount = accounts::required_minimum(prior, ctx.tax_year - person.birth.year);
            if plan {
                plan_amounts.push((a.owner, a.id.clone(), amount.min(a.balance.max(0.0))));
            } else {
                *ira_total.entry(a.owner).or_insert(0.0) += amount;
            }
        }
        for (owner, total) in ira_total {
            let iras: Vec<&AccountView> = accts
                .iter()
                .filter(|a| a.owner == owner && IRA_RMD_KINDS.contains(&a.kind.as_str()) && a.balance > 0.0)
                .collect();
            let held: f64 = iras.iter().map(|a| a.balance).sum();
            if held <= 0.0 {
                continue;
            }
            let used = taken_ira.get_mut(owner).map_or(0.0, |t| {
                let used = t.min(total);
                *t -= used;
                used
            });
            let total = (total - used).min(held);
            out.extend(iras.iter().map(|a| (a.id.clone(), total * a.balance / held)));
        }
        for (owner, id, amount) in plan_amounts {
            let used = taken_plan.get_mut(owner).map_or(0.0, |t| {
                let used = t.min(amount);
                *t -= used;
                used
            });
            out.push((id, amount - used));
        }
        out.retain(|(_, amount)| *amount > 0.0);
        out
    }

    /// The level a target stands for, and whether it is measured on total taxable income
    /// (us.md §15.1).
    fn target_level(&self, ctx: &PeriodCtx, target: &str) -> Option<(f64, bool)> {
        let year = self.year_figures(ctx.tax_year)?;
        let share = self.share(ctx);
        let brackets = match self.filing_status(ctx) {
            FilingStatus::MarriedFilingJointly => year.brackets(BRACKETS_JOINT),
            FilingStatus::Single => year.brackets(BRACKETS_SINGLE),
        };
        // The top of the band at `rate` is where the next band starts (§3.2).
        let top_of = |rate: f64| {
            let i = brackets.iter().position(|(_, r)| (r - rate).abs() < 1e-9)?;
            brackets.get(i + 1).map(|(over, _)| over * share)
        };
        match target {
            "us.zero_taxable" => Some((0.0, false)),
            "us.top_of_10" => top_of(0.10).map(|l| (l, false)),
            "us.top_of_12" => top_of(0.12).map(|l| (l, false)),
            "us.top_of_22" => top_of(0.22).map(|l| (l, false)),
            "us.top_of_24" => top_of(0.24).map(|l| (l, false)),
            "us.top_of_32" => top_of(0.32).map(|l| (l, false)),
            "us.top_of_35" => top_of(0.35).map(|l| (l, false)),
            "us.gains_zero_top" => {
                let fig = ReturnFigures::new(year, self.filing_status(ctx), self.share(ctx));
                Some((fig.zero_top, true))
            }
            _ => None,
        }
    }

    /// The IRA checks at the end of a year (us.md §11.4, §9 Q21): what the settled income would
    /// have allowed against what was paid in at the start of it.
    fn ira_after_withdrawals(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> Vec<Warning> {
        let mut out = Vec::new();
        let none = BTreeMap::new();
        for person in ctx.alive {
            let l = self.ledger(ctx, person);
            if l.ira_deducted <= 0.0 && l.ira_roth <= 0.0 {
                continue;
            }
            let members = self.members(ctx, person);
            // The same test of who is an active participant as `contribute` used (§11.4).
            let spouse_active = self
                .spouse(ctx, person)
                .is_some_and(|s| self.is_active_participant(ctx, s, self.ledger(ctx, s).plan_active));
            let active = self.is_active_participant(ctx, person, l.plan_active);
            let Some(limit) = self.ira_limit(ctx, person) else { continue };
            let floor = self.phase_out_floor(ctx);
            if l.ira_deducted > 0.0
                && let Some(range) = self.deduction_range(ctx, active, spouse_active)
            {
                let magi = self.ira_magi(ctx, income, &members, &none, false);
                let allowed = accounts::phased(limit, magi, range.0, range.1, floor);
                if l.ira_deducted > allowed + 0.005 {
                    out.push(Warning {
                        code: IRA_LIMIT_AFTER_WITHDRAWALS,
                        period: Some(ctx.period),
                        person: Some(person.clone()),
                        account: None,
                        data: json!({ "ira": "traditional", "contributed": l.ira_deducted, "allowed": allowed }),
                    });
                }
            }
            if l.ira_roth > 0.0 {
                let range = self.roth_range(ctx);
                let magi = self.ira_magi(ctx, income, &members, &none, true);
                let allowed = accounts::phased(limit, magi, range.0, range.1, floor);
                if l.ira_roth > allowed + 0.005 {
                    out.push(Warning {
                        code: IRA_LIMIT_AFTER_WITHDRAWALS,
                        period: Some(ctx.period),
                        person: Some(person.clone()),
                        account: None,
                        data: json!({ "ira": "roth", "contributed": l.ira_roth, "allowed": allowed }),
                    });
                }
            }
        }
        out
    }
}

/// The label of the ordinary income taxed at `rate` (us.md §3.2): one for each of the seven
/// statutory rates, and one for any other a user's figures give.
fn ordinary_label(rate: f64) -> &'static str {
    const LABELS: [(f64, &str); 7] = [
        (0.10, "Federal tax on ordinary income at 10%"),
        (0.12, "Federal tax on ordinary income at 12%"),
        (0.22, "Federal tax on ordinary income at 22%"),
        (0.24, "Federal tax on ordinary income at 24%"),
        (0.32, "Federal tax on ordinary income at 32%"),
        (0.35, "Federal tax on ordinary income at 35%"),
        (0.37, "Federal tax on ordinary income at 37%"),
    ];
    LABELS
        .iter()
        .find(|(r, _)| (r - rate).abs() < 1e-9)
        .map_or("Federal tax on ordinary income at a rate from your figures", |(_, label)| label)
}

/// The tax lines of one return, for the tax-year inspector (docs/07 §6.2): first the amounts the
/// tax is worked from, which carry no tax; then the ordinary income by bracket (us.md §3.2), the
/// gains and qualified dividends by band (§3.5), the NIIT (§3.7) and the additional tax on early
/// distributions (§4.3). The lines' tax adds up to the return's.
fn push_lines(
    lines: &mut Vec<TaxLine>,
    whose: Option<&PersonId>,
    fig: &ReturnFigures,
    income: &ReturnIncome,
    computed: &federal::Computed,
    pre_tax: f64,
) {
    let mut line = |label_key: &'static str, base: f64, amount: f64| {
        lines.push(TaxLine { label_key, person: whose.cloned(), base, amount });
    };
    if pre_tax > 0.0 {
        line("Pre-tax contributions taken off income", pre_tax, 0.0);
    }
    if income.benefits > 0.0 {
        line("Taxable part of Social Security benefits", computed.taxable_benefits, 0.0);
    }
    line("Federal adjusted gross income", computed.agi, 0.0);
    line("Federal standard deduction", computed.standard, 0.0);
    if income.aged > 0 && fig.senior > 0.0 {
        line("Federal deduction for seniors", computed.senior, 0.0);
    }
    line("Federal taxable income", computed.taxable, 0.0);
    for (rate, base, amount) in fig.bracket_parts(computed.ordinary_taxed) {
        line(ordinary_label(rate), base, amount);
    }
    if computed.zero > 0.0 {
        line("Federal tax on gains and qualified dividends at 0%", computed.zero, 0.0);
    }
    if computed.fifteen > 0.0 {
        let amount = federal::GAINS_RATE_MIDDLE * computed.fifteen;
        line("Federal tax on gains and qualified dividends at 15%", computed.fifteen, amount);
    }
    if computed.twenty > 0.0 {
        line(
            "Federal tax on gains and qualified dividends at 20%",
            computed.twenty,
            federal::GAINS_RATE_TOP * computed.twenty,
        );
    }
    if computed.niit > 0.0 {
        line("Net investment income tax", computed.niit_base, computed.niit);
    }
    if computed.additional > 0.0 {
        line("Additional tax on early distributions", income.early, computed.additional);
    }
}

/// `pack` with only the fields the kind `to` declares: a retitled account keeps the facts its new
/// kind knows (us.md §6.2), so the plan still reads after a death.
fn facts_for(to: &str, pack: &PackData) -> PackData {
    let specs = kinds::kind_specs();
    let known: Vec<&str> =
        specs.iter().find(|k| k.id == to).map(|k| k.fields.fields.iter().map(|f| f.name).collect()).unwrap_or_default();
    match pack.0.as_object() {
        Some(map) => PackData(serde_json::Value::Object(
            map.iter().filter(|(k, _)| known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect(),
        )),
        None => PackData::default(),
    }
}

impl Rules for UsRules {
    fn initial_state(&self) -> PackState {
        PackState::new(self.initial.clone())
    }

    fn apply(&self, state: &mut PackState, effects: &PackEffects) {
        let (Some(state), Some(effects)) = (state.get_mut::<UsState>(), effects.get::<UsEffects>()) else { return };
        if let Some(year) = effects.single_from {
            state.single_from = Some(state.single_from.map_or(year, |y| y.min(year)));
        }
        for (account, used) in &effects.basis_used {
            if let Some(left) = state.roth_basis.get_mut(account) {
                *left = (*left - used).max(0.0);
            }
        }
        for (account, added) in &effects.basis_added {
            *state.roth_basis.entry(account.clone()).or_insert(0.0) += added.max(0.0);
        }
        for (person, year, l) in &effects.ledger {
            let entry = state.ledger.entry((person.clone(), *year)).or_default();
            *entry = entry.plus(l);
        }
        for (account, balance) in &effects.prior_year_end {
            state.prior_year_end.insert(account.clone(), *balance);
        }
        for (person, year, wages) in &effects.wages {
            state.wages.insert((person.clone(), *year), *wages);
        }
        for (person, carry) in &effects.loss_carry {
            if *carry > 0.0 {
                state.loss_carry.insert(person.clone(), *carry);
            } else {
                state.loss_carry.remove(person);
            }
        }
        for (person, year) in &effects.exclusion_year {
            let year = state.exclusion_year.get(person).map_or(*year, |old| (*old).max(*year));
            state.exclusion_year.insert(person.clone(), year);
        }
        for person in &effects.drop {
            state.loss_carry.remove(person);
            state.exclusion_year.remove(person);
        }
    }

    fn state_view(&self, state: &PackState) -> Vec<StateLine> {
        let Some(state) = state.get::<UsState>() else { return Vec::new() };
        let mut lines = Vec::new();
        if let Some(year) = state.single_from {
            lines.push(StateLine {
                label_key: "Files single from the tax year",
                person: None,
                account: None,
                value: f64::from(year),
            });
        }
        for (account, left) in &state.roth_basis {
            lines.push(StateLine {
                label_key: "Roth contributions and conversions left to withdraw",
                person: None,
                account: Some(account.clone()),
                value: *left,
            });
        }
        for (person, carry) in &state.loss_carry {
            lines.push(StateLine {
                label_key: "Capital loss carried forward",
                person: Some(person.clone()),
                account: None,
                value: *carry,
            });
        }
        for (person, year) in &state.exclusion_year {
            lines.push(StateLine {
                label_key: "Tax year of the last main-home exclusion",
                person: Some(person.clone()),
                account: None,
                value: f64::from(*year),
            });
        }
        for (account, balance) in &state.prior_year_end {
            lines.push(StateLine {
                label_key: "Balance on 31 December last year, for required distributions",
                person: None,
                account: Some(account.clone()),
                value: *balance,
            });
        }
        // Each person's latest year of contributions.
        let mut latest: BTreeMap<&PersonId, (i32, &Ledger)> = BTreeMap::new();
        for ((person, year), l) in &state.ledger {
            if latest.get(person).is_none_or(|(y, _)| year > y) {
                latest.insert(person, (*year, l));
            }
        }
        for (person, (_, l)) in latest {
            for (label_key, value) in [
                (
                    "Elective deferrals this year",
                    l.deferrals + l.catch_up + l.deferrals_457 + l.catch_up_457 + l.simple_catch_up,
                ),
                ("IRA contributions this year", l.ira),
                ("Pre-tax contributions this year", l.pre_tax),
            ] {
                lines.push(StateLine { label_key, person: Some(person.clone()), account: None, value });
            }
        }
        lines
    }

    /// Social Security (us.md §12, [`crate::social_security`]); the run's warnings for what the
    /// pack doesn't do and for the simplifications that bear on the plan.
    fn entitlement_streams(&self) -> EntitlementOutput {
        let ss = &self.facts.social_security;
        let mut warnings = self.run_warnings.clone();
        warnings.extend(ss.warnings.iter().cloned());
        EntitlementOutput { streams: ss.streams.clone(), warnings, ..EntitlementOutput::default() }
    }

    /// The pack pays no one-time lump sums from an entitlement.
    fn characterise_entitlement_lump(&self, _ctx: &PeriodCtx, _lump: &EntitlementLump) -> IncomeParts {
        IncomeParts::default()
    }

    /// The contribution limits, pre-tax relief and the employer's share (us.md §11; see
    /// [`crate::contributions`]).
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        self.contribute_all(ctx, income, accts, req)
    }

    /// The most the member may pay in this period under federal law (us.md §11.8; see
    /// [`crate::contributions`]).
    fn contribution_maximum(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        self.maximum(ctx, income, acct, months)
    }

    /// Required minimum distributions (us.md §5; [`UsRules::rmds`]).
    fn required_withdrawals(&self, ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        self.rmds(ctx, accts)
    }

    /// Access for the whole period, decided from its first month (us.md §1.3, §4.3):
    /// - a traditional 401(k) or 403(b), traditional, SEP or SIMPLE IRA bears the 10% additional
    ///   tax on the gross before 59½ [S12 §72(t)(1)], which is exact with no basis (§4.1); a
    ///   401(k) is open under the Rule of 55, and is penalised, not closed, while the owner works
    ///   (§9 Q8);
    /// - a governmental 457(b) is closed while the owner works, until the calendar year they reach
    ///   59½ [S18 §457(d)(1)(A)], and never penalised [S13 §4974(c)] (§9 Q8);
    /// - a Roth account stays open: its additional tax falls on the early part `characterise`
    ///   marks (#66);
    /// - an HSA is open: every withdrawal is assumed to pay medical costs (§4.2, §9 Q9).
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        let owner = acct.owner;
        let kind = acct.kind.as_str();
        if PENALISED_KINDS.contains(&kind) {
            if self.reached_59_half(owner, ctx) || self.rule_of_55(owner, kind, ctx) {
                Access::Open
            } else {
                Access::Penalised { rate: federal::EARLY_DISTRIBUTION_RATE }
            }
        } else if kind == GOV_457B {
            if self.plan_age_457(owner, ctx) || self.separated(owner, ctx) { Access::Open } else { Access::Closed }
        } else {
            Access::Open
        }
    }

    /// How a withdrawal is income (us.md §4.1): a pre-tax account's in full; a Roth account's by
    /// [`UsRules::characterise_roth`]; an HSA's not at all, since every withdrawal is assumed to
    /// pay qualified medical expenses (§4.2, §9 Q9); a taxable account's gain share as a realised
    /// gain, the core recovering basis in proportion; savings not at all.
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
        if ROTH_KINDS.contains(&acct.kind.as_str()) {
            return self.characterise_roth(ctx, acct, gross);
        }
        match acct.role {
            Role::PreTaxPension => {
                let mut parts = parts_for(owner, &[(Character::PensionTaxable, gross)]);
                parts.effects = self.pa_taxable(ctx, acct, gross);
                parts
            }
            Role::Taxable => {
                let gain_share = match acct.cost_basis {
                    Some(basis) if acct.balance > 0.0 => ((acct.balance - basis) / acct.balance).clamp(0.0, 1.0),
                    Some(_) => 0.0,
                    None => 1.0,
                };
                let gain = gross * gain_share;
                parts_for(owner, &[(Character::RealisedGain, gain), (Character::TaxFree, gross - gain)])
            }
            Role::TaxFreeWrapper | Role::HealthWrapper | Role::Cash | Role::Other => {
                parts_for(owner, &[(Character::TaxFree, gross)])
            }
        }
    }

    /// Savings interest is income as it accrues; a brokerage account's dividends are its balance
    /// times the scenario's yield for the period, all qualified (us.md §4.1, §9 Q11). With no yield
    /// entered they are nil, with [`DIVIDENDS_NOT_MODELLED`]. Growth inside every other kind is not
    /// income until withdrawn (§4.1).
    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        match acct.role {
            Role::Cash => parts_for(acct.owner, &[(Character::Interest, growth.amount.max(0.0))]),
            Role::Taxable => {
                let yield_ = self.facts.accounts.get(acct.id).and_then(|a| a.dividend_yield).unwrap_or(0.0);
                let share = if ctx.fraction.is_finite() && ctx.fraction > 0.0 { ctx.fraction.min(1.0) } else { 1.0 };
                parts_for(acct.owner, &[(Character::Dividends, acct.balance.max(0.0) * yield_ * share)])
            }
            _ => IncomeParts::default(),
        }
    }

    /// Federal income tax (us.md §3, [`crate::federal`]) on income net of pre-tax contributions
    /// (§11.7): one return for the household under joint filing, with lines for the household and
    /// one margin for both people; under single filing one return for each person. The state's tax
    /// is its own line ([`crate::state`], us.md §17).
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let mut result = TaxResult::default();
        for (whose, members) in self.returns(ctx, people) {
            let Some((fig, on_return, pre_tax)) = self.net_return(ctx, income, &members) else { return result };
            let computed = federal::compute(&fig, &on_return, 0.0);
            // us.md §3.8 "Stub period": tax already paid this year comes off the year's tax (a
            // refund is not modelled).
            let paid: f64 = members.iter().filter_map(|m| self.year_to_date(ctx, m)).map(|y| y.tax_paid).sum();
            let credit = paid.min(computed.total).max(0.0);
            result.total += computed.total - credit;
            push_lines(&mut result.lines, whose, &fig, &on_return, &computed, pre_tax);
            if credit > 0.0 {
                result.lines.push(TaxLine {
                    label_key: "Federal tax already paid this year",
                    person: whose.cloned(),
                    base: paid,
                    amount: -credit,
                });
            }
            // us.md §17.2: the state's tax is its own line, worked from the federal AGI; the margins
            // include it.
            let state_input = ctx.region.map(|region| self.state_input(ctx, income, region, &members));
            let year = self.year_figures(ctx.tax_year);
            if let (Some(input), Some(year)) = (&state_input, year)
                && let Some(outcome) = state::compute(year, input, &computed)
            {
                result.total += outcome.total;
                for (label_key, base, amount) in outcome.lines {
                    result.lines.push(TaxLine { label_key, person: whose.cloned(), base, amount });
                }
            }
            // The margin is each person's own: the next dollar of pension income is that person's,
            // so a spouse's exclusion room and the other's differ (us.md §3.8, §17.5).
            for (who, member) in members.iter().enumerate() {
                let state_at = |d: f64| match (&state_input, year) {
                    (Some(input), Some(year)) => {
                        let mut input = input.clone();
                        if let Some(own) = input.members.get_mut(who) {
                            own.pension += d;
                        }
                        state::compute(year, &input, &federal::compute(&fig, &on_return, d))
                    }
                    _ => None,
                };
                let state_points = match (&state_input, year) {
                    (Some(input), Some(year)) => state::turning_points(year, input, who, &state_at),
                    _ => Vec::new(),
                };
                let (marginal_rate, next_threshold) =
                    federal::margin_with(&fig, &on_return, &|d| state_at(d).map_or(0.0, |o| o.total), &state_points);
                result.margins.insert((*member).clone(), Margin { marginal_rate, next_threshold });
            }
        }
        result
    }

    /// What happens to each of the deceased's accounts (us.md §6.2): the survivor treats each as
    /// their own. A traditional, SEP or SIMPLE IRA, and a traditional 401(k), 403(b) or 457(b),
    /// becomes the survivor's traditional IRA; a Roth 401(k) or Roth IRA becomes their Roth IRA,
    /// its basis carried; an HSA stays an HSA [S19 §223(f)(8)(A)]; a brokerage account's basis is
    /// stepped up to its value at death [S20 §1014(a)(1)]; savings pass as they are. Each RMD
    /// account's closing balance is already the next year's base (`end_period` runs first), so the
    /// survivor's next RMD uses it with their own age (§6.2). A survivor under 59½ is warned for
    /// each retirement account (§6.3, §9 Q16). Under joint filing the survivor files single from
    /// the next tax year (§2.3, §9 Q6).
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let Some(survivor) = ctx.alive.iter().find(|p| *p != who) else {
            return SurvivorChanges {
                warnings: vec![warning(NO_SURVIVOR, Some(who.clone()), serde_json::Value::Null)],
                ..SurvivorChanges::default()
            };
        };
        let under_59_half = self.people.get(survivor).and_then(|p| p.age_59_half).is_none_or(|m| m > ctx.end);
        let mut warnings = Vec::new();
        let accounts = accts
            .iter()
            .filter(|a| a.owner == who)
            .map(|a| {
                let kind = a.kind.as_str();
                let to = match kind {
                    TRAD_401K | GOV_457B | TRAD_IRA | SEP_IRA | SIMPLE_IRA => TRAD_IRA,
                    ROTH_401K | ROTH_IRA => ROTH_IRA,
                    other => other,
                };
                let retirement = RMD_KINDS.contains(&kind) || ROTH_KINDS.contains(&kind);
                if retirement && under_59_half {
                    warnings.push(Warning {
                        code: INHERITED_AS_OWN_UNDER_59_HALF,
                        period: Some(ctx.period),
                        person: Some(survivor.clone()),
                        account: Some(a.id.clone()),
                        data: json!({ "kind": to }),
                    });
                }
                let cost_basis = (a.role == Role::Taxable).then_some(a.balance.max(0.0));
                let succession = Succession::Retitle {
                    owner: survivor.clone(),
                    kind: to.to_owned(),
                    pack: facts_for(to, a.pack),
                    cost_basis,
                };
                (a.id.clone(), succession)
            })
            .collect();
        // us.md §13.2: the share of a property the deceased owned keeps its basis, which the seam
        // can't reset (docs/seam-walkthrough.md S12).
        warnings.extend(self.facts.properties.iter().filter_map(|(property, owners)| {
            let share = owners.iter().find(|(p, _)| p == who).map_or(0.0, |(_, share)| *share);
            (share > 0.0).then(|| Warning {
                code: PROPERTY_BASIS_NOT_STEPPED_UP,
                period: Some(ctx.period),
                person: Some(who.clone()),
                account: None,
                data: json!({ "property": property, "share": share }),
            })
        }));
        let effects = match self.filing {
            FilingStatus::MarriedFilingJointly => {
                // us.md §13.1, §9 Q24: the survivor keeps only half of a joint carry-forward, the
                // half `end_period` kept for them; the deceased's half is lost.
                let lost = ctx.state.get::<UsState>().and_then(|s| s.loss_carry.get(who)).copied().unwrap_or(0.0);
                if lost > 0.0 {
                    warnings.push(Warning {
                        code: CAPITAL_LOSS_CARRY_HALVED,
                        period: Some(ctx.period),
                        person: Some(survivor.clone()),
                        account: None,
                        data: json!({ "lost": lost }),
                    });
                }
                // The survivor takes on the deceased's exclusion year, so the §121 two-year rule
                // still sees the couple's last exclusion (§13.2).
                let exclusion_year = ctx
                    .state
                    .get::<UsState>()
                    .and_then(|s| s.exclusion_year.get(who))
                    .map(|y| vec![(survivor.clone(), *y)])
                    .unwrap_or_default();
                PackEffects::new(UsEffects {
                    single_from: Some(ctx.tax_year.saturating_add(1)),
                    exclusion_year,
                    drop: vec![who.clone()],
                    ..UsEffects::default()
                })
            }
            FilingStatus::Single => PackEffects::new(UsEffects { drop: vec![who.clone()], ..UsEffects::default() }),
        };
        SurvivorChanges { accounts, effects, warnings }
    }

    /// us.md §5.4 ([`conversion_pairs`]).
    fn conversions(&self) -> &[ConversionSpec] {
        &self.conversions
    }

    /// A conversion is ordinary income of the owner, `PensionTaxable`, with no additional tax
    /// [S17 §408A(d)(3)(A)(i)–(ii), (C); S15 §402A(c)(4)(A)] (us.md §5.4). It adds to the Roth
    /// account's basis, which comes out first (§4.4), and to the owner's conversion income, which
    /// the Roth IRA phase-out leaves out (§11.4). Refused for a pair the pack doesn't list, between
    /// two owners, or from a 457(b) the plan may not yet pay (§4.3). The five-year clock on
    /// converted amounts is not modelled (§5.4, [`ROTH_FIVE_YEARS_ASSUMED`]).
    fn characterise_conversion(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue> {
        if !self.conversions.iter().any(|c| c.from == *from.kind && c.to == *to.kind) {
            return Err(issue(
                "conversion_not_allowed",
                "conversions",
                format!("The US pack does not convert a `{}` account to a `{}` account", from.kind, to.kind),
            ));
        }
        if from.owner != to.owner {
            return Err(issue(
                "conversion_owner",
                "conversions",
                "A conversion moves money between one person's own accounts".to_owned(),
            ));
        }
        if self.access(ctx, from) == Access::Closed {
            return Err(issue(
                "conversion_closed",
                "conversions",
                "The plan may not pay out of this 457(b) yet: the owner is still working and under 59½".to_owned(),
            ));
        }
        let amount = amount.max(0.0);
        let mut parts = parts_for(from.owner, &[(Character::PensionTaxable, amount)]);
        // us.md §17.6: Pennsylvania taxes a conversion as it does a withdrawal from the account.
        let pa_taxable = if self.pa_taxes(ctx, from) { amount } else { 0.0 };
        parts.effects = PackEffects::new(UsEffects {
            basis_added: vec![(to.id.clone(), amount)],
            ledger: vec![(
                from.owner.clone(),
                ctx.tax_year,
                Ledger { converted: amount, pa_taxable, ..Ledger::default() },
            )],
            ..UsEffects::default()
        });
        Ok(parts)
    }

    /// Traditional IRAs and 401(k)-type accounts (docs/07 §7.11).
    fn annuity_sources(&self) -> &[KindId] {
        &self.annuity_sources
    }

    /// The whole amount buys the annuity: a US pre-tax account has no tax-free part to take first,
    /// and the annuity pays ordinary income, fully taxable with no basis (us.md §4.1 [S31 "Fully
    /// Taxable Payments"]). The purchase is not a distribution, so it bears no tax itself.
    fn annuity_purchase(
        &self,
        _ctx: &PeriodCtx,
        from: &AccountView,
        _annuity: &AnnuityEvent,
        _when: YearMonth,
        amount: f64,
        _tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        if !self.annuity_sources.iter().any(|k| k == from.kind) {
            return Err(issue(
                "annuity_source",
                "annuities",
                format!(
                    "The US pack buys an annuity only from a traditional IRA or 401(k), not a `{}` account",
                    from.kind
                ),
            ));
        }
        Ok(AnnuityFunding {
            premium: amount.max(0.0),
            tax_free_cash: 0.0,
            income_character: Character::Annuity,
            effects: PackEffects::none(),
        })
    }

    /// A property's sale for each owner by share (us.md §13.2, §13.3).
    ///
    /// The gain on the share sold is proceeds less costs less the share of the cost basis, taken as
    /// nil with [`NO_COST_BASIS`] when none was entered (§9 Q25). It is split among the owners by
    /// their shares.
    /// - **A main home** (§13.2): the §121 exclusion takes the first part of the gain, by
    ///   [`UsRules::home_exclusion`]; the rest is `PropertyGain`, long-term. A loss on it is not
    ///   deductible, as for any property held for personal use.
    /// - **Any other property** (§13.3): the gain is `PropertyGain`; a loss is floored at zero
    ///   unless the property is marked as held for investment or rent (§9 Q25).
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        let mut warnings = Vec::new();
        if sale.cost_basis.is_none() {
            warnings.push(Warning {
                code: NO_COST_BASIS,
                period: Some(ctx.period),
                person: None,
                account: None,
                data: json!({ "property": sale.property }),
            });
        }
        let flag = |name: &str| sale.pack.0.get(name).and_then(serde_json::Value::as_bool);
        let gain = sale.proceeds - sale.costs - sale.cost_basis.unwrap_or(0.0) * sale.share;
        // The core keeps a property's owners after a death, so a dead owner's share goes to the
        // survivors (us.md §13.2).
        let owners = self.surviving_owners(ctx, &sale.owners);
        let by_owner =
            |gain: f64| -> Vec<(PersonId, f64)> { owners.iter().map(|(p, share)| (p.clone(), gain * share)).collect() };
        let (gains, effects) = if sale.usage == PropertyUse::MainHome {
            let gains = by_owner(gain.max(0.0));
            if flag(kinds::MAIN_HOME_TESTS_MET).unwrap_or(true) {
                self.home_exclusion(ctx, gains)
            } else {
                (gains, PackEffects::none())
            }
        } else if flag(kinds::INVESTMENT_OR_RENTAL).unwrap_or(false) {
            (by_owner(gain), PackEffects::none())
        } else {
            (by_owner(gain.max(0.0)), PackEffects::none())
        };
        IncomeParts {
            parts: gains
                .into_iter()
                .filter(|(_, amount)| *amount != 0.0)
                .map(|(person, amount)| (person, Character::PropertyGain, amount))
                .collect(),
            warnings,
            effects,
        }
    }

    /// us.md §15.1.
    fn targets(&self) -> &[TargetSpec] {
        &self.targets
    }

    /// How much more ordinary income the return can take before reaching the target (us.md
    /// §15.1): for a bracket top, until the ordinary part of taxable income (*TI* − *A*) reaches it;
    /// for `us.zero_taxable`, until the deductions are used; for `us.gains_zero_top`, until total
    /// taxable income reaches *Z*. Worked through the tax computation itself, so the seniors
    /// deduction's phase-out and the pre-tax contributions count (§3.8, §11.7). The return is the
    /// household's under joint filing; under single, `person`'s, or the one person alive.
    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64 {
        let Some((level, total)) = self.target_level(ctx, target) else { return 0.0 };
        let members: Vec<&PersonId> = match (self.filing_status(ctx), person) {
            (FilingStatus::MarriedFilingJointly, _) => {
                let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
                people.into_iter().collect()
            }
            (FilingStatus::Single, Some(p)) => vec![p],
            (FilingStatus::Single, None) => match ctx.alive {
                [one] => vec![one],
                _ => return 0.0,
            },
        };
        let Some((fig, on_return, _)) = self.net_return(ctx, income, &members) else { return 0.0 };
        federal::room_below(&fig, &on_return, level, total)
    }

    /// At the end of each period: each RMD account's closing balance becomes next year's base
    /// (us.md §5.3; seam C2), each person's earnings are kept for next year's Roth catch-up test
    /// (§11.1), the IRA phase-outs are tested again on the settled income (§11.4, §9 Q21), and each
    /// return's net capital loss beyond what it could use this year is carried forward (§13.1; seam
    /// C9). A joint return's carry-forward is kept half for each of the two (§9 Q24).
    fn end_period(&self, ctx: &PeriodCtx, accts: &[AccountView], income: &IncomeBreakdown) -> PeriodEnd {
        let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let mut loss_carry: Vec<(PersonId, f64)> = Vec::new();
        let mut warnings: Vec<Warning> = Vec::new();
        for (whose, members) in self.returns(ctx, people) {
            let Some((fig, on_return, _)) = self.net_return(ctx, income, &members) else { continue };
            let computed = federal::compute(&fig, &on_return, 0.0);
            let carry = federal::carry_forward(&fig, &computed, &on_return);
            // What the state's rules said of the period's return (rule 15; us.md §17.13).
            if let (Some(region), Some(year)) = (ctx.region, self.year_figures(ctx.tax_year)) {
                let input = self.state_input(ctx, income, region, &members);
                for (code, amount) in state::compute(year, &input, &computed).map(|o| o.notes).unwrap_or_default() {
                    warnings.push(Warning {
                        code,
                        period: Some(ctx.period),
                        person: whose.cloned(),
                        account: None,
                        data: json!({ "amount": amount }),
                    });
                }
            }
            let each = carry / members.len().max(1) as f64;
            loss_carry.extend(members.into_iter().map(|m| (m.clone(), each)));
        }
        warnings.extend(self.ira_after_withdrawals(ctx, income));
        let prior_year_end = accts
            .iter()
            .filter(|a| RMD_KINDS.contains(&a.kind.as_str()))
            .map(|a| (a.id.clone(), a.balance.max(0.0)))
            .collect();
        let wages = ctx
            .alive
            .iter()
            .map(|p| {
                let earned = income.by_person.get(p).and_then(|m| m.get(&Character::Earnings)).copied().unwrap_or(0.0);
                // A stub year's wages include what came before the plan, where the person gave it
                // (§3.8 "Stub period", §11.1).
                let before = self.year_to_date(ctx, p).map_or(0.0, |y| y.earnings);
                (p.clone(), ctx.tax_year, earned + before)
            })
            .collect();
        PeriodEnd {
            effects: PackEffects::new(UsEffects { prior_year_end, wages, loss_carry, ..UsEffects::default() }),
            warnings,
        }
    }
}

/// Whether planned contributions to `other` bear on the limit of `target` (us.md §11): the same
/// account; the owner's §402(g) deferrals (401(k), 403(b), SIMPLE IRA) or 457(b) deferrals; for
/// an IRA, the IRAs and pre-tax contributions on the owner's return, which share its limit,
/// §219(c) pay or MAGI; for an HSA, the owner's HSAs and, under a family limit, the household's
/// family-coverage HSAs.
pub(crate) fn shares_limit(facts: &PlanFacts, joint: bool, target: &AccountId, other: &AccountId) -> bool {
    if target == other {
        return true;
    }
    let (Some(t), Some(o)) = (facts.accounts.get(target), facts.accounts.get(other)) else { return false };
    let same = t.owner == o.owner;
    let deferral = |k: &str| matches!(k, TRAD_401K | ROTH_401K | SIMPLE_IRA);
    match t.kind.as_str() {
        TRAD_401K | ROTH_401K | SIMPLE_IRA => same && deferral(&o.kind),
        GOV_457B => same && o.kind == GOV_457B,
        TRAD_IRA | ROTH_IRA => {
            (same || joint) && matches!(o.kind.as_str(), TRAD_IRA | ROTH_IRA | TRAD_401K | GOV_457B | SIMPLE_IRA | HSA)
        }
        HSA => {
            o.kind == HSA && (same || (t.coverage == Some(Coverage::Family) && o.coverage == Some(Coverage::Family)))
        }
        _ => false,
    }
}
