//! The warning catalogue (docs/07 §11.7 C8, gap 34): an English sentence for each warning code a run can raise, a
//! translation key with named arguments filled from the warning's `data`. A code with no sentence here, or a warning
//! whose data lacks an argument its sentence needs, is said in its English message where it has one, or else in a
//! sentence that says it has none; its code and its data then go in its details.
//!
//! Every place that shows a warning says it through [`said`] and shows it with [`show`] or [`notice`] (#306): the
//! sentence is the main text, and what it concerns and its stable code are a details line under it, never the text.
//!
//! The codes are the engine's and the packs' own; the catalogue is the interface's, so the core stays country-free
//! (P2) and the packs are reached only through ops (R1). Issues need no entry: each carries its English message, which
//! is its translation key. No sentence advises, ranks or recommends (R17): each says what the run did and why.
//!
//! The English of each entry is a translation key (rule 16): the catalogues in `i18n/` key on it as on a `tr` literal,
//! and the i18n scan counts it as one. Names, tax years and targets come from a [`Context`] read through ops: a sentence
//! never shows an id in their place, and one whose name is not known is not used.

use crate::format::{decimal, integer, money, month_text};
use crate::i18n::{tr, tr_text, trf};
use crate::screens::data::{HouseholdData, TargetData};
use crate::shell::results::Month;
use Arg::{Account, Count, Exact, Message, Money, Name, Target, Text, Year};
use craft::egui::Ui;
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Show as _, ShowContainer as _};
use craft::ui::display::Shade;
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use retirecraft_money::Style;
use retirecraft_ops::project::Output;
use serde_json::Value;
use std::collections::BTreeMap;

/// How an argument of a sentence is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// An amount of money, in the household's currency.
    Money,
    /// A number whose unit the data does not give, such as a figure: written in full, never rounded.
    Exact,
    /// A whole number.
    Count,
    /// A tax year, by the year it starts in: written as the pack labels it.
    Year,
    /// A month, `{year, month}` or `YYYY-MM`.
    Month,
    /// Text the data gives as it is to be shown, such as an id the plan names but does not have.
    Text,
    /// The id of a person, account, property, debt or other item of the household: written as its name.
    Name,
    /// The id of a pack's target: written as its translated label.
    Target,
    /// An English message, which is its own translation key.
    Message,
    /// Not from the data: the account the warning concerns, by its name.
    Account,
}

/// One sentence of the catalogue.
#[derive(Clone, Copy, Debug)]
pub struct Sentence {
    /// The warning code it is for.
    pub code: &'static str,
    /// Which of the code's warnings it is for: each data field named must have the value given (a boolean as `true`
    /// or `false`; a list must hold it). Empty for all of them.
    pub when: &'static [(&'static str, &'static str)],
    /// The English, which is the translation key, with a `{name}` for each argument.
    pub english: &'static str,
    /// Each argument the English names, and how it is written.
    pub args: &'static [(&'static str, Arg)],
}

// The i18n scan (apps/retirecraft/tests/it/i18n_scan.rs) knows these two by name: the English of each is a translation
// key, and its code and its data's names and values are not text.

/// A sentence for every warning of `code`.
const fn warning_sentence(code: &'static str, english: &'static str, args: &'static [(&'static str, Arg)]) -> Sentence {
    Sentence { code, when: &[], english, args }
}

/// A sentence for the warnings of `code` whose data has the values `when` gives.
const fn warning_sentence_when(
    code: &'static str,
    when: &'static [(&'static str, &'static str)],
    english: &'static str,
    args: &'static [(&'static str, Arg)],
) -> Sentence {
    Sentence { code, when, english, args }
}

