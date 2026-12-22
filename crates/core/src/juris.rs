//! The jurisdiction interface: what a country pack implements, and the types its hooks take and
//! return (docs/07 §6.1, as amended by the seam walk-through, `docs/seam-walkthrough.md`, C1–C9).
//! Seam-owned.
//!
//! **Hooks are pure functions of their arguments (R3).** A hook that changes pack state returns
//! [`PackEffects`] in its result; the core applies them through [`Rules::apply`] as soon as the
//! hook returns, in pipeline order (§7.1), so later hooks in the same period see them. Inside
//! settle, each solver trial works on a scratch copy of the state, and only the final trial's copy
//! is kept (§6.1 "State within a period").

use std::collections::BTreeMap;

use crate::figures::{Citation, FiguresSource, FiguresTimeline};
use crate::income::{Character, IncomeBreakdown, TaxResult};
use crate::issue::{Issue, Warning};
use crate::model::account::Role;
use crate::model::ids::{AccountId, EntitlementId, KindId, MilestoneCode, PersonId, PropertyId, RegionId, TargetId};
use crate::model::plan::Plan;
use crate::model::policy::AnnuityEvent;
use crate::model::price_level::PriceLevel;
use crate::model::stream::CashFlowStream;
use crate::pack_data::{PackData, PackEffects, PackState};
use crate::property::PropertyUse;
use crate::schema::{EntitlementSpec, FieldSet, FieldSpec, KindSpec};
use crate::time::{Date, FiscalYear, YearMonth};
use crate::warning_text::WarningText;

/// A region a pack lists, such as a state or a nation (§6.1). Defined in the seam PR (#23).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct RegionSpec {
    /// The region's code.
    pub id: RegionId,
    /// The translatable label.
    pub label_key: &'static str,
}

/// One argument of a [`Label`] (§6.1 "Milestones", #102). The pack gives the value; whoever shows
/// the label formats it for the locale: a date and an amount of money above all.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub enum LabelArg {
    /// A calendar date.
    Date(Date),
    /// An amount of money, in the plan's currency.
    Money(f64),
    /// A plain number, such as an age.
    Number(f64),
    /// Text, shown as it is.
    Text(String),
}

/// A translatable label with named arguments (#102). `key` is the English catalogue string, the
/// key a translation is found by (R14), with a placeholder such as `{date}` for each argument; a
/// label with no arguments is just its key. Packs never format an argument themselves.
#[derive(serde::Serialize, Clone, Debug, Default, PartialEq)]
pub struct Label {
    /// The English text, with named placeholders.
    pub key: String,
    /// The arguments, by placeholder name.
    pub args: BTreeMap<String, LabelArg>,
}

impl Label {
    /// A label with no arguments.
    pub fn plain(key: impl Into<String>) -> Self {
        Self { key: key.into(), args: BTreeMap::new() }
    }

    /// This label with the argument `name` set to `arg`.
    #[must_use]
    pub fn with(mut self, name: &str, arg: LabelArg) -> Self {
        self.args.insert(name.to_owned(), arg);
        self
    }

    /// `template`, a translation of the key or the key itself, with each placeholder replaced by
    /// `format` of its argument. A placeholder with no argument, and a brace that opens none, are
    /// left as they are.
    pub fn render_with(&self, template: &str, format: impl Fn(&LabelArg) -> String) -> String {
        let mut out = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after = &rest[open + 1..];
            match after.find('}').and_then(|close| self.args.get(&after[..close]).map(|arg| (close, arg))) {
                Some((close, arg)) => {
                    out.push_str(&format(arg));
                    rest = &after[close + 1..];
                }
                None => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// The key with each placeholder replaced by `format` of its argument.
    pub fn render(&self, format: impl Fn(&LabelArg) -> String) -> String {
        self.render_with(&self.key, format)
    }

    /// The English rendering, with no locale: [`LabelArg::plain`] of each argument.
    pub fn english(&self) -> String {
        self.render(LabelArg::plain)
    }
}

impl LabelArg {
    /// The argument with no locale: a date as ISO `yyyy-mm-dd`, a whole number without a
    /// fraction, money to two places, text as it is.
    pub fn plain(&self) -> String {
        match self {
            Self::Date(d) => format!("{:04}-{:02}-{:02}", d.year, d.month, d.day),
            Self::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{n:.0}"),
            Self::Number(n) => n.to_string(),
            Self::Money(m) => format!("{m:.2}"),
            Self::Text(t) => t.clone(),
        }
    }
}

/// A later change to a milestone made by a scheduled change of law (§6.1 "Milestones").
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct MilestoneChange {
    /// The month it changes.
    pub when: YearMonth,
    /// What changes, translatable, with its date as an argument (#102).
    pub label: Label,
}

/// A dated age the law sets for a person, for the timeline (§5.9, §6.1). Information only: the
/// rule it stands for is applied by the hooks.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Milestone {
    /// The person.
    pub who: PersonId,
    /// The pack's code.
    pub code: MilestoneCode,
    /// The month.
    pub when: YearMonth,
    /// What it is, translatable, with any date as an argument (#102); it says when a scheduled
    /// change of law moved it.
    pub label: Label,
    /// The law that sets it.
    pub citation: Citation,
    /// Later changes a scheduled change of law makes, which the milestone pack test checks too.
    pub changes: Vec<MilestoneChange>,
}

/// Whether money can come out of an account this period (§6.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    /// Without penalty.
    Open,
    /// With a penalty at this rate.
    Penalised {
        /// The penalty, as a fraction of the amount withdrawn.
        rate: f64,
    },
    /// Not at all.
    Closed,
}

