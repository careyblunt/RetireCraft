//! The English text of a warning (docs/07 §7.6, #110): a template with a named argument for each value it shows,
//! filled from the warning's `data`. Seam-owned.
//!
//! The core holds its own codes' texts in [`CORE_WARNING_TEXTS`]; each pack gives its own through
//! [`crate::Jurisdiction::warning_texts`], so adding a country needs no change to the core, ops or the interface
//! (§12.7). `ops` renders a warning's English message from its text; the interface renders it in the language in use,
//! with the English as its translation key (rule 16). No text advises, ranks or recommends (R17): each says what the
//! run did and why.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use TextArg::{Message, Money, Name, Target, Text};

/// How an argument of a text is written.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextArg {
    /// An amount of money, in the household's currency.
    Money,
    /// A number whose unit the data does not give, such as a figure: written in full, never rounded.
    Exact,
    /// A whole number.
    Count,
    /// A tax year, by the year it starts in: written as the pack labels it.
    TaxYear,
    /// A month, `{year, month}` or `YYYY-MM`.
    Month,
    /// Text the data gives as it is to be shown, such as an id the plan names but does not have.
    Text,
    /// The id of a person, account, property, debt or other item of the household: written as its name.
    Name,
    /// The id of a pack's target: written as its label.
    Target,
    /// An English message, which is its own translation key.
    Message,
    /// Not from the data: the account the warning concerns, by its name.
    Account,
}

/// The English text of the warnings of one code, or of those of its warnings whose data has the values `when` gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarningText {
    /// The warning code it is for.
    pub code: &'static str,
    /// Which of the code's warnings it is for: each data field named must have the value given (a boolean as `true`
    /// or `false`; a list must hold it). Empty for all of them.
    pub when: &'static [(&'static str, &'static str)],
    /// The English, which is the translation key, with a `{name}` for each argument.
    pub english: &'static str,
    /// Each argument the English names, and how it is written.
    pub args: &'static [(&'static str, TextArg)],
}

impl WarningText {
    /// The text of every warning of `code`.
    pub const fn new(code: &'static str, english: &'static str, args: &'static [(&'static str, TextArg)]) -> Self {
        WarningText { code, when: &[], english, args }
    }

    /// The text of the warnings of `code` whose data has the values `when` gives.
    pub const fn when(
        code: &'static str,
        when: &'static [(&'static str, &'static str)],
        english: &'static str,
        args: &'static [(&'static str, TextArg)],
    ) -> Self {
        WarningText { code, when, english, args }
    }

    /// Whether a warning with `data` has the values [`WarningText::when`] asks for.
    pub fn fits(&self, data: &Value) -> bool {
        fits(self.when.iter().copied(), data)
    }
}

/// Whether `data` has each `(field, value)` of `when`: a string equal to it, a boolean written as it, or a list that
/// holds it. The one test of a text's `when`, for the core's texts and for a copy read back from ops.
pub fn fits<'a>(mut when: impl Iterator<Item = (&'a str, &'a str)>, data: &Value) -> bool {
    when.all(|(field, value)| match data.get(field) {
        Some(Value::String(text)) => text == value,
        Some(Value::Bool(b)) => b.to_string() == value,
        Some(Value::Array(items)) => items.iter().any(|item| item.as_str() == Some(value)),
        _ => false,
    })
}