/// Every sentence, by code. A code may have several, told apart by `when`; the first that fits is used.
pub const SENTENCES: &[Sentence] = &[
    // The core's warnings.
    warning_sentence("depleted", "The savings ran out: spending could not be met in full.", &[]),
    warning_sentence("depleted_with_property", "The savings ran out while property was still held.", &[]),
    warning_sentence("access_penalty_paid", "A withdrawal paid a penalty for early access.", &[]),
    warning_sentence("floor_released", "The balance this account keeps back was released to meet spending.", &[]),
    warning_sentence(
        "drawdown.target_missed",
        "A drawdown phase could not reach its target, {target}.",
        &[("target", Target)],
    ),
    warning_sentence(
        "drawdown.access_never_opens",
        "A drawdown phase waits for a kind of account to open, and in this plan it never does.",
        &[],
    ),
    warning_sentence(
        "drawdown.phase_unresolved",
        "When a drawdown phase starts could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "forced_withdrawal_account_closed",
        "A withdrawal named for this account was not made: the account could not be drawn from then.",
        &[],
    ),
    warning_sentence(
        "contribution.pack_maximum_unsupported",
        "The country pack gives no maximum for this account, so its contribution of the most allowed was left out.",
        &[],
    ),
    warning_sentence("contribution_unknown_account", "A contribution names an account the plan does not have.", &[]),
    warning_sentence(
        "contribution_unresolved",
        "When a contribution to this account starts or ends could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "unknown_account",
        "The plan names an account, {account}, that it does not have.",
        &[("account", Text)],
    ),
    warning_sentence(
        "unknown_property",
        "The plan names a property, {property}, that it does not have.",
        &[("property", Text)],
    ),
    warning_sentence(
        "annuity_source_not_allowed",
        "The country's rules do not allow an annuity to be bought from this account.",
        &[],
    ),
    warning_sentence(
        "annuity.non_finite",
        "An annuity purchase was left out: one of its amounts is not a number.",
        &[],
    ),
    warning_sentence("annuity_refused", "An annuity purchase was refused: {message}", &[("message", Message)]),
    warning_sentence(
        "annuity_unresolved",
        "When an annuity is bought could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence("conversion_not_allowed", "A conversion was left out: the country's rules do not allow it.", &[]),
    warning_sentence("conversion_refused", "A conversion was refused: {message}", &[("message", Message)]),
    warning_sentence(
        "conversion_unresolved",
        "When a conversion runs could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence("purchase_refused", "A purchase was refused: {message}", &[("message", Message)]),
    warning_sentence(
        "stream_unresolved",
        "When an income or expense starts or ends could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "stream_ends_before_start",
        "The income or expense {name} ends before it starts, so it is not paid.",
        &[("name", Text)],
    ),
    warning_sentence(
        "move_unresolved",
        "When a move happens could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "sweep_boundary_unresolved",
        "When surplus income starts to be reinvested could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "spending_rule_until_unresolved",
        "When the spending rule stops could not be worked out: {message}",
        &[("message", Message)],
    ),
    warning_sentence("debt.never_clears", "A debt is never paid off in the plan: {message}", &[("message", Message)]),
    warning_sentence(
        "debt_unscheduled",
        "A debt's payments could not be scheduled: {message}",
        &[("message", Message)],
    ),
    warning_sentence(
        "surplus_ignores_payroll_tax",
        "Surplus income is reinvested from before the first retirement, but the run does not work out taxes taken \
         from pay, so they are not allowed for.",
        &[],
    ),
    warning_sentence("surplus_unallocated", "Surplus income had no account to go into, so it was not reinvested.", &[]),
    warning_sentence(
        "required_withdrawal_unallocated",
        "A required withdrawal not needed for spending had no account to go into, so it was not reinvested.",
        &[],
    ),
    warning_sentence(
        "required_withdrawal_unknown_account",
        "A required withdrawal names an account the plan does not have.",
        &[],
    ),
    warning_sentence(
        "account_no_balance",
        "No balance at or before the plan's start was entered for this account, so it starts empty.",
        &[],
    ),
    warning_sentence(
        "lump_into_wrapper",
        "A one-time contribution into this account does not count against its limits or get relief.",
        &[],
    ),
    warning_sentence(
        "interest_only_balance_due",
        "The balance of the interest-only debt {debt} falls due at its end and is paid then.",
        &[("debt", Name)],
    ),
    warning_sentence(
        "on_death_unknown_kind",
        "At a death this account was to become a kind of account the plan's country does not have.",
        &[],
    ),
    warning_sentence(
        "on_death_unknown_account",
        "At a death this account was to move into {target}, an account the plan does not have.",
        &[("target", Text)],
    ),
    warning_sentence("on_death_account_missing", "At a death the country pack said nothing about this account.", &[]),
    warning_sentence_when(
        "spending_rule_invalid",
        &[("reason", "values")],
        "The spending rule was not applied: its trigger, release or cut is not valid.",
        &[],
    ),
    warning_sentence_when(
        "spending_rule_invalid",
        &[("reason", "restore")],
        "The spending rule was not applied: its share restored in each step is not valid.",
        &[],
    ),
    warning_sentence_when(
        "spending_rule_invalid",
        &[("reason", "release_on_the_wrong_side")],
        "The spending rule was not applied: its release level is on the wrong side of its trigger.",
        &[],
    ),
    warning_sentence_when(
        "spending_rule_invalid",
        &[("reason", "no_planned_withdrawal_at_reference")],
        "The spending rule was not applied: the plan draws nothing at its reference point to measure the rate against.",
        &[],
    ),
    warning_sentence(
        "spending_rule_nothing_to_cut",
        "The spending rule was not applied: the plan has no discretionary spending to cut.",
        &[],
    ),
    warning_sentence(
        "spending_rule_not_reached",
        "The spending rule was not applied: its reference point comes after the plan ends.",
        &[],
    ),
    warning_sentence(
        "spending_rule_until_before_reference",
        "The spending rule stops before its reference point, so it never applies.",
        &[],
    ),
    warning_sentence("event_before_plan_start", "The event {name} is before the plan starts.", &[("name", Text)]),
    warning_sentence("event_after_plan_end", "The event {name} is after the plan ends.", &[("name", Text)]),
    warning_sentence("event_ends_before_start", "The event {name} ends before it starts.", &[("name", Text)]),
    warning_sentence(
        "event_effects_before_plan_start",
        "The event {name} starts before the plan, so its one-time effects are left out.",
        &[("name", Text)],
    ),
    warning_sentence(
        "dependants_not_in_tax",
        "Tax credits and benefits for children are not modelled, so the dependant {name} changes no tax.",
        &[("name", Text)],
    ),
    warning_sentence(
        "solve.non_finite",
        "A calculation of the country pack gave a value that is not a number, so that trial was left out.",
        &[],
    ),
    warning_sentence(
        "negative_income_part",
        "The country pack gave a negative income amount, {amount}, which was left out.",
        &[("amount", Money)],
    ),
    warning_sentence(
        "solve.penalty_unusable",
        "This account's penalty for early access is not usable, so the account was not drawn from.",
        &[],
    ),
    // The UK pack's warnings (docs/rules/uk.md).
    warning_sentence(
        "uk.state_pension_too_few_years",
        "This State Pension has {qualifying_years} qualifying years, fewer than the {minimum} needed for any new State \
         Pension, so the new State Pension is nil; a protected payment entered is still paid.",
        &[("qualifying_years", Count), ("minimum", Count)],
    ),
    warning_sentence(
        "uk.state_pension_claim_ignored",
        "A claim date was entered for a State Pension already in payment, so it was not used.",
        &[],
    ),
    warning_sentence(
        "uk.state_pension_deferral_not_computed",
        "The increase for claiming this State Pension late was not worked out: State Pension age for someone born \
         before 6 October 1954 is not modelled.",
        &[],
    ),
    warning_sentence(
        "uk.db_retirement_factor_not_applied",
        "This defined benefit pension starts in {start}, not at its normal pension age of {normal_pension_age}, and the \
         scheme's early or late retirement factor is not applied.",
        &[("start", Arg::Month), ("normal_pension_age", Count)],
    ),
    warning_sentence(
        "uk.db_lump_sum_already_paid",
        "A lump sum was asked for from a defined benefit pension already in payment, so none was taken.",
        &[],
    ),
    warning_sentence(
        "uk.db_lump_sum_above_maximum",
        "The lump sum asked for from this defined benefit pension, {asked}, is more than the most allowed, so \
         {maximum} was taken.",
        &[("asked", Money), ("maximum", Money)],
    ),
    warning_sentence(
        "uk.figures_revised",
        "Your value of the figure {figure} for tax year {tax_year} is {yours}. You changed it when the built-in figures \
         were at revision {changed_from_revision}; they are now at revision {revision} and differ from yours.",
        &[
            ("figure", Text),
            ("tax_year", Year),
            ("yours", Exact),
            ("changed_from_revision", Count),
            ("revision", Count),
        ],
    ),
    warning_sentence_when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "dividend_yield"), ("not_entered", "interest_yield")],
        "No dividend yield or interest yield was entered for this account, so its dividends and interest are taken \
         as nil.",
        &[],
    ),
    warning_sentence_when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "dividend_yield")],
        "No dividend yield was entered for this account, so its dividends are taken as nil.",
        &[],
    ),
    warning_sentence_when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "interest_yield")],
        "No interest yield was entered for this account, so its interest is taken as nil.",
        &[],
    ),
    warning_sentence(
        "uk.property_basis_at_death_not_split",
        "After a death, a property that is not the main home keeps one cost basis, so the survivor's inherited share \
         is not valued at the death and a later sale's gain may be overstated.",
        &[],
    ),
    warning_sentence(
        "uk.stub_year_prorated",
        "The plan starts in {start}, part way through a tax year, so that year's bands, allowances and limits are \
         scaled to the part of the year it covers.",
        &[("start", Arg::Month)],
    ),
    warning_sentence(
        "uk.scottish_bands_not_published",
        "Scottish income tax bands are not published from tax year {from_tax_year}; the bands used for those years \
         are estimates.",
        &[("from_tax_year", Year)],
    ),
    warning_sentence(
        "uk.scottish_property_rates_unsettled",
        "From tax year {from_tax_year} a Scottish taxpayer's rental income is taxed at Scottish rates, which \
         commencement regulations may change.",
        &[("from_tax_year", Year)],
    ),
    warning_sentence(
        "uk.annuity_mpaa_assumed",
        "This pension funds several annuities and only some of them start the money purchase annual allowance, so \
         every purchase from it is taken to start it.",
        &[],
    ),
    warning_sentence(
        "uk.annuity_fall_not_entered",
        "How far a price-linked annuity from {account} can fall was not entered, so buying it was taken to start the \
         money purchase annual allowance.",
        &[("account", Account)],
    ),
    warning_sentence(
        "uk.thresholds_held_after_freeze",
        "This scenario keeps tax thresholds frozen after the freeze in law ends.",
        &[],
    ),
    warning_sentence(
        "uk.lifetime_isa_first_payment_unknown",
        "When the first payment into this Lifetime ISA is made is not known, so neither is whether it comes before \
         its holder turns 40.",
        &[],
    ),
    warning_sentence(
        "uk.nmpa_transition_unsettled",
        "The minimum pension age rises to 57 in {closes}. Funds already in drawdown before then are taken to keep \
         paying, which the law has not settled.",
        &[("closes", Arg::Month)],
    ),
    warning_sentence_when(
        "uk.lump_sum_allowance_reached",
        &[("allowance", "lump_sum_allowance")],
        "The lump sum allowance is used up, so {withheld} that would have been tax-free was taxed.",
        &[("withheld", Money)],
    ),
    warning_sentence_when(
        "uk.lump_sum_allowance_reached",
        &[("allowance", "lump_sum_and_death_benefit_allowance")],
        "The lump sum and death benefit allowance is used up, so {withheld} that would have been tax-free was taxed.",
        &[("withheld", Money)],
    ),
    warning_sentence(
        "uk.withdrawal_beyond_drawdown_fund",
        "{beyond} was withdrawn from this pension beyond the funds already in drawdown, before the minimum pension \
         age, which the law would not allow; the run taxes it as income.",
        &[("beyond", Money)],
    ),
    warning_sentence(
        "uk.mpaa_exceeded",
        "Pension inputs of {inputs_after_trigger} since the money purchase annual allowance applied are over that \
         allowance of {allowance} by {over_by}.",
        &[("inputs_after_trigger", Money), ("allowance", Money), ("over_by", Money)],
    ),
    warning_sentence(
        "uk.no_relief_after_75",
        "{unrelieved} paid into this pension after its holder turned 75 gets no tax relief.",
        &[("unrelieved", Money)],
    ),
    warning_sentence(
        "uk.relief_limit_exceeded",
        "Only {relievable} more could get tax relief this tax year, with earnings of {earnings}; {unrelieved} above \
         that was credited without relief.",
        &[("relievable", Money), ("earnings", Money), ("unrelieved", Money)],
    ),
    warning_sentence(
        "uk.mpaa_triggered",
        "The money purchase annual allowance applies from {month}, after a pension was first taken flexibly.",
        &[("month", Arg::Month)],
    ),
    warning_sentence_when(
        "uk.annual_allowance_exceeded",
        &[("tapered", "true"), ("defined_benefit_inputs_ignored", "true")],
        "Pension inputs of {inputs} are over the tapered annual allowance of {allowance} by {over_by}. Defined benefit \
         pension inputs are not counted in this test. Unused allowance carried forward from earlier years is not \
         modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    warning_sentence_when(
        "uk.annual_allowance_exceeded",
        &[("defined_benefit_inputs_ignored", "true")],
        "Pension inputs of {inputs} are over the annual allowance of {allowance} by {over_by}. Defined benefit pension \
         inputs are not counted in this test. Unused allowance carried forward from earlier years is not modelled, so \
         some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    warning_sentence_when(
        "uk.annual_allowance_exceeded",
        &[("tapered", "true")],
        "Pension inputs of {inputs} are over the tapered annual allowance of {allowance} by {over_by}. Unused \
         allowance carried forward from earlier years is not modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    warning_sentence(
        "uk.annual_allowance_exceeded",
        "Pension inputs of {inputs} are over the annual allowance of {allowance} by {over_by}. Unused allowance \
         carried forward from earlier years is not modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    warning_sentence(
        "uk.lifetime_isa_after_50",
        "{refused} for this Lifetime ISA was refused: it takes no payments from its holder's 50th birthday.",
        &[("refused", Money)],
    ),
    warning_sentence(
        "uk.isa_subscription_limit_exceeded",
        "{asked} was to be paid into this ISA and {accepted} fitted within this tax year's limits, so {refused} was \
         refused.",
        &[("asked", Money), ("accepted", Money), ("refused", Money)],
    ),
    warning_sentence_when(
        "uk.scottish_target_outside_scotland",
        &[("paused", "true")],
        "The target {target} is for a Scottish taxpayer and has no equivalent elsewhere in the UK, so it is paused \
         this tax year.",
        &[("target", Target)],
    ),
    warning_sentence_when(
        "uk.scottish_target_outside_scotland",
        &[("paused", "false")],
        "The target {target} is for a Scottish taxpayer, so this tax year it is held at its equivalent elsewhere in \
         the UK, {held_at}.",
        &[("target", Target), ("held_at", Target)],
    ),
    warning_sentence(
        "uk.gia_basis_taken_as_nil",
        "No cost basis was entered for {account}, so the whole of the withdrawal was taxed as gain.",
        &[("account", Account)],
    ),
    warning_sentence(
        "uk.isa_passed_as_additional_subscription",
        "The ISA savings of {from}, {additional_permitted_subscription}, passed to the survivor as an additional \
         permitted subscription.",
        &[("from", Name), ("additional_permitted_subscription", Money)],
    ),
    warning_sentence(
        "uk.property_basis_taken_as_nil",
        "No cost basis was entered for {property}, so the whole of the proceeds less costs was taxed as gain.",
        &[("property", Name)],
    ),
    warning_sentence(
        "uk.savings_allowance_reduced",
        "The personal savings allowance this tax year is {savings_allowance}, not {full_allowance}, because income \
         reaches a higher tax band.",
        &[("savings_allowance", Money), ("full_allowance", Money)],
    ),
    warning_sentence(
        "uk.scottish_relief_extension_unsettled",
        "The household's tax this tax year is {household_tax_with_extension} on the reading that relief at source \
         extends a Scottish taxpayer's UK tax bands as well as their Scottish bands. The law has not settled this: if \
         it extends only the Scottish bands, the tax is {household_tax_without_extension}.",
        &[("household_tax_with_extension", Money), ("household_tax_without_extension", Money)],
    ),
    warning_sentence_when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "giver_income_above_allowance")],
        "The Marriage Allowance was not applied: the partner giving it has income {over_by} above their personal \
         allowance.",
        &[("over_by", Money)],
    ),
    warning_sentence_when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "receiver_above_basic_rate")],
        "The Marriage Allowance was not applied: the partner receiving it has income {over_by} above the basic rate \
         band.",
        &[("over_by", Money)],
    ),
    warning_sentence_when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "would_cost_more")],
        "The Marriage Allowance was not applied: it would raise the couple's tax by {over_by}.",
        &[("over_by", Money)],
    ),
    // The US pack's warnings whose wording is plain from docs/rules/us.md.
    warning_sentence("us.state_tax_not_computed", "State income tax is not computed for a state in this plan.", &[]),
    warning_sentence(
        "us.ga_2027_step_undetermined",
        "Whether Georgia's 2027 rate and standard deduction steps are made is not known, so 2026's carry on.",
        &[],
    ),
    warning_sentence(
        "us.nc_rate_after_2026_unsettled",
        "North Carolina's income tax rate from 2027 is not settled, so 2026's rate carries on.",
        &[],
    ),
    warning_sentence(
        "us.nj_basis_not_tracked",
        "New Jersey taxed some retirement contributions when they were made, but withdrawals are taxed here at the \
         federal amounts.",
        &[],
    ),
    warning_sentence(
        "us.nj_exclusion_statute_unread",
        "New Jersey's other retirement income exclusion is worked out as the Division's worksheet gives it; the \
         statute was not read.",
        &[],
    ),
    warning_sentence(
        "us.nj_conversion_excluded",
        "A Roth conversion of someone 62 or over is left out of New Jersey income by the pension exclusion, as the \
         forms allow; no Division statement says so.",
        &[],
    ),
    warning_sentence("us.state_rate_user_entered", "State income tax is worked out at the rate entered.", &[]),
    warning_sentence(
        "us.state_rate_not_entered",
        "No state income tax rate was entered, so state income tax is nil.",
        &[],
    ),
    warning_sentence(
        "us.state_rate_shared_by_states",
        "The one state income tax rate entered is used for every state in the plan that needs one.",
        &[],
    ),
    warning_sentence(
        "us.figure_derived",
        "A figure not yet published for the year was derived, and the run uses the derived value.",
        &[],
    ),
    warning_sentence(
        "us.stub_year_prorated",
        "The plan starts after January, so the first tax year's bands, deductions, thresholds and contribution \
         limits are scaled to the part of the year it covers.",
        &[],
    ),
    warning_sentence(
        "us.year_to_date_ignored",
        "The plan starts in January, so the year-to-date figures entered are not used.",
        &[],
    ),
    warning_sentence("us.year_to_date_over_limit", "Contributions so far this year are over a limit.", &[]),
    warning_sentence(
        "us.year_to_date_contributions_not_asked",
        "Contributions so far this year to a SIMPLE IRA or governmental 457(b) are not asked for, so those limits \
         start the year unused.",
        &[],
    ),
    warning_sentence(
        "us.capital_loss_carry_halved",
        "At the death the survivor keeps half of the capital loss carried forward, and the other half is lost.",
        &[],
    ),
    warning_sentence(
        "us.property_basis_not_stepped_up",
        "At the death the basis of the deceased's share of a property is not reset to its value then, so a later \
         sale's gain may be overstated.",
        &[],
    ),
    warning_sentence(
        "us.dividends_not_modelled",
        "No dividend yield was entered for this brokerage account, so its dividends are taken as nil.",
        &[],
    ),
    warning_sentence(
        "us.rmd_age_1959_unsettled",
        "The age at which required minimum distributions start for someone born in 1959 is unsettled in law.",
        &[],
    ),
    warning_sentence(
        "us.roth_basis_unknown",
        "No basis was entered for this Roth account, so an early withdrawal was treated as earnings.",
        &[],
    ),
    warning_sentence("us.no_survivor", "Someone died with no one left to inherit.", &[]),
    warning_sentence(
        "us.no_cost_basis",
        "No cost basis was entered for a property sold, so its basis was taken as zero, which overstates the gain.",
        &[],
    ),
    warning_sentence(
        "us.rmd_prior_balance_estimated",
        "No balance at 31 December was entered for this account, so its first required distribution is worked out \
         from the balance entered.",
        &[],
    ),
    warning_sentence(
        "us.rmd_joint_table_not_used",
        "The Uniform Lifetime Table is used for this owner, not the Joint and Last Survivor Table for a spouse more \
         than 10 years younger, which gives a smaller distribution.",
        &[],
    ),
    warning_sentence("us.roth_five_year_periods_assumed_met", "The Roth five-year periods are assumed met.", &[]),
    warning_sentence(
        "us.roth_401k_ordering_assumed",
        "This Roth 401(k) withdrawal before 59½ takes basis out first, as for a Roth IRA; the rule for a designated \
         Roth account was not read.",
        &[],
    ),
    warning_sentence(
        "us.hsa_withdrawals_assumed_medical",
        "Every HSA withdrawal is assumed to pay qualified medical expenses, so none is taxed.",
        &[],
    ),
    warning_sentence(
        "us.simple_ira_first_two_years_not_modelled",
        "The higher additional tax in a SIMPLE IRA's first two years of participation, and the bar on converting in \
         them, are not applied.",
        &[],
    ),
    warning_sentence(
        "us.simple_employer_above_statute",
        "This SIMPLE IRA's employer contribution is above the 3% match or 2% non-elective contribution in the \
         statute; it is credited as entered.",
        &[],
    ),
    warning_sentence(
        "us.inherited_as_own_under_59_half",
        "The survivor, under 59½, treats this inherited retirement account as their own, so its withdrawals before \
         59½ bear the 10% additional tax.",
        &[],
    ),
    warning_sentence(
        "us.ira_limit_after_withdrawals",
        "The year's settled income allows less IRA contribution than was made at its start; the contribution is not \
         unwound.",
        &[],
    ),
    warning_sentence(
        "us.pack_maximum_estimated",
        "This account's maximum contribution is estimated without some other planned contributions that share its \
         limit.",
        &[],
    ),
    warning_sentence(
        "us.active_participant_overridden",
        "Money goes into this person's workplace plan this year, so they are taken as an active participant, whatever \
         was entered.",
        &[],
    ),
    warning_sentence(
        "us.social_security_simplified",
        "Social Security is simplified: some of its rules are not modelled.",
        &[],
    ),
    warning_sentence(
        "us.claim_month_assumed",
        "No Social Security claim month was entered, so the claim is taken as made at full retirement age.",
        &[],
    ),
    warning_sentence(
        "us.delayed_credit_rate_assumed",
        "Delayed retirement credits use the rate for people who reached 62 after 2004; the earlier rates were not \
         read.",
        &[],
    ),
    warning_sentence(
        "us.figures_revised",
        "Your value of the figure {figure} for tax year {tax_year} is {yours}. You changed it when the built-in figures \
         were at revision {changed_from_revision}; they are now at revision {revision} and differ from yours.",
        &[
            ("figure", Text),
            ("tax_year", Year),
            ("yours", Exact),
            ("changed_from_revision", Count),
            ("revision", Count),
        ],
    ),
    // The flat test pack's warnings.
    warning_sentence("flat.no_survivor", "Someone died with no one left to inherit.", &[]),
    warning_sentence(
        "flat.property_basis_missing",
        "No cost basis was entered for a property sold, so its gain was not taxed.",
        &[],
    ),
    warning_sentence(
        "flat.figures_revised",
        "Your value of the figure {figure} for tax year {tax_year} is {yours}. You changed it when the built-in figures \
         were at revision {changed_from_revision}; they are now at revision {revision} and differ from yours.",
        &[
            ("figure", Text),
            ("tax_year", Year),
            ("yours", Exact),
            ("changed_from_revision", Count),
            ("revision", Count),
        ],
    ),
];