/// An account's return for the period, for `characterise_growth` (§6.1, §7.1 step 5). Defined in
/// the seam PR (#23).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    /// The period's total return as a rate.
    pub rate: f64,
    /// The same as an amount on the balance at this point in the period.
    pub amount: f64,
}

/// The state the core lends every hook (§6.1).
#[derive(Clone, Copy, Debug)]
pub struct PeriodCtx<'a> {
    /// The period's index.
    pub period: usize,
    /// The fiscal year the period belongs to; keys per-year accumulators in pack state.
    pub tax_year: i32,
    /// The first month of the period.
    pub start: YearMonth,
    /// The month after the period: `[start, end)`.
    pub end: YearMonth,
    /// The share of a full fiscal year; below 1 only for a stub (§7.7).
    pub fraction: f64,
    /// The region in force for this period (§7.7).
    pub region: Option<&'a str>,
    /// The people alive in the period.
    pub alive: &'a [PersonId],
    /// Pack state as it stands at this point in the period.
    pub state: &'a PackState,
}

/// An account as a hook sees it (§6.1).
#[derive(Clone, Copy, Debug)]
pub struct AccountView<'a> {
    /// Its id.
    pub id: &'a AccountId,
    /// Its owner.
    pub owner: &'a PersonId,
    /// Its pack kind.
    pub kind: &'a KindId,
    /// Its role.
    pub role: Role,
    /// The balance at this point in the period.
    pub balance: f64,
    /// The cost basis, where the role has one.
    pub cost_basis: Option<f64>,
    /// Its pack facts.
    pub pack: &'a PackData,
}

/// How an amount is taxed: its parts by person and character (§6.1). A part may be negative only
/// for `RealisedGain` and `PropertyGain`, a loss: `tax` sets it against the same person's gains of
/// the period, and `end_period` records any unused loss to carry forward (C9). The core zeroes any
/// other negative part and raises `negative_income_part` (R5).
#[derive(Clone, Debug, Default)]
pub struct IncomeParts {
    /// The parts.
    pub parts: Vec<(PersonId, Character, f64)>,
    /// Changes to pack state.
    pub effects: PackEffects,
    /// Warnings.
    pub warnings: Vec<Warning>,
}

/// One account's contributions for the period, before the pack's limits and relief (§6.1).
#[derive(Clone, Debug, PartialEq)]
pub struct ContributionRequest {
    /// The account.
    pub account: AccountId,
    /// The employee's gross amount for the period, after event scaling.
    pub employee: f64,
    /// The employer's gross amount for the period, after event scaling.
    pub employer: f64,
    /// The first and last months of the period in which it accrued (C2).
    pub months: (YearMonth, YearMonth),
}

/// What the pack makes of a contribution request (§6.1).
#[derive(Clone, Debug)]
pub struct ContributionResult {
    /// The account.
    pub account: AccountId,
    /// What lands in the account, relief included.
    pub to_pot: f64,
    /// What it costs the member.
    pub cost_to_member: f64,
    /// What was refused, above a limit the pack enforces.
    pub refused: f64,
    /// Changes to pack state.
    pub effects: PackEffects,
    /// Warnings.
    pub warnings: Vec<Warning>,
}