/// The texts of the core's own warnings. A code may have several, told apart by `when`; the first that fits is used.
pub const CORE_WARNING_TEXTS: &[WarningText] = &[
    // The core's warnings.
    WarningText::new("depleted", "The savings ran out: spending could not be met in full.", &[]),
    WarningText::new("depleted_with_property", "The savings ran out while property was still held.", &[]),
    WarningText::new("access_penalty_paid", "A withdrawal paid a penalty for early access.", &[]),
    WarningText::new("floor_released", "The balance this account keeps back was released to meet spending.", &[]),
    WarningText::new(
        "drawdown.target_missed",
        "A drawdown phase could not reach its target, {target}.",
        &[("target", Target)],
    ),
    WarningText::new(
        "drawdown.access_never_opens",
        "A drawdown phase waits for a kind of account to open, and in this plan it never does.",
        &[],
    ),
    WarningText::new(
        "drawdown.phase_unresolved",
        "When a drawdown phase starts could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "forced_withdrawal_account_closed",
        "A withdrawal named for this account was not made: the account could not be drawn from then.",
        &[],
    ),
    WarningText::new(
        "contribution.pack_maximum_unsupported",
        "The country pack gives no maximum for this account, so its contribution of the most allowed was left out.",
        &[],
    ),
    WarningText::new("contribution_unknown_account", "A contribution names an account the plan does not have.", &[]),
    WarningText::new(
        "contribution_unresolved",
        "When a contribution to this account starts or ends could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "unknown_account",
        "The plan names an account, {account}, that it does not have.",
        &[("account", Text)],
    ),
    WarningText::new(
        "unknown_property",
        "The plan names a property, {property}, that it does not have.",
        &[("property", Text)],
    ),
    WarningText::new(
        "annuity_source_not_allowed",
        "The country's rules do not allow an annuity to be bought from this account.",
        &[],
    ),
    WarningText::new(
        "annuity.non_finite",
        "An annuity purchase was left out: one of its amounts is not a number.",
        &[],
    ),
    WarningText::new("annuity_refused", "An annuity purchase was refused: {message}", &[("message", Message)]),
    WarningText::new(
        "annuity_unresolved",
        "When an annuity is bought could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new("conversion_not_allowed", "A conversion was left out: the country's rules do not allow it.", &[]),
    WarningText::new("conversion_refused", "A conversion was refused: {message}", &[("message", Message)]),
    WarningText::new(
        "conversion_unresolved",
        "When a conversion runs could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new("purchase_refused", "A purchase was refused: {message}", &[("message", Message)]),
    WarningText::new(
        "stream_unresolved",
        "When an income or expense starts or ends could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "stream_ends_before_start",
        "The income or expense {name} ends before it starts, so it is not paid.",
        &[("name", Text)],
    ),
    WarningText::new(
        "move_unresolved",
        "When a move happens could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "sweep_boundary_unresolved",
        "When surplus income starts to be reinvested could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "spending_rule_until_unresolved",
        "When the spending rule stops could not be worked out: {message}",
        &[("message", Message)],
    ),
    WarningText::new("debt.never_clears", "A debt is never paid off in the plan: {message}", &[("message", Message)]),
    WarningText::new(
        "debt_unscheduled",
        "A debt's payments could not be scheduled: {message}",
        &[("message", Message)],
    ),
    WarningText::new(
        "surplus_ignores_payroll_tax",
        "Surplus income is reinvested from before the first retirement, but the run does not work out taxes taken \
         from pay, so they are not allowed for.",
        &[],
    ),
    WarningText::new("surplus_unallocated", "Surplus income had no account to go into, so it was not reinvested.", &[]),
    WarningText::new(
        "required_withdrawal_unallocated",
        "A required withdrawal not needed for spending had no account to go into, so it was not reinvested.",
        &[],
    ),
    WarningText::new(
        "required_withdrawal_unknown_account",
        "A required withdrawal names an account the plan does not have.",
        &[],
    ),
    WarningText::new(
        "account_no_balance",
        "No balance at or before the plan's start was entered for this account, so it starts empty.",
        &[],
    ),
    WarningText::new(
        "lump_into_wrapper",
        "A one-time contribution into this account does not count against its limits or get relief.",
        &[],
    ),
    WarningText::new(
        "interest_only_balance_due",
        "The balance of the interest-only debt {debt} falls due at its end and is paid then.",
        &[("debt", Name)],
    ),
    WarningText::new(
        "on_death_unknown_kind",
        "At a death this account was to become a kind of account the plan's country does not have.",
        &[],
    ),
    WarningText::new(
        "on_death_unknown_account",
        "At a death this account was to move into {target}, an account the plan does not have.",
        &[("target", Text)],
    ),
    WarningText::new("on_death_account_missing", "At a death the country pack said nothing about this account.", &[]),
    WarningText::when(
        "spending_rule_invalid",
        &[("reason", "values")],
        "The spending rule was not applied: its trigger, release or cut is not valid.",
        &[],
    ),
    WarningText::when(
        "spending_rule_invalid",
        &[("reason", "restore")],
        "The spending rule was not applied: its share restored in each step is not valid.",
        &[],
    ),
    WarningText::when(
        "spending_rule_invalid",
        &[("reason", "release_on_the_wrong_side")],
        "The spending rule was not applied: its release level is on the wrong side of its trigger.",
        &[],
    ),
    WarningText::when(
        "spending_rule_invalid",
        &[("reason", "no_planned_withdrawal_at_reference")],
        "The spending rule was not applied: the plan draws nothing at its reference point to measure the rate against.",
        &[],
    ),
    WarningText::when(
        "spending_rule_invalid",
        &[("reason", "assumption_not_entered")],
        "The spending rule was not applied: an assumption it is measured against is not entered.",
        &[],
    ),
    WarningText::new(
        "spending_rule_nothing_to_cut",
        "The spending rule was not applied: the plan has no discretionary spending to cut.",
        &[],
    ),
    WarningText::new(
        "spending_rule_not_reached",
        "The spending rule was not applied: its reference point comes after the plan ends.",
        &[],
    ),
    WarningText::new(
        "spending_rule_until_before_reference",
        "The spending rule stops before its reference point, so it never applies.",
        &[],
    ),
    WarningText::new("event_before_plan_start", "The event {name} is before the plan starts.", &[("name", Text)]),
    WarningText::new("event_after_plan_end", "The event {name} is after the plan ends.", &[("name", Text)]),
    WarningText::new("event_ends_before_start", "The event {name} ends before it starts.", &[("name", Text)]),
    WarningText::new(
        "event_effects_before_plan_start",
        "The event {name} starts before the plan, so its one-time effects are left out.",
        &[("name", Text)],
    ),
    WarningText::new(
        "dependants_not_in_tax",
        "Tax credits and benefits for children are not modelled, so the dependant {name} changes no tax.",
        &[("name", Text)],
    ),
    WarningText::new(
        "solve.non_finite",
        "A calculation of the country pack gave a value that is not a number, so that trial was left out.",
        &[],
    ),
    WarningText::new(
        "negative_income_part",
        "The country pack gave a negative income amount, {amount}, which was left out.",
        &[("amount", Money)],
    ),
    WarningText::new(
        "solve.penalty_unusable",
        "This account's penalty for early access is not usable, so the account was not drawn from.",
        &[],
    ),
];