/// What the sentences need besides a warning's own data, all read through ops: the currency of the household's
/// amounts, the pack's label of each tax year, the names of the household's items and the labels of the pack's
/// targets. What it lacks, a sentence that needs it is not used for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    /// The currency of the household's amounts.
    pub currency: Option<String>,
    /// The pack's label of each tax year, by the year it starts in.
    pub tax_years: BTreeMap<i32, String>,
    /// The name of each person, account, property, debt and other item, by its id.
    pub names: BTreeMap<String, String>,
    /// The English label (the catalogue key) of each of the pack's targets, by its id.
    pub targets: BTreeMap<String, String>,
}

impl Context {
    /// What a projection's result gives: the currency, the labels of its tax years and the people's names.
    pub fn of_output(output: &Output) -> Self {
        let periods = output.periods.iter().map(|p| (p.tax_year, p.label.clone()));
        let figures = output.figures.years.iter().map(|y| (y.tax_year, y.label.clone()));
        Context {
            currency: Some(output.currency.clone()),
            tax_years: periods.chain(figures).collect(),
            names: output.people.iter().map(|p| (p.id.clone(), p.name.clone())).collect(),
            targets: BTreeMap::new(),
        }
    }

    /// What a household gives: its currency and the names of its items.
    pub fn of_household(household: &HouseholdData) -> Self {
        let mut context = Context { currency: Some(household.currency.clone()), ..Context::default() };
        context.add_names(household);
        context
    }