/// A one-time lump sum from an entitlement, such as a defined-benefit commutation (§6.1, C4).
#[derive(Clone, Debug, PartialEq)]
pub struct EntitlementLump {
    /// The entitlement.
    pub entitlement: EntitlementId,
    /// The person paid.
    pub person: PersonId,
    /// The amount.
    pub amount: f64,
    /// The pack's tag for what it is.
    pub tag: &'static str,
}

/// What a plan's entitlements pay, fixed for a whole run (§6.1). Defined in the seam PR (#23).
#[derive(Clone, Debug, Default)]
pub struct EntitlementOutput {
    /// Ordinary streams.
    pub streams: Vec<CashFlowStream>,
    /// One-time lump sums and the month each is paid; taxed in that period through
    /// `characterise_entitlement_lump`.
    pub lumps: Vec<(YearMonth, EntitlementLump)>,
    /// Changes to pack state, applied before the first period.
    pub effects: PackEffects,
    /// Warnings.
    pub warnings: Vec<Warning>,
}

/// What `end_period` returns (§6.1, C2).
#[derive(Clone, Debug, Default)]
pub struct PeriodEnd {
    /// Changes to pack state.
    pub effects: PackEffects,
    /// Warnings.
    pub warnings: Vec<Warning>,
}

/// What happens to one of the deceased's accounts (§6.1, C5, C8).
#[derive(Clone, Debug, PartialEq)]
pub enum Succession {
    /// It stays a separate account, now the survivor's, of this kind.
    Retitle {
        /// The new owner.
        owner: PersonId,
        /// The new kind.
        kind: KindId,
        /// The new pack facts.
        pack: PackData,
        /// `Some` resets the cost basis, as an acquisition at market value on death.
        cost_basis: Option<f64>,
    },
    /// It is added to one of the survivor's accounts, balance and cost basis alike; not a
    /// contribution.
    MoveInto(AccountId),
}

/// What `on_death` returns (§6.1, C5).
#[derive(Clone, Debug, Default)]
pub struct SurvivorChanges {
    /// Every account the deceased owned; a pack test checks none is missing.
    pub accounts: Vec<(AccountId, Succession)>,
    /// Changes to pack state.
    pub effects: PackEffects,
    /// Warnings, including any simplification the pack makes.
    pub warnings: Vec<Warning>,
}

/// A conversion a pack allows: from one kind to another (§7.8).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct ConversionSpec {
    /// The kind the money leaves.
    pub from: KindId,
    /// The kind it enters.
    pub to: KindId,
    /// The translatable name of the panel for it.
    pub label_key: &'static str,
}

/// How an annuity purchase is funded (§7.11).
#[derive(Clone, Debug)]
pub struct AnnuityFunding {
    /// What buys the annuity.
    pub premium: f64,
    /// Tax-free cash taken first, paid into the drawdown order as cash.
    pub tax_free_cash: f64,
    /// What the annuity's income is.
    pub income_character: Character,
    /// Changes to pack state.
    pub effects: PackEffects,
}

/// A property sale, for the pack to tax (§5.7, §6.1). Defined in the seam PR (#23).
#[derive(Clone, Debug, PartialEq)]
pub struct PropertySale {
    /// The property.
    pub property: PropertyId,
    /// Main home or other.
    pub usage: PropertyUse,
    /// Owners' shares.
    pub owners: Vec<(PersonId, f64)>,
    /// The share sold.
    pub share: f64,
    /// The value of the share sold.
    pub proceeds: f64,
    /// Selling costs.
    pub costs: f64,
    /// The cost basis of the whole property, where entered.
    pub cost_basis: Option<f64>,
    /// The property's pack facts, as `Jurisdiction::property_schema` declares them (#104).
    pub pack: PackData,
}

/// Whether a target belongs to a person or the household (§7.4).
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetScope {
    /// Each person has their own.
    Person,
    /// One for the household.
    Household,
}

/// A band or allowance a drawdown phase or conversion may fill (§7.4).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct TargetSpec {
    /// The pack-namespaced id.
    pub id: TargetId,
    /// Whose it is.
    pub scope: TargetScope,
    /// The translatable label.
    pub label_key: &'static str,
}