    /// Adds the names of the household's items.
    pub fn add_names(&mut self, household: &HouseholdData) {
        let h = household;
        let named = h.people.iter().map(|p| (&p.id, &p.name)).chain(h.dependants.iter().map(|d| (&d.id, &d.name)));
        let named = named
            .chain(h.accounts.iter().map(|a| (&a.id, &a.name)))
            .chain(h.entitlements.iter().map(|e| (&e.id, &e.name)))
            .chain(h.liabilities.iter().map(|d| (&d.id, &d.name)))
            .chain(h.properties.iter().map(|p| (&p.id, &p.name)));
        self.names.extend(named.map(|(id, name)| (id.clone(), name.clone())));
    }

    /// Adds the labels of the pack's targets.
    pub fn add_targets(&mut self, targets: &[TargetData]) {
        self.targets.extend(targets.iter().map(|t| (t.id.clone(), t.label_key.clone())));
    }
}

/// A warning as the catalogue reads it.
#[derive(Clone, Copy, Debug)]
pub struct Raised<'a> {
    /// Its code.
    pub code: &'a str,
    /// Its data.
    pub data: &'a Value,
    /// The id of the account it concerns, if any.
    pub account: Option<&'a str>,
    /// The names and labels its sentence may need.
    pub context: &'a Context,
}