/// One labelled line of the pack's view of its state, for the tax-year inspector (§6.1 "Pack
/// state"). Defined in the seam PR (#23).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct StateLine {
    /// The translatable label, such as an allowance remaining.
    pub label_key: &'static str,
    /// The person it concerns, if any.
    pub person: Option<PersonId>,
    /// The account it concerns, if any.
    pub account: Option<AccountId>,
    /// The value.
    pub value: f64,
}

/// A country, or a set of rules, RetireCraft can plan for. One static instance per pack (§6.1).
pub trait Jurisdiction: Send + Sync {
    /// The pack's id.
    fn id(&self) -> &'static str;
    /// Its regions; empty if it has none.
    fn regions(&self) -> &[RegionSpec];
    /// The ISO 4217 code of the pack's own currency, which a new household starts in (§11.8,
    /// #401).
    fn currency(&self) -> &'static str;
    /// When its fiscal year starts.
    fn fiscal_year(&self) -> FiscalYear;
    /// The label of the tax year starting in `start_year`.
    fn tax_year_label(&self, start_year: i32) -> String;
    /// Its account kinds and their fields.
    fn kinds(&self) -> &[KindSpec];
    /// Its entitlement kinds.
    fn entitlement_kinds(&self) -> &[EntitlementSpec];
    /// Per-person pack facts (§5.6).
    fn person_fields(&self) -> &FieldSet;
    /// Per-dependant pack facts; empty at 1.0 (§5.8).
    fn dependant_fields(&self) -> &FieldSet;
    /// Per-property pack facts (§5.6, §5.7, #104), declared and checked as an account kind's are:
    /// `validate` and `prepare` read each property's `pack` against them, and the sale hook sees
    /// them on [`PropertySale::pack`]. Empty, the default, for a pack that takes none.
    fn property_schema(&self) -> Vec<FieldSpec> {
        Vec::new()
    }
    /// The bands and allowances a drawdown phase or conversion may fill in the tax year starting
    /// in `tax_year` (§7.4, #106), without a plan, so a form can offer them before a run. The
    /// pack's `Rules::targets` gives the same list, built by the same function. Empty, the
    /// default, for none.
    fn targets(&self, tax_year: i32) -> Vec<TargetSpec> {
        let _ = tax_year;
        Vec::new()
    }
    /// The conversions the pack allows in the tax year starting in `tax_year` (§7.8, #106),
    /// without a plan: the same list as `Rules::conversions`, built by the same function. Empty,
    /// the default, for none.
    fn conversion_pairs(&self, tax_year: i32) -> Vec<ConversionSpec> {
        let _ = tax_year;
        Vec::new()
    }
    /// The English texts of the pack's own warnings (§7.6, #110), from which ops renders each
    /// warning's message and the interface its sentence. A code with no text is said to have no
    /// description. Empty, the default, for none.
    fn warning_texts(&self) -> &'static [WarningText] {
        &[]
    }
    /// The pack's own English name for each account role, shown where accounts are grouped by
    /// role (§6.1, #595, #626). Each is an English key for the translation system. A role the
    /// list leaves out is named by the interface's neutral word. Empty, the default, for none.
    fn role_names(&self) -> &'static [(Role, &'static str)] {
        &[]
    }
    /// Whether an annuity purchase can take its tax-free share first (§7.11, #626), which
    /// `Rules::annuity_purchase` is told by its `tax_free_first` flag. False, the default: ops
    /// refuses a purchase that sets the flag.
    fn annuity_tax_free_share(&self) -> bool {
        false
    }
    /// Dated ages the law sets for each person, for the timeline (§5.9). Pure; reads births and
    /// figures only.
    fn milestones(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Milestone>;
    /// Pack decisions and assumptions on a scenario.
    fn scenario_fields(&self) -> &FieldSet;
    /// Built-in figures and the parser for a user's file.
    fn figures(&self) -> &dyn FiguresSource;
    /// Checks a plan against the pack's rules.
    fn validate(&self, plan: &Plan, figs: &FiguresTimeline) -> Vec<Issue>;
    /// Resolves everything fixed for a whole run (ages, dates, entitlement streams).
    fn prepare(&self, plan: &Plan, figs: &FiguresTimeline, prices: &PriceLevel) -> Result<Box<dyn Rules>, Vec<Issue>>;
}

/// The compiled rules for one plan, called by the core's period pipeline (§6.1, §7.1). One value
/// is shared by every Monte Carlo path, so it holds no per-path state.
pub trait Rules: Send + Sync {
    /// The pack's state at plan start. The core keeps one copy per path.
    fn initial_state(&self) -> PackState;
    /// The only way pack state changes.
    fn apply(&self, state: &mut PackState, effects: &PackEffects);
    /// The pack's labelled view of its state, for each snapshot (§6.1 "Pack state"). Defined in
    /// the seam PR (#23): §6.1 asks for the view but named no hook for it.
    fn state_view(&self, state: &PackState) -> Vec<StateLine>;
    /// Streams and one-time lump sums from entitlements, fixed for the run.
    fn entitlement_streams(&self) -> EntitlementOutput;
    /// Taxes an entitlement's lump sum with the state on the day it is paid (C4, §7.1 step 3).
    fn characterise_entitlement_lump(&self, ctx: &PeriodCtx, lump: &EntitlementLump) -> IncomeParts;
    /// Applies limits, relief and the employer's share (§7.1 step 2). `income` is the period's
    /// income after step 1 (streams, event scaling included), for limits tied to earnings; `accts`
    /// are the accounts the requests name, as they stand now.
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult>;
    /// The member's own maximum for the whole period, for `acct` and its owner, not counting
    /// employer money, for a `PackMaximum` rule (#69); the core prorates it by the share. Pure
    /// (R3). `months` are always the period's first and last months, whichever rules are active.
    /// The core asks only for an account with a `PackMaximum` rule active in the period, and adds
    /// the rule's share of it to the member's amount before the employer match and `contribute`.
    /// The share is 1 for a rule active the whole period, less when the rule covers part of it,
    /// and scaled by any `ScaleContribution` factor; shares of two rules add, so the sum can
    /// exceed 1. Limits that
    /// cover employer money too, and every other limit, stay in `contribute`, which refuses any
    /// excess. `None`, the default, means the pack has no maximum for the account: the core warns
    /// (`contribution.pack_maximum_unsupported`) and the rule contributes nothing.
    fn contribution_maximum(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        let _ = (ctx, income, acct, months);
        None
    }
    /// Withdrawals the law requires this period (§7.1 step 4).
    fn required_withdrawals(&self, ctx: &PeriodCtx, accts: &[AccountView]) -> Vec<(AccountId, f64)>;
    /// Whether money can come out of an account (§7.1 step 6).
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access;
    /// How a withdrawal is taxed (§7.1 step 9).
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts;
    /// How much of an account's return is taxable income this period (§7.1 step 5).
    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts;
    /// The tax on a period's income (§6.2).
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult;
    /// What happens to each of the deceased's accounts, and any change of filing status. Called at
    /// the end of the period of death, after `end_period`, and only while someone survives; its
    /// changes apply from the next period. `accts` are every account at its closing balance, so a
    /// cost basis can be reset to market value (C8) and a `MoveInto` target named.
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges;
    /// Allowed conversions; empty for none (§7.8).
    fn conversions(&self) -> &[ConversionSpec];
    /// How a converted amount is taxed; a refusal names the rule (§7.8).
    fn characterise_conversion(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue>;
    /// Kinds whose money may buy an annuity; empty for none (§7.11).
    fn annuity_sources(&self) -> &[KindId];
    /// How an annuity purchase comes out of an account (§7.11). `annuity` is the event being priced
    /// (the entry in `Plan::annuities`) and `when` the month it is bought, resolved by the core; the
    /// income starts the month after. `amount` is the sum resolved for this purchase, not
    /// `annuity.amount` (#129).
    fn annuity_purchase(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        annuity: &AnnuityEvent,
        when: YearMonth,
        amount: f64,
        tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue>;
    /// Main-residence relief, or a gain for each owner by share (§5.7).
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts;
    /// Bands and allowances a drawdown phase or conversion may fill (§7.4).
    fn targets(&self) -> &[TargetSpec];
    /// How much more `PensionTaxable` income `person` (`None`: the household) can have before
    /// reaching `target`, given `income` so far. Never negative (C3).
    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64;
    /// After charge and grow, with closing balances and the period's settled income: tests that
    /// need the whole year, year-end records, and losses carried forward (C2, C9).
    fn end_period(&self, ctx: &PeriodCtx, accts: &[AccountView], income: &IncomeBreakdown) -> PeriodEnd;
}