/// The warning's sentence in the language in use, or `None` when the catalogue has none for it or an argument the
/// sentence needs is missing: the caller then shows the code and the data, as before.
pub fn sentence(raised: &Raised) -> Option<String> {
    let entry = SENTENCES.iter().find(|e| e.code == raised.code && fits(e, raised.data))?;
    let mut filled = Vec::with_capacity(entry.args.len());
    for (name, arg) in entry.args {
        filled.push((*name, written(*arg, name, raised)?));
    }
    let pairs: Vec<(&str, &str)> = filled.iter().map(|(name, value)| (*name, value.as_str())).collect();
    Some(craft::i18n::fmt(tr(entry.english), &pairs))
}

/// A warning in words, as every screen shows it (C8): the sentence is the main text; the details say what it concerns
/// and its stable code, and with no sentence for it, its data.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// The catalogue's sentence, the warning's own English message, or a sentence saying it has none.
    pub sentence: String,
    /// What it concerns, its data where the sentence does not say it, and its code: a line under the sentence.
    pub details: String,
}

impl Said {
    /// The sentence and its details on one line, for a place with room for one: "{sentence} ({details})".
    pub fn line(&self) -> String {
        trf("{sentence} ({details})", &[("sentence", &self.sentence), ("details", &self.details)])
    }
}

/// The warning in words: its sentence from the catalogue, or else `message`, its English message (a translation key),
/// or else a sentence that says why there is neither, with its data in the details. `concerns` are what it concerns,
/// in words, which go in the details before the code.
///
/// A message that is only the code in words, as ops gives a run's warning (`OpWarning::from`), is no message: it is
/// never shown as if it were a sentence (AGENTS.md rule 15).
pub fn said(raised: &Raised, message: Option<&str>, concerns: Vec<String>) -> Said {
    let mut details = concerns;
    let in_words = raised.code.replace('_', " ");
    let message = message.map(str::trim).filter(|m| !m.is_empty() && *m != in_words && *m != raised.code);
    let found = sentence(raised).or_else(|| message.map(tr_text));
    let sentence = found.unwrap_or_else(|| {
        details.extend(data_text(raised.data));
        if SENTENCES.iter().any(|e| e.code == raised.code && fits(e, raised.data)) {
            // The catalogue has its sentence, but a name, tax year or amount it needs could not be read here.
            tr("This warning's description needs details that could not be read here.").to_owned()
        } else {
            tr("There is no description of this warning in this version.").to_owned()
        }
    });
    details.push(trf("code {code}", &[("code", raised.code)]));
    Said { sentence, details: details.join("; ") }
}

/// The data of a warning as `name: value` pieces, names in order; a string on its own is itself.
fn data_text(data: &Value) -> Vec<String> {
    match data {
        Value::Null => Vec::new(),
        // An empty message says nothing, so it is left out rather than shown as an empty piece.
        Value::String(text) if text.is_empty() => Vec::new(),
        Value::Object(map) => map
            .iter()
            .map(|(name, value)| trf("{name}: {value}", &[("name", name), ("value", &value_text(value))]))
            .collect(),
        other => vec![value_text(other)],
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Shows a warning as plain text: its sentence, and its details in a muted line under it.
pub fn show(ui: &mut Ui, said: &Said) {
    Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
        craft::ui::display::Text::new(said.sentence.clone()).show(ui);
        craft::ui::display::Text::new(said.details.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    });
}

/// A warning as a notice: its sentence as the message, and its details in a muted line under it.
pub fn notice(said: &Said) -> Notice<'static> {
    // A notice's message is a caption, so its details line is one too, and no larger than what it belongs to.
    let details = craft::ui::display::Text::new(said.details.clone()).role(TypeRole::Caption).shade(Shade::Muted);
    Notice::new(Tone::Warn, said.sentence.clone()).content(details, |_| ())
}

/// Whether the warning's data has the values `entry.when` asks for.
fn fits(entry: &Sentence, data: &Value) -> bool {
    entry.when.iter().all(|(field, value)| match data.get(field) {
        Some(Value::String(text)) => text == value,
        Some(Value::Bool(b)) => b.to_string() == *value,
        Some(Value::Array(items)) => items.iter().any(|item| item.as_str() == Some(value)),
        _ => false,
    })
}

/// A month given as `{year, month}` or as `YYYY-MM`.
fn month_of(value: &Value) -> Option<Month> {
    match value {
        Value::String(text) => {
            let (year, month) = text.split_once('-')?;
            let month = Month { year: year.parse().ok()?, month: month.parse().ok()? };
            (1..=12).contains(&month.month).then_some(month)
        }
        other => serde_json::from_value(other.clone()).ok(),
    }
}

/// A number in full, with as many decimals as it has.
fn exact(n: f64) -> String {
    let digits = n.to_string().split_once('.').map_or(0, |(_, decimals)| decimals.len());
    decimal(n, digits)
}

/// One argument written as `arg` says, or `None` when the warning lacks it.
fn written(arg: Arg, name: &str, raised: &Raised) -> Option<String> {
    let context = raised.context;
    if arg == Account {
        return raised.account.and_then(|id| context.names.get(id)).cloned();
    }
    let value = raised.data.get(name)?;
    match arg {
        Money => {
            let amount = value.as_f64()?;
            Some(match &context.currency {
                Some(code) => money(code, amount, Style::NoMinor),
                None => decimal(amount, 0),
            })
        }
        Exact => value.as_f64().map(exact),
        Count => Some(integer(value.as_u64()?)),
        Year => context.tax_years.get(&i32::try_from(value.as_i64()?).ok()?).cloned(),
        Arg::Month => month_of(value).map(month_text),
        Text => match value {
            Value::String(text) => Some(text.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        },
        Name => context.names.get(value.as_str()?).cloned(),
        Target => context.targets.get(value.as_str()?).map(|key| tr_text(key)),
        Message => value.as_str().map(tr_text),
        Account => None,
    }
}
