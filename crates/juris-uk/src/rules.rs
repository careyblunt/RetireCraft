//! The UK pack's compiled rules. Access ages follow the milestones (uk.md §3.1, §13.3). Income tax
//! is computed (#75; uk.md §2, §5.2, §16.3, in [`crate::income_tax`]), and so are the pension rules
//! (#76; uk.md §3, §5, §15, in [`crate::pensions`]): tax-free cash within the lump sum allowances,
//! UFPLS and drawdown, the MPAA, relief at source and net pay with their limits, the annual
//! allowance as a warning, and the tax-free cash conversion. #77 adds the State Pension and
//! defined benefit schemes ([`crate::entitlements`], §11, §12), the ISA and Lifetime ISA limits and
//! bonus ([`crate::isas`], §13), what happens on death (§6) and the fill targets
//! ([`crate::targets`], §19), capital gains tax with the cost basis of a general investment
//! account and property sales (§14, in [`crate::income_tax`] and here), and annuity purchase
//! (#112, §3.6). Every hook is a pure function of its arguments (R3).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::model::policy::AnnuityEvent;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackData,
    PackEffects, PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::entitlements::DB_LUMP_SUM;
use crate::income_tax::room_to;
use crate::income_tax::{self, Marriage, MarriageOutcome, PersonIncome, YearFigures};
use crate::isas::{Lifetime, subscribe};
use crate::kinds::{BENEFICIARY_DRAWDOWN, CASH, DC_WORKPLACE, GIA, ISA, LIFETIME_ISA, RELIEF, SCOTLAND, SIPP};
use crate::milestones::{FISCAL, lisa_open_for_period, pension_open, pension_open_for_period};
use crate::pensions::{
    Allowances, AnnualAllowance, Method, PriceFall, buy_annuity, relief_before_75, share_after, share_before,
    tax_free_room, triggers_mpaa, withdraw,
};
use crate::targets::{
    BASIC_RATE_TOP, HIGHER_RATE_TOP, Level, PERSONAL_ALLOWANCE, SCOTTISH_BASIC_TOP, SCOTTISH_HIGHER_TOP,
    SCOTTISH_INTERMEDIATE_TOP, ScottishFill, TAPER_START, TAX_FREE_ONLY, UK_BASIC_RATE_LIMIT, is_scottish,
    rest_of_uk_equivalent,
};

/// One contribution to a defined contribution pension, as accepted (uk.md §15.5): what counts as a
/// money purchase input, and when it accrued (C2).
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    /// The member's gross contribution, relief at source included.
    pub member: f64,
    /// The employer's.
    pub employer: f64,
    /// The first and last months it accrued in.
    pub months: (YearMonth, YearMonth),
    /// Whether the MPAA was applied to it when it was paid; if not, it was paid before the trigger
    /// was known, and `end_period` tests it (uk.md §3.7, §8 S3).
    pub mpaa_tested: bool,
}

/// The pack's state (uk.md §2.1, §3.3, §3.7, §5, §15.5), keyed by tax year where it is yearly so no
/// start-of-year hook is needed (docs/07 §6.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UkState {
    /// Gross relief-at-source contributions given relief, by person and tax year (§5.2).
    pub ras_gross: BTreeMap<(PersonId, i32), f64>,
    /// Net pay contributions given relief, taken off earnings in `tax`, by person and tax year
    /// (§5.3).
    pub net_pay: BTreeMap<(PersonId, i32), f64>,
    /// Gross member contributions given relief by either method, by person and tax year (§15.1).
    pub relieved: BTreeMap<(PersonId, i32), f64>,
    /// Money purchase inputs, by person and tax year (§15.5).
    pub inputs: BTreeMap<(PersonId, i32), Vec<Input>>,
    /// Lump sum allowance used, by person: lifetime, never reset (§3.3).
    pub lsa_used: BTreeMap<PersonId, f64>,
    /// Lump sum and death benefit allowance used, by person (§3.3).
    pub lsdba_used: BTreeMap<PersonId, f64>,
    /// The month each person first accessed a pension flexibly (§3.7).
    pub mpaa_triggered: BTreeMap<PersonId, YearMonth>,
    /// The share of each pension's balance in drawdown (§3.2; seam walk-through S4).
    pub drawdown_share: BTreeMap<AccountId, f64>,
    /// Subscriptions to all of a person's ISAs, Lifetime ISA before the bonus included, by person
    /// and tax year (§13.1, §13.2).
    pub isa_subscribed: BTreeMap<(PersonId, i32), f64>,
    /// Lifetime ISA subscriptions, by person and tax year (§13.3).
    pub lisa_subscribed: BTreeMap<(PersonId, i32), f64>,
    /// Taxable pension income each person has drawn in the latest period: the period's index and
    /// the amount (§19 `uk.tax_free_only`).
    pub pension_taxable_drawn: BTreeMap<PersonId, (usize, f64)>,
    /// Net capital losses carried forward, by person (§14.1, §8 S13).
    pub cgt_losses: BTreeMap<PersonId, f64>,
}

/// Changes to [`UkState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UkEffects {
    /// Gross relief-at-source contributions to add, by person and tax year.
    pub ras_gross: Vec<(PersonId, i32, f64)>,
    /// Net pay contributions to add, by person and tax year.
    pub net_pay: Vec<(PersonId, i32, f64)>,
    /// Relieved contributions to add, by person and tax year.
    pub relieved: Vec<(PersonId, i32, f64)>,
    /// Money purchase inputs to record.
    pub inputs: Vec<(PersonId, i32, Input)>,
    /// Lump sum allowance to add to what is used.
    pub lsa_used: Vec<(PersonId, f64)>,
    /// Lump sum and death benefit allowance to add to what is used.
    pub lsdba_used: Vec<(PersonId, f64)>,
    /// A first flexible access; the earliest month is kept.
    pub mpaa_triggered: Vec<(PersonId, YearMonth)>,
    /// New drawdown shares, replacing the old.
    pub drawdown_share: Vec<(AccountId, f64)>,
    /// ISA subscriptions to add, by person and tax year.
    pub isa_subscribed: Vec<(PersonId, i32, f64)>,
    /// Lifetime ISA subscriptions to add, by person and tax year.
    pub lisa_subscribed: Vec<(PersonId, i32, f64)>,
    /// Taxable pension income drawn, by person, in the period with this index.
    pub pension_taxable_drawn: Vec<(PersonId, usize, f64)>,
    /// Capital losses carried forward to add, by person; negative where losses brought forward
    /// were used.
    pub cgt_losses: Vec<(PersonId, f64)>,
}

/// What the pack reads about a defined contribution pension, fixed for the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PensionAccount {
    /// How money comes out (uk.md §3.5).
    pub method: Method,
    /// The share of the balance in drawdown at the start (§3.2): the amount entered over the
    /// balance observed.
    pub drawdown_share: f64,
    /// How far a price-linked annuity bought from this pension can fall, where entered: the
    /// account's `annuity_fall` (uk.md §3.6). With an annuity's escalation it decides whether
    /// buying it is a first flexible access (§3.7).
    pub annuity_fall: Option<PriceFall>,
}

/// What a general investment account pays out each year, as shares of its value: the scenario's
/// assumption (uk.md §14.2). A yield not entered is nil.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GiaYields {
    /// Paid as dividends.
    pub dividend: f64,
    /// Paid as interest.
    pub interest: f64,
}

/// Facts about the household that the tax rules read, fixed for the run.
#[derive(Clone, Debug, Default)]
pub struct People {
    /// Each person's date of birth.
    pub births: BTreeMap<PersonId, Date>,
    /// The month each person is assumed to die (docs/07 §5.9).
    pub deaths: BTreeMap<PersonId, YearMonth>,
    /// A Marriage Allowance election: who gives, who receives (uk.md §16.3).
    pub marriage: Option<(PersonId, PersonId)>,
    /// The month each person retires (docs/07 §5.2). It sets a withdrawal's MPAA trigger month (seam
    /// walk-through decision 4): the retirement month if it falls inside the period, otherwise the
    /// period's first month.
    pub retirements: BTreeMap<PersonId, YearMonth>,
    /// Lump sum allowance each person had used at the start (uk.md §3.3): the amount entered, plus
    /// the standard transitional deduction for benefits taken before 6 April 2024.
    pub lsa_used: BTreeMap<PersonId, f64>,
    /// Lump sum and death benefit allowance used at the start, the same way.
    pub lsdba_used: BTreeMap<PersonId, f64>,
    /// The month each person first accessed a pension flexibly, where entered (uk.md §3.7).
    pub mpaa_triggered: BTreeMap<PersonId, YearMonth>,
    /// People with a defined benefit entitlement, whose inputs the annual allowance test ignores
    /// (uk.md §15.5).
    pub db_members: BTreeSet<PersonId>,
}

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct UkRules {
    book: Book,
    people: People,
    /// The defined contribution pensions by account.
    accounts: BTreeMap<AccountId, PensionAccount>,
    /// The yields of the general investment accounts (uk.md §14.2).
    gia_yields: BTreeMap<AccountId, GiaYields>,
    /// The entitlements' streams and lump sums (uk.md §11, §12), with the warnings raised once for
    /// the run: what the pack does not compute.
    entitlements: EntitlementOutput,
    conversions: Vec<ConversionSpec>,
    /// The kinds whose money may buy an annuity (uk.md §3.6).
    annuity_sources: Vec<KindId>,
    targets: Vec<TargetSpec>,
    /// The plan's phases and conversions that fill a Scottish target (uk.md §19).
    scottish_fills: Vec<ScottishFill>,
}

/// Below half a penny, the two readings of s.192(4) give the same tax (uk.md §9 Q5).
const UNSETTLED_EPS: f64 = 0.005;

/// The one conversion pair (docs/07 §7.8; seam walk-through S2): tax-free cash from a workplace
/// pension or SIPP into cash savings.
pub(crate) fn conversion_pairs() -> Vec<ConversionSpec> {
    [DC_WORKPLACE, SIPP]
        .into_iter()
        .map(|from| ConversionSpec { from: from.to_owned(), to: CASH.to_owned(), label_key: "Take tax-free cash" })
        .collect()
}

/// Whether an account is a defined contribution pension the pension rules apply to (uk.md §3).
fn is_dc(acct: &AccountView) -> bool {
    matches!(acct.kind.as_str(), DC_WORKPLACE | SIPP)
}

/// A person's income of one character this period, if finite and positive.
fn of(income: &IncomeBreakdown, person: &PersonId, character: &Character) -> f64 {
    income
        .by_person
        .get(person)
        .and_then(|m| m.get(character))
        .copied()
        .filter(|a| a.is_finite())
        .unwrap_or(0.0)
        .max(0.0)
}

/// What one person's recorded inputs count against the MPAA once it applies from `trigger`
/// (uk.md §3.7: only the months from the trigger month on), split into those tested when paid and
/// not.
fn counted(inputs: &[Input], trigger: YearMonth) -> (f64, f64) {
    inputs.iter().fold((0.0, 0.0), |(tested, untested), i| {
        let c = share_after(i.months, trigger) * (i.member + i.employer);
        if i.mpaa_tested { (tested + c, untested) } else { (tested, untested + c) }
    })
}

fn at(ctx: &PeriodCtx, code: &'static str, person: &PersonId, account: Option<&AccountId>, data: Value) -> Warning {
    Warning { code, period: Some(ctx.period), person: Some(person.clone()), account: account.cloned(), data }
}

fn warning(code: &'static str, person: Option<PersonId>, data: Value) -> Warning {
    Warning { code, period: None, person, account: None, data }
}

fn parts_for(owner: &PersonId, pairs: &[(Character, f64)]) -> IncomeParts {
    IncomeParts {
        parts: pairs.iter().filter(|(_, a)| *a != 0.0).map(|(c, a)| (owner.clone(), c.clone(), *a)).collect(),
        ..IncomeParts::default()
    }
}

fn issue(code: &str, message: &str) -> Issue {
    Issue { code: format!("uk.{code}"), path: String::new(), message: message.to_owned(), citation: None }
}

/// Whether a relief-at-source scheme takes this account's contributions (uk.md §5.1): a SIPP always,
/// a workplace pension unless its relief field says net pay. Not entered, the plan assumes relief
/// at source, the stated default (§23.1), and the run says so.
fn relief_at_source(acct: &AccountView) -> bool {
    match acct.kind.as_str() {
        SIPP => true,
        DC_WORKPLACE => acct.pack.0.get(RELIEF).and_then(Value::as_str) != Some("net_pay"),
        _ => false,
    }
}

/// One person's income for the year by component (uk.md §2.4, §2.11 step 1), with their gains
/// and losses netted, which income tax leaves to capital gains tax (§14.1).
fn components(parts: Option<&BTreeMap<Character, f64>>) -> PersonIncome {
    let mut income = PersonIncome::default();
    // The core hands finite amounts; anything else is left out rather than spread through the
    // computation (R9).
    for (character, amount) in parts.into_iter().flatten().filter(|(_, a)| a.is_finite()) {
        let slot = match character {
            Character::Earnings
            | Character::StatePension
            | Character::DefinedBenefit
            | Character::Annuity
            | Character::PensionTaxable
            | Character::Other(_) => &mut income.nsnd,
            Character::Rental => &mut income.property,
            Character::Interest => &mut income.savings,
            Character::Dividends => &mut income.dividends,
            Character::RealisedGain | Character::PropertyGain => &mut income.gains,
            // Not income (uk.md §2.4).
            Character::PensionTaxFree | Character::TaxFree | Character::Windfall => continue,
        };
        *slot += amount;
    }
    income
}

/// A period's household, as the income tax computation takes it.
struct Year {
    people: Vec<PersonId>,
    incomes: Vec<PersonIncome>,
    /// Net pay contributions taken off each person's earnings (uk.md §5.3).
    net_pay: Vec<f64>,
    figures: YearFigures,
    marriage: Option<Marriage>,
}

impl UkRules {
    /// Rules from the run's figures, the household's facts, the defined contribution pensions and
    /// the entitlements' output, whose warnings include the run-level ones.
    pub fn new(
        book: Book,
        people: People,
        accounts: BTreeMap<AccountId, PensionAccount>,
        gia_yields: BTreeMap<AccountId, GiaYields>,
        entitlements: EntitlementOutput,
        scottish_fills: Vec<ScottishFill>,
    ) -> Self {
        Self {
            book,
            people,
            accounts,
            gia_yields,
            entitlements,
            conversions: conversion_pairs(),
            annuity_sources: [DC_WORKPLACE, SIPP].into_iter().map(str::to_owned).collect(),
            targets: crate::targets::specs(),
            scottish_fills,
        }
    }

    /// Figure `id` in the period's tax year, unscaled.
    fn figure(&self, ctx: &PeriodCtx, id: &str) -> f64 {
        self.book.get(ctx.tax_year, id).unwrap_or(0.0)
    }

    /// An amount figure scaled for a stub period (docs/07 §7.7), as `YearFigures` scales the bands.
    fn limit(&self, ctx: &PeriodCtx, id: &str) -> f64 {
        let scale = if ctx.fraction > 0.0 && ctx.fraction < 1.0 { ctx.fraction } else { 1.0 };
        self.figure(ctx, id) * scale
    }

    /// The allowances `person` has left (uk.md §3.3): lifetime amounts, not scaled.
    fn left(&self, ctx: &PeriodCtx, person: &PersonId) -> Allowances {
        let state = ctx.state.get::<UkState>();
        let used = |map: Option<&BTreeMap<PersonId, f64>>| map.and_then(|m| m.get(person)).copied().unwrap_or(0.0);
        Allowances {
            lsa: (self.figure(ctx, "lump_sum_allowance") - used(state.map(|s| &s.lsa_used))).max(0.0),
            lsdba: (self.figure(ctx, "lump_sum_and_death_benefit_allowance") - used(state.map(|s| &s.lsdba_used)))
                .max(0.0),
        }
    }

    /// The share of an account's balance in drawdown now.
    fn share(&self, ctx: &PeriodCtx, account: &AccountId) -> f64 {
        ctx.state.get::<UkState>().and_then(|s| s.drawdown_share.get(account)).copied().unwrap_or(0.0)
    }

    /// Whether the owner may take new benefits this period: the normal minimum pension age is met
    /// for the whole period (uk.md §1, §3.1).
    fn new_access(&self, ctx: &PeriodCtx, owner: &PersonId) -> bool {
        self.people.births.get(owner).is_none_or(|birth| pension_open_for_period(*birth, ctx.start, &self.book))
    }

    /// Whether the owner had reached the normal minimum pension age in force at the end of some
    /// earlier tax year (uk.md §3.1, §9 Q7): funds designated then keep paying when the age rises.
    fn had_access(&self, ctx: &PeriodCtx, owner: &PersonId) -> bool {
        let Some(birth) = self.people.births.get(owner) else { return false };
        // The rise in law is two years; ten looks well past it.
        (1..=10).any(|k| {
            pension_open(*birth, FISCAL.start_of(ctx.tax_year.saturating_sub(k - 1)).add_months(-1), &self.book)
        })
    }

    /// The month a withdrawal's first flexible access in this period is taken to happen (seam
    /// walk-through decision 4): the owner's retirement month if it falls inside the period, else
    /// its first. An annuity purchase has its own month (`annuity_purchase`).
    fn trigger_month(&self, ctx: &PeriodCtx, owner: &PersonId) -> YearMonth {
        match self.people.retirements.get(owner) {
            Some(r) if *r > ctx.start && *r < ctx.end => *r,
            _ => ctx.start,
        }
    }

    /// The relief-at-source rate: the basic rate, or the Scottish basic rate for a Scottish
    /// taxpayer (uk.md §5.2, s.192(1A)); Welsh rates are the rest of the UK's (§2.6).
    fn relief_rate(&self, ctx: &PeriodCtx) -> f64 {
        if ctx.region == Some(SCOTLAND) {
            self.figure(ctx, "scottish_basic_rate")
        } else {
            self.figure(ctx, "basic_rate")
        }
    }

    /// The most gross member contribution that still gets relief this tax year: relevant UK
    /// earnings or, at relief at source, the basic amount if higher (uk.md §15.1, s.190), less
    /// what has already had relief.
    fn relief_room(&self, ctx: &PeriodCtx, owner: &PersonId, earnings: f64, net_pay: bool, extra: f64) -> f64 {
        let limit = if net_pay { earnings } else { earnings.max(self.limit(ctx, "relief_basic_amount")) };
        let used = ctx.state.get::<UkState>().and_then(|s| s.relieved.get(&(owner.clone(), ctx.tax_year))).copied();
        (limit - used.unwrap_or(0.0) - extra).max(0.0)
    }

    /// The MPAA still unused this tax year once it applies, before this call's inputs (uk.md §3.7,
    /// §15.3).
    fn mpaa_room(&self, ctx: &PeriodCtx, owner: &PersonId, trigger: YearMonth) -> f64 {
        let inputs = ctx.state.get::<UkState>().and_then(|s| s.inputs.get(&(owner.clone(), ctx.tax_year)));
        let (tested, untested) = counted(inputs.map_or(&[][..], Vec::as_slice), trigger);
        self.limit(ctx, "money_purchase_annual_allowance") - tested - untested
    }

    /// Everyone with income or alive in the period, their income by component, the year's figures
    /// and any Marriage Allowance election in force.
    fn year(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> Year {
        let ids: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let people: Vec<PersonId> = ids.into_iter().cloned().collect();
        let state = ctx.state.get::<UkState>();
        let mut net_pay = Vec::with_capacity(people.len());
        let incomes = people
            .iter()
            .map(|p| {
                let mut inc = components(income.by_person.get(p));
                inc.losses_brought_forward = state.and_then(|s| s.cgt_losses.get(p)).copied().unwrap_or(0.0);
                let key = (p.clone(), ctx.tax_year);
                inc.ras_gross = state.and_then(|s| s.ras_gross.get(&key)).copied().unwrap_or(0.0);
                // uk.md §5.3, §2.11 step 1: net pay contributions come off earnings before tax.
                let deducted = state
                    .and_then(|s| s.net_pay.get(&key))
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(0.0, of(income, p, &Character::Earnings));
                inc.nsnd -= deducted;
                net_pay.push(deducted);
                inc
            })
            .collect();
        // uk.md §2.2, §2.7: the region in force for the period decides Scottish rates.
        let figures = YearFigures::new(&self.book, ctx.tax_year, ctx.fraction, ctx.region == Some(SCOTLAND));
        // uk.md §16.3: the election holds while both are alive; it lapses after the receiver's death.
        let marriage = self.people.marriage.as_ref().and_then(|(giver, receiver)| {
            let alive = |p: &PersonId| ctx.alive.contains(p);
            if !alive(giver) || !alive(receiver) {
                return None;
            }
            let index = |p: &PersonId| people.iter().position(|q| q == p);
            let receiver_dies = self.people.deaths.get(receiver).is_some_and(|m| *m >= ctx.start && *m < ctx.end);
            Some(Marriage { giver: index(giver)?, receiver: index(receiver)?, receiver_dies })
        });
        Year { people, incomes, net_pay, figures, marriage }
    }

    /// A withdrawal from a workplace pension or SIPP (uk.md §3.4, §3.5, §3.7): its tax-free and
    /// taxable parts, the allowances it uses, the drawdown share after it, and the MPAA trigger.
    fn pension_withdrawal(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
        let share = self.share(ctx, acct.id);
        let left = self.left(ctx, owner);
        let method = self.accounts.get(acct.id).map(|a| a.method).unwrap_or_default();
        let split = withdraw(method, gross, acct.balance, share, left, self.new_access(ctx, owner));
        let mut parts = parts_for(
            owner,
            &[(Character::PensionTaxFree, split.tax_free), (Character::PensionTaxable, split.taxable)],
        );
        let mut fx = UkEffects::default();
        if split.tax_free > 0.0 {
            // §3.3: the tax-free part uses both allowances.
            fx.lsa_used.push((owner.clone(), split.tax_free));
            fx.lsdba_used.push((owner.clone(), split.tax_free));
        }
        fx.drawdown_share.push((acct.id.clone(), split.share_after(acct.balance, share, gross)));
        fx.pension_taxable_drawn.push((owner.clone(), ctx.period, split.taxable));
        // §3.7: a UFPLS, or income from a flexi-access drawdown fund, is a first flexible access;
        // a PCLS alone is not (§3.4).
        let triggered = ctx.state.get::<UkState>().is_some_and(|s| s.mpaa_triggered.contains_key(owner));
        if (split.ufpls || split.drawdown_income) && !triggered {
            fx.mpaa_triggered.push((owner.clone(), self.trigger_month(ctx, owner)));
        }
        parts.effects = PackEffects::new(fx);
        if split.capped > 1e-9 {
            parts.warnings.push(at(
                ctx,
                "uk.lump_sum_allowance_reached",
                owner,
                Some(acct.id),
                json!({ "allowance": left.binding(), "withheld": split.capped }),
            ));
        }
        if split.beyond_fund > 1e-9 {
            // §9 Q7: only funds already in drawdown keep paying before 57; the rest is taken as
            // taxable income, which the law would not allow.
            parts.warnings.push(at(
                ctx,
                "uk.withdrawal_beyond_drawdown_fund",
                owner,
                Some(acct.id),
                json!({ "beyond": split.beyond_fund }),
            ));
        }
        parts
    }

    /// One contribution to a workplace pension or SIPP (uk.md §3.7, §5, §15): credited in full,
    /// with a warning once inputs pass the MPAA; relief at source or net pay within relievable earnings and before 75; and
    /// the inputs recorded for the annual allowance test.
    fn pension_contribution(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        r: &ContributionRequest,
        this_call: &mut BTreeMap<PersonId, (f64, f64)>,
    ) -> ContributionResult {
        let owner = acct.owner;
        let state = ctx.state.get::<UkState>();
        let asked = r.employee.max(0.0);
        let employer = r.employer.max(0.0);
        let earnings = of(income, owner, &Character::Earnings);
        let (relieved_before, mpaa_before) = this_call.get(owner).copied().unwrap_or((0.0, 0.0));
        let mut warnings = Vec::new();

        // §3.7, §15.3, §15.5: once the MPAA applies, money purchase inputs after the trigger are
        // tested against £10,000 a year. Above it the contribution is still credited and the pack
        // warns; the charge itself is not modelled. So the employer's match follows the member's
        // contribution as accepted, which is all of it (#50).
        let (member, employer_paid) = (asked, employer);
        let trigger = state.and_then(|s| s.mpaa_triggered.get(owner)).copied();
        let counted_now = trigger.map_or(0.0, |t| share_after(r.months, t) * (member + employer_paid));
        if let Some(t) = trigger {
            let limit = self.limit(ctx, "money_purchase_annual_allowance");
            let after = limit - (self.mpaa_room(ctx, owner, t) - mpaa_before) + counted_now;
            if counted_now > 0.0 && after > limit + 1e-9 {
                warnings.push(at(
                    ctx,
                    "uk.mpaa_exceeded",
                    owner,
                    Some(acct.id),
                    json!({ "inputs_after_trigger": after, "allowance": limit, "over_by": after - limit }),
                ));
            }
        }

        // §15.1: relief on the member's contributions before 75, up to relievable earnings.
        let net_pay = !relief_at_source(acct);
        let before_75 = self
            .people
            .births
            .get(owner)
            .and_then(|b| b.month_reaching_age(75))
            .map_or(1.0, |m| share_before(r.months, m));
        let room = self.relief_room(ctx, owner, earnings, net_pay, relieved_before);
        let relief = relief_before_75(member, room, before_75);
        let given = relief.given;
        if relief.after_75 > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.no_relief_after_75",
                owner,
                Some(acct.id),
                json!({ "unrelieved": relief.after_75 }),
            ));
        }
        if relief.over_limit > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.relief_limit_exceeded",
                owner,
                Some(acct.id),
                json!({ "unrelieved": relief.over_limit, "relievable": room, "earnings": earnings }),
            ));
        }
        this_call.insert(owner.clone(), (relieved_before + given, mpaa_before + counted_now));

        let year = ctx.tax_year;
        let mut fx = UkEffects::default();
        let cost = if net_pay {
            // §5.3: relief comes through the earnings taken off before tax.
            fx.net_pay.push((owner.clone(), year, given));
            member
        } else {
            // §5.2: the member pays the relieved part net of the relevant rate; the scheme claims
            // the rest. The relieved gross extends the bands and reduces adjusted net income.
            fx.ras_gross.push((owner.clone(), year, given));
            member - self.relief_rate(ctx) * given
        };
        fx.relieved.push((owner.clone(), year, given));
        fx.inputs.push((
            owner.clone(),
            year,
            Input { member, employer: employer_paid, months: r.months, mpaa_tested: trigger.is_some() },
        ));
        let to_pot = member + employer_paid;
        // §3.2: contributions go into uncrystallised funds.
        let share = self.share(ctx, acct.id);
        if share > 0.0 && acct.balance + to_pot > 0.0 {
            fx.drawdown_share.push((
                acct.id.clone(),
                (share * acct.balance.max(0.0) / (acct.balance.max(0.0) + to_pot)).clamp(0.0, 1.0),
            ));
        }
        ContributionResult {
            account: r.account.clone(),
            to_pot,
            cost_to_member: cost.max(0.0),
            refused: 0.0,
            effects: PackEffects::new(fx),
            warnings,
        }
    }

    /// The tests that need the whole year (docs/07 §6.1 `end_period`; seam walk-through S3, S14):
    /// a first flexible access this period; the MPAA in its trigger year, for inputs paid before
    /// the trigger was known (uk.md §3.7, §15.3); and the annual allowance with its taper, which
    /// needs the year's settled income (§15.2). Each is a warning: the annual allowance charge is
    /// not modelled (§15.5), and carry-forward of unused allowance is not either (§15.4).
    fn pension_tests(&self, ctx: &PeriodCtx, year: &Year) -> Vec<Warning> {
        let Some(state) = ctx.state.get::<UkState>() else { return Vec::new() };
        let mut out = Vec::new();
        let none = Vec::new();
        for (i, person) in year.people.iter().enumerate() {
            let key = (person.clone(), ctx.tax_year);
            let inputs = state.inputs.get(&key).unwrap_or(&none);
            if let Some(t) = state.mpaa_triggered.get(person).copied() {
                if t >= ctx.start && t < ctx.end && self.people.mpaa_triggered.get(person) != Some(&t) {
                    out.push(at(ctx, "uk.mpaa_triggered", person, None, json!({ "month": t })));
                }
                let (tested, untested) = counted(inputs, t);
                let limit = self.limit(ctx, "money_purchase_annual_allowance");
                if untested > 1e-9 && tested + untested > limit + 1e-9 {
                    out.push(at(
                        ctx,
                        "uk.mpaa_exceeded",
                        person,
                        None,
                        json!({ "inputs_after_trigger": tested + untested, "allowance": limit,
                                "over_by": tested + untested - limit }),
                    ));
                }
            }
            let (member, employer) = inputs.iter().fold((0.0, 0.0), |(m, e), x| (m + x.member, e + x.employer));
            let total = member + employer;
            if total <= 0.0 {
                continue;
            }
            // §15.2: net income here is the taxable components after net pay (§2.11 step 2).
            let Some(inc) = year.incomes.get(i) else { continue };
            let net_income = inc.nsnd + inc.property + inc.savings + inc.dividends;
            let net_pay = year.net_pay.get(i).copied().unwrap_or(0.0);
            // Threshold income: net income less gross relief-at-source contributions (s.228ZA(5)).
            let threshold = net_income - inc.ras_gross;
            // Adjusted income: net income, plus net pay relief, plus all inputs, less the member's
            // own contributions, which leaves the employer's in (s.228ZA(4); §9 Q33).
            let adjusted = net_income + net_pay + employer;
            let aa = AnnualAllowance {
                allowance: self.limit(ctx, "annual_allowance"),
                adjusted_limit: self.limit(ctx, "taper_adjusted_income_limit"),
                threshold_limit: self.limit(ctx, "taper_threshold_income_limit"),
                minimum: self.limit(ctx, "tapered_annual_allowance_minimum"),
            };
            let (allowance, tapered) = aa.for_income(adjusted, threshold);
            if total > allowance + 1e-9 {
                out.push(at(
                    ctx,
                    "uk.annual_allowance_exceeded",
                    person,
                    None,
                    json!({
                        "inputs": total,
                        "allowance": allowance,
                        "tapered": tapered,
                        "over_by": total - allowance,
                        "carry_forward_not_modelled": true,
                        "defined_benefit_inputs_ignored": self.people.db_members.contains(person),
                    }),
                ));
            }
        }
        out
    }

    /// The overall ISA limit left for `owner` this tax year, and the Lifetime ISA limit left,
    /// before this call's earlier requests (uk.md §13.1-§13.3).
    fn isa_rooms(&self, ctx: &PeriodCtx, owner: &PersonId) -> (f64, f64) {
        let state = ctx.state.get::<UkState>();
        let key = (owner.clone(), ctx.tax_year);
        let used = |m: Option<&BTreeMap<(PersonId, i32), f64>>| m.and_then(|m| m.get(&key)).copied().unwrap_or(0.0);
        (
            (self.limit(ctx, "isa_subscription_limit") - used(state.map(|s| &s.isa_subscribed))).max(0.0),
            (self.limit(ctx, "lifetime_isa_subscription_limit") - used(state.map(|s| &s.lisa_subscribed))).max(0.0),
        )
    }

    /// The share of `months` before the owner's 50th birthday: a Lifetime ISA takes no
    /// subscription after it (uk.md §13.3 [S92]).
    fn before_50(&self, owner: &PersonId, months: (YearMonth, YearMonth)) -> f64 {
        self.people.births.get(owner).and_then(|b| b.month_reaching_age(50)).map_or(1.0, |m| share_before(months, m))
    }

    /// One subscription to an ISA or a Lifetime ISA (uk.md §13.1-§13.3): within the overall
    /// £20,000 for all of the owner's ISAs and, for a Lifetime ISA, its £4,000 and nothing after
    /// the 50th birthday, with the 25% bonus on what it takes. uk.md §13.2 "Model at 1.0": an
    /// excess is reduced with a warning, so it is refused, the member's part last.
    fn isa_contribution(
        &self,
        ctx: &PeriodCtx,
        acct: &AccountView,
        r: &ContributionRequest,
        this_call: &mut BTreeMap<PersonId, (f64, f64)>,
    ) -> ContributionResult {
        let owner = acct.owner;
        let lifetime = acct.kind.as_str() == LIFETIME_ISA;
        let (isa_before, lisa_before) = this_call.get(owner).copied().unwrap_or((0.0, 0.0));
        let (isa_room, lisa_room) = self.isa_rooms(ctx, owner);
        let member = r.employee.max(0.0);
        let employer = r.employer.max(0.0);
        let asked = member + employer;
        let sub = subscribe(
            asked,
            isa_room - isa_before,
            lifetime.then(|| Lifetime {
                room: lisa_room - lisa_before,
                before_50: self.before_50(owner, r.months),
                bonus_rate: self.figure(ctx, "lifetime_isa_bonus_rate"),
            }),
        );
        this_call.insert(
            owner.clone(),
            (isa_before + sub.accepted, lisa_before + if lifetime { sub.accepted } else { 0.0 }),
        );
        let mut warnings = Vec::new();
        if sub.after_50 > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.lifetime_isa_after_50",
                owner,
                Some(acct.id),
                json!({ "refused": sub.after_50 }),
            ));
        }
        if sub.over_limit > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.isa_subscription_limit_exceeded",
                owner,
                Some(acct.id),
                json!({
                    "asked": asked,
                    "accepted": sub.accepted,
                    "refused": sub.over_limit,
                    "isa_limit_left": isa_room - isa_before,
                    "lifetime_isa_limit_left": if lifetime { Some(lisa_room - lisa_before) } else { None },
                }),
            ));
        }
        let year = ctx.tax_year;
        let mut fx = UkEffects::default();
        if sub.accepted > 0.0 {
            fx.isa_subscribed.push((owner.clone(), year, sub.accepted));
            if lifetime {
                fx.lisa_subscribed.push((owner.clone(), year, sub.accepted));
            }
        }
        // The employer's money is refused first, so the member keeps as much of their own as fits.
        let member_paid = member.min(sub.accepted);
        ContributionResult {
            account: r.account.clone(),
            // §13.3: the bonus is credited in the period of the subscription.
            to_pot: sub.accepted + sub.bonus,
            cost_to_member: member_paid,
            refused: sub.refused(),
            effects: PackEffects::new(fx),
            warnings,
        }
    }

    /// How old the deceased was at death against 75 (uk.md §6.1): under 75 if they died before the
    /// month of their 75th birthday (§1 point 3, §9 Q11: an age is reached in the birthday month).
    fn died_under_75(&self, ctx: &PeriodCtx, who: &PersonId) -> bool {
        let died = self.people.deaths.get(who).copied().unwrap_or_else(|| ctx.end.add_months(-1));
        self.people.births.get(who).and_then(|b| b.month_reaching_age(75)).is_none_or(|m75| died < m75)
    }

    /// uk.md §19: a warning for each Scottish target that may be filled in a period outside
    /// Scotland, naming the rest-of-UK target it holds at, or saying it is paused.
    fn scottish_target_warnings(&self, ctx: &PeriodCtx) -> Vec<Warning> {
        if ctx.region == Some(SCOTLAND) {
            return Vec::new();
        }
        self.scottish_fills
            .iter()
            .filter(|f| is_scottish(&f.target) && f.overlaps(ctx.start, ctx.end))
            .map(|f| {
                let held_at = rest_of_uk_equivalent(&f.target).flatten();
                Warning {
                    code: "uk.scottish_target_outside_scotland",
                    period: Some(ctx.period),
                    person: f.person.clone(),
                    account: None,
                    data: json!({ "target": f.target, "held_at": held_at, "paused": held_at.is_none() }),
                }
            })
            .collect()
    }

    /// The level a target sets on a person's income this period (uk.md §19): the allowance, a
    /// limit on taxable income above it, or adjusted net income for the taper. `None` for
    /// `uk.tax_free_only`, which is not a level, and for a Scottish target with no
    /// rest-of-UK equivalent outside Scotland, which is paused.
    fn target_level(&self, ctx: &PeriodCtx, target: &str) -> Option<Level> {
        let scottish = ctx.region == Some(SCOTLAND);
        // uk.md §19: outside Scotland a Scottish target holds at its rest-of-UK equivalent, or
        // is paused (no room) where there is none.
        let target = match rest_of_uk_equivalent(target) {
            Some(equivalent) if !scottish => equivalent?,
            _ => target,
        };
        let limit = |id: &str| self.limit(ctx, id);
        let above = match target {
            PERSONAL_ALLOWANCE => return Some(Level::Allowance),
            // The Scottish basic band runs to where the intermediate rate starts (§2.7).
            BASIC_RATE_TOP if scottish => limit("scottish_intermediate_threshold"),
            BASIC_RATE_TOP | UK_BASIC_RATE_LIMIT => limit("basic_rate_limit"),
            // Where the top rate (Scotland) or the additional rate starts.
            HIGHER_RATE_TOP if scottish => limit("scottish_top_threshold"),
            HIGHER_RATE_TOP => limit("higher_rate_limit"),
            SCOTTISH_BASIC_TOP => limit("scottish_intermediate_threshold"),
            SCOTTISH_INTERMEDIATE_TOP => limit("scottish_higher_threshold"),
            SCOTTISH_HIGHER_TOP => limit("scottish_advanced_threshold"),
            TAPER_START => return Some(Level::AdjustedNetIncome(limit("taper_threshold"))),
            _ => return None,
        };
        Some(Level::AboveAllowance(above))
    }
}

impl Rules for UkRules {
    /// The allowances used and the MPAA trigger from the person form (uk.md §3.3, §3.7), and each
    /// pension's share in drawdown from the amount entered (§3.2; seam walk-through S4).
    fn initial_state(&self) -> PackState {
        PackState::new(UkState {
            lsa_used: self.people.lsa_used.clone(),
            lsdba_used: self.people.lsdba_used.clone(),
            mpaa_triggered: self.people.mpaa_triggered.clone(),
            drawdown_share: self
                .accounts
                .iter()
                .filter(|(_, a)| a.drawdown_share > 0.0)
                .map(|(id, a)| (id.clone(), a.drawdown_share))
                .collect(),
            ..UkState::default()
        })
    }

    fn apply(&self, state: &mut PackState, effects: &PackEffects) {
        let (Some(state), Some(effects)) = (state.get_mut::<UkState>(), effects.get::<UkEffects>()) else { return };
        let add = |map: &mut BTreeMap<(PersonId, i32), f64>, items: &[(PersonId, i32, f64)]| {
            for (person, year, amount) in items {
                *map.entry((person.clone(), *year)).or_insert(0.0) += amount;
            }
        };
        add(&mut state.ras_gross, &effects.ras_gross);
        add(&mut state.net_pay, &effects.net_pay);
        add(&mut state.relieved, &effects.relieved);
        for (person, year, input) in &effects.inputs {
            state.inputs.entry((person.clone(), *year)).or_default().push(input.clone());
        }
        for (person, amount) in &effects.lsa_used {
            *state.lsa_used.entry(person.clone()).or_insert(0.0) += amount;
        }
        for (person, amount) in &effects.lsdba_used {
            *state.lsdba_used.entry(person.clone()).or_insert(0.0) += amount;
        }
        for (person, month) in &effects.mpaa_triggered {
            let entry = state.mpaa_triggered.entry(person.clone()).or_insert(*month);
            *entry = (*entry).min(*month);
        }
        for (account, share) in &effects.drawdown_share {
            state.drawdown_share.insert(account.clone(), *share);
        }
        add(&mut state.isa_subscribed, &effects.isa_subscribed);
        add(&mut state.lisa_subscribed, &effects.lisa_subscribed);
        for (person, delta) in &effects.cgt_losses {
            let kept = (state.cgt_losses.get(person).copied().unwrap_or(0.0) + delta).max(0.0);
            if kept > 1e-9 {
                state.cgt_losses.insert(person.clone(), kept);
            } else {
                state.cgt_losses.remove(person);
            }
        }
        for (person, period, amount) in &effects.pension_taxable_drawn {
            let entry = state.pension_taxable_drawn.entry(person.clone()).or_insert((*period, 0.0));
            if entry.0 != *period {
                *entry = (*period, 0.0);
            }
            entry.1 += amount;
        }
    }

    /// Each person's lump sum allowances remaining (uk.md §3.3) and each pension's share in
    /// drawdown (§3.2), for the tax-year inspector.
    fn state_view(&self, state: &PackState) -> Vec<StateLine> {
        let Some(state) = state.get::<UkState>() else { return Vec::new() };
        // Lifetime allowances, not indexed (§3.3): the first year's figure holds for every year.
        let total = |id: &str| self.book.get(i32::MIN, id).unwrap_or(0.0);
        let mut lines = Vec::new();
        for person in self.people.births.keys() {
            let used = |m: &BTreeMap<PersonId, f64>| m.get(person).copied().unwrap_or(0.0);
            lines.push(StateLine {
                label_key: "Lump sum allowance remaining",
                person: Some(person.clone()),
                account: None,
                value: (total("lump_sum_allowance") - used(&state.lsa_used)).max(0.0),
            });
            lines.push(StateLine {
                label_key: "Lump sum and death benefit allowance remaining",
                person: Some(person.clone()),
                account: None,
                value: (total("lump_sum_and_death_benefit_allowance") - used(&state.lsdba_used)).max(0.0),
            });
        }
        for (person, loss) in state.cgt_losses.iter().filter(|(_, loss)| **loss > 0.0) {
            lines.push(StateLine {
                label_key: "Capital losses carried forward",
                person: Some(person.clone()),
                account: None,
                value: *loss,
            });
        }
        for (account, share) in state.drawdown_share.iter().filter(|(_, share)| **share > 0.0) {
            lines.push(StateLine {
                label_key: "Share of the pension in drawdown",
                person: None,
                account: Some(account.clone()),
                value: *share,
            });
        }
        lines
    }

    /// The State Pension and defined benefit streams, and DB lump sums, worked out in `prepare`
    /// (uk.md §11, §12; [`crate::entitlements`]), with the run-level warnings: what the pack does not
    /// compute.
    fn entitlement_streams(&self) -> EntitlementOutput {
        self.entitlements.clone()
    }

    /// A DB commutation lump sum (uk.md §12.4) is a PCLS: tax-free within the lump sum allowance
    /// and the lump sum and death benefit allowance left on the day it is paid (§3.3; seam
    /// walk-through C4), using both. The amount was already held to the applicable amount; any
    /// part above what the allowances leave is taxed at the member's marginal rate (§3.3
    /// "Excess"), with a warning that names the allowance. It does not trigger the MPAA (§12.4).
    fn characterise_entitlement_lump(&self, ctx: &PeriodCtx, lump: &EntitlementLump) -> IncomeParts {
        let person = &lump.person;
        let amount = if lump.amount.is_finite() { lump.amount.max(0.0) } else { 0.0 };
        if lump.tag != DB_LUMP_SUM {
            return parts_for(person, &[(Character::PensionTaxable, amount)]);
        }
        let left = self.left(ctx, person);
        let tax_free = amount.min(left.cap());
        let taxable = amount - tax_free;
        let mut parts =
            parts_for(person, &[(Character::PensionTaxFree, tax_free), (Character::PensionTaxable, taxable)]);
        if tax_free > 0.0 {
            parts.effects = PackEffects::new(UkEffects {
                lsa_used: vec![(person.clone(), tax_free)],
                lsdba_used: vec![(person.clone(), tax_free)],
                ..UkEffects::default()
            });
        }
        if taxable > 1e-9 {
            parts.warnings.push(at(
                ctx,
                "uk.lump_sum_allowance_reached",
                person,
                None,
                json!({ "allowance": left.binding(), "withheld": taxable, "entitlement": lump.entitlement }),
            ));
        }
        parts
    }

    /// A workplace pension or SIPP applies the pension rules (uk.md §3.7, §5, §15; see
    /// [`UkRules::pension_contribution`]); an ISA or Lifetime ISA its limits and bonus (§13; see
    /// [`UkRules::isa_contribution`]). Cash savings and a general investment account have no
    /// limits and take what is asked.
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        // Relief given and MPAA inputs counted by earlier requests of this call, per person, and
        // ISA subscriptions the same way.
        let mut this_call = BTreeMap::new();
        let mut isa_call = BTreeMap::new();
        req.iter()
            .map(|r| match accts.iter().find(|a| *a.id == r.account) {
                Some(acct) if is_dc(acct) => self.pension_contribution(ctx, income, acct, r, &mut this_call),
                Some(acct) if matches!(acct.kind.as_str(), ISA | LIFETIME_ISA) => {
                    self.isa_contribution(ctx, acct, r, &mut isa_call)
                }
                _ => {
                    let employee = r.employee.max(0.0);
                    ContributionResult {
                        account: r.account.clone(),
                        to_pot: employee + r.employer.max(0.0),
                        cost_to_member: employee,
                        refused: 0.0,
                        effects: PackEffects::none(),
                        warnings: Vec::new(),
                    }
                }
            })
            .collect()
    }

    /// The most a member can pay into a workplace pension or SIPP this period with relief: their
    /// relievable earnings left (uk.md §15.1), the whole year's limit while any month of the period
    /// is before the month of the 75th birthday and nil otherwise, and within the MPAA once it
    /// applies (§3.7). Employer money is
    /// left to `contribute`. For an ISA, the overall limit left this tax year (§13.1); for a
    /// Lifetime ISA, the lower of that and its own limit left, and nil once the whole period is
    /// after the 50th birthday (§13.3). Cash and a general investment account have no maximum.
    fn contribution_maximum(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        let owner = acct.owner;
        match acct.kind.as_str() {
            ISA => return Some(self.isa_rooms(ctx, owner).0),
            LIFETIME_ISA => {
                let (isa, lisa) = self.isa_rooms(ctx, owner);
                return Some(if self.before_50(owner, months) > 0.0 { isa.min(lisa) } else { 0.0 });
            }
            _ if !is_dc(acct) => return None,
            _ => {}
        }
        let before_75 = self
            .people
            .births
            .get(owner)
            .and_then(|b| b.month_reaching_age(75))
            .map_or(1.0, |m| share_before(months, m));
        if before_75 <= 0.0 {
            return Some(0.0);
        }
        let earnings = of(income, owner, &Character::Earnings);
        let room = self.relief_room(ctx, owner, earnings, !relief_at_source(acct), 0.0);
        let mut most = room;
        if let Some(t) = ctx.state.get::<UkState>().and_then(|s| s.mpaa_triggered.get(owner)).copied() {
            let counts = share_after(months, t);
            if counts > 0.0 {
                most = most.min((self.mpaa_room(ctx, owner, t) / counts).max(0.0));
            }
        }
        Some(most)
    }

    /// The UK has no required withdrawals.
    fn required_withdrawals(&self, _ctx: &PeriodCtx, _accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        Vec::new()
    }

    /// Access is open for a period only if it is open for the whole period (uk.md §1): decided
    /// on the day the period starts. A workplace pension or SIPP is closed until the owner has
    /// reached the normal minimum pension age in force for the period, and closes again when that
    /// age rises (uk.md §3.1, Appendix E case 8). A Lifetime ISA withdrawal bears the withdrawal
    /// charge until a period that starts on or after the 60th birthday (uk.md §13.3). While the
    /// age is not met but was before it rose, a pension with funds already in drawdown stays open:
    /// those funds keep paying, and `characterise` takes nothing new from it (§9 Q7).
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        let Some(birth) = self.people.births.get(acct.owner).copied() else { return Access::Open };
        match acct.kind.as_str() {
            DC_WORKPLACE | SIPP => {
                if pension_open_for_period(birth, ctx.start, &self.book)
                    || (self.share(ctx, acct.id) > 0.0 && self.had_access(ctx, acct.owner))
                {
                    Access::Open
                } else {
                    Access::Closed
                }
            }
            LIFETIME_ISA if !lisa_open_for_period(birth, ctx.start) => {
                Access::Penalised { rate: self.book.get(ctx.tax_year, "lifetime_isa_withdrawal_charge").unwrap_or(0.0) }
            }
            _ => Access::Open,
        }
    }

    /// A workplace pension or SIPP withdrawal is UFPLS or drawdown, tax-free cash and taxable
    /// pension income (uk.md §3.4, §3.5; see [`UkRules::pension_withdrawal`]). A beneficiary's
    /// drawdown from a member who died under 75 is tax-free, otherwise taxable, and never triggers
    /// the MPAA (§6.2, §3.7). An ISA or cash withdrawal is not income (§13.1, §16.1). A general
    /// investment account's withdrawal realises a gain at average cost (§14.2): X × (1 − B/V);
    /// with no basis it is taken as nil, so the whole withdrawal is gain, and the pack warns
    /// (`uk.gia_basis_taken_as_nil`), as for a property sale (uk.md §14.2, Orchestrator ruling on #130).
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
        match acct.role {
            Role::PreTaxPension if is_dc(acct) => self.pension_withdrawal(ctx, acct, gross),
            Role::PreTaxPension => {
                let tax_free = acct.kind.as_str() == BENEFICIARY_DRAWDOWN
                    && acct.pack.0.get("tax_free").and_then(Value::as_bool) == Some(true);
                let character = if tax_free { Character::TaxFree } else { Character::PensionTaxable };
                let mut parts = parts_for(owner, &[(character, gross)]);
                if !tax_free {
                    parts.effects = PackEffects::new(UkEffects {
                        pension_taxable_drawn: vec![(owner.clone(), ctx.period, gross.max(0.0))],
                        ..UkEffects::default()
                    });
                }
                parts
            }
            Role::Taxable => {
                let gain_share = match acct.cost_basis {
                    Some(basis) if acct.balance > 0.0 => 1.0 - basis / acct.balance,
                    Some(_) => 0.0,
                    // uk.md §14.2: a missing basis is nil, which can overstate the gain but never
                    // understates the tax.
                    None => 1.0,
                };
                let gain = gross * gain_share.min(1.0);
                // On a loss the gain is negative; the part paid back tax-free is never more than
                // what was withdrawn.
                let mut parts = parts_for(
                    owner,
                    &[(Character::RealisedGain, gain), (Character::TaxFree, (gross - gain).clamp(0.0, gross.max(0.0)))],
                );
                // No basis: taken as nil, and said, as for a property sale.
                if acct.cost_basis.is_none() && gross > 0.0 {
                    parts.warnings.push(Warning {
                        period: Some(ctx.period),
                        account: Some(acct.id.clone()),
                        ..warning(
                            "uk.gia_basis_taken_as_nil",
                            Some(owner.clone()),
                            json!({ "gain_treated_as_whole": gross }),
                        )
                    });
                }
                parts
            }
            _ => parts_for(owner, &[(Character::TaxFree, gross)]),
        }
    }

    /// A cash account's return is interest, savings income of its owner (uk.md §16.1). ISA and
    /// Lifetime ISA growth is free of tax (§13.1) and a pension's is not income while invested
    /// (§16.1). A general investment account pays its value times the scenario's dividend yield
    /// as dividend income and times its interest yield as savings income, each for the period's
    /// share of the year, to its owner (§14.2; a joint account is two accounts, §6). A yield not
    /// entered is nil, and `run_warnings` names the account. The core adds what is taxed now to
    /// the cost basis, so it is not taxed again as a gain on a sale.
    fn characterise_growth(&self, ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        match acct.role {
            Role::Cash if growth.amount > 0.0 => parts_for(acct.owner, &[(Character::Interest, growth.amount)]),
            Role::Taxable if acct.kind.as_str() == GIA => {
                let yields = self.gia_yields.get(acct.id).copied().unwrap_or_default();
                let share = if ctx.fraction.is_finite() && ctx.fraction > 0.0 { ctx.fraction.min(1.0) } else { 1.0 };
                let value = acct.balance.max(0.0) * share;
                parts_for(
                    acct.owner,
                    &[(Character::Dividends, value * yields.dividend), (Character::Interest, value * yields.interest)],
                )
            }
            _ => IncomeParts::default(),
        }
    }

    /// Income tax for each person (uk.md §2.11), in lines band by band with the allowance, its
    /// taper and any Marriage Allowance shown; each person's margin on their next pound of pension
    /// income, which in the taper is 1.5 times the band rate (§2.5). Capital gains tax comes after
    /// income tax, on each person's gains net of losses, with the exempt amount and any losses
    /// brought forward (§14.1, §14.4); the margin counts the move of gains from the lower rate to
    /// the higher that a pound of pension income can cause.
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let year = self.year(ctx, income);
        let household = income_tax::household(&year.figures, &year.incomes, year.marriage);
        let mut result = TaxResult { total: household.total.v.max(0.0), ..TaxResult::default() };
        for (i, (person, tax)) in year.people.iter().zip(&household.people).enumerate() {
            // uk.md §5.3: net pay contributions taken off earnings before tax.
            if let Some(deducted) = year.net_pay.get(i).copied().filter(|d| *d > 0.0) {
                result.lines.push(TaxLine {
                    label_key: "Net pay pension contributions taken off earnings",
                    person: Some(person.clone()),
                    base: deducted,
                    amount: 0.0,
                });
            }
            for line in &tax.lines {
                result.lines.push(TaxLine {
                    label_key: line.label,
                    person: Some(person.clone()),
                    base: line.base,
                    amount: line.amount,
                });
            }
            let (marginal_rate, next_threshold) = income_tax::margin(&year.figures, &year.incomes, year.marriage, i);
            result.margins.insert(person.clone(), Margin { marginal_rate, next_threshold });
        }
        result
    }

    /// What passes to the survivor (uk.md §6.4). A pension, the deceased's own or one they had
    /// inherited, becomes the survivor's beneficiary's drawdown fund: its withdrawals tax-free when
    /// the deceased died under 75, taxable as the survivor's pension income from 75, and never a
    /// trigger of the MPAA (§6.1, §6.2; §9 Q15). It is drawdown, not a lump sum death benefit, so
    /// no lump sum and death benefit allowance is tested (§6.2: a beneficiary's drawdown under 75
    /// is tax-free [S61; S65]). An ISA or Lifetime ISA passes into the survivor's first ISA, or
    /// becomes one, as an additional permitted subscription that uses none of the survivor's own
    /// limit and bears no Lifetime ISA charge (§6.3, §13.3 [S93]); the continuing-account phase
    /// and the time limits are not modelled (§6.4, §10). Cash passes as it is. A general investment
    /// account stays a separate account, now the survivor's, with its cost basis reset to its
    /// value at death (§14.2, §8 S12). The State Pension stops at death (§11.7), and a DB
    /// pension's survivor fraction is its stream's (§12.6).
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let Some(survivor) = ctx.alive.iter().find(|p| *p != who) else { return SurvivorChanges::default() };
        let tax_free = self.died_under_75(ctx, who);
        let survivor_isa = accts.iter().find(|a| a.owner == survivor && a.kind.as_str() == ISA).map(|a| a.id.clone());
        let mut fx = UkEffects::default();
        // uk.md §14.1: the deceased's unused losses lapse; they don't pass to the survivor.
        if let Some(lost) = ctx.state.get::<UkState>().and_then(|s| s.cgt_losses.get(who)).copied() {
            fx.cgt_losses.push((who.clone(), -lost));
        }
        let mut isa_passed = 0.0;
        let accounts = accts
            .iter()
            .filter(|a| a.owner == who)
            .map(|a| {
                let retitle = |kind: &str, pack: PackData| Succession::Retitle {
                    owner: survivor.clone(),
                    kind: kind.to_owned(),
                    pack,
                    cost_basis: None,
                };
                let succession = match a.kind.as_str() {
                    DC_WORKPLACE | SIPP | BENEFICIARY_DRAWDOWN => {
                        // The whole fund is now in the beneficiary's drawdown (§6.2).
                        fx.drawdown_share.push((a.id.clone(), 0.0));
                        retitle(BENEFICIARY_DRAWDOWN, PackData(json!({ "tax_free": tax_free })))
                    }
                    ISA | LIFETIME_ISA => {
                        isa_passed += a.balance.max(0.0);
                        match &survivor_isa {
                            Some(target) => Succession::MoveInto(target.clone()),
                            None => retitle(ISA, PackData(json!({}))),
                        }
                    }
                    GIA => {
                        // uk.md §14.2 [S107 s.62(1)]: the survivor acquires it at its market value
                        // at death, so the cost basis is reset to the balance (§8 S12, C8). A
                        // `MoveInto` would add the two bases, which is not that.
                        Succession::Retitle {
                            owner: survivor.clone(),
                            kind: GIA.to_owned(),
                            pack: a.pack.clone(),
                            cost_basis: Some(a.balance.max(0.0)),
                        }
                    }
                    kind => retitle(kind, a.pack.clone()),
                };
                (a.id.clone(), succession)
            })
            .collect();
        let mut warnings = Vec::new();
        if isa_passed > 0.0 {
            warnings.push(at(
                ctx,
                "uk.isa_passed_as_additional_subscription",
                survivor,
                None,
                json!({ "from": who, "additional_permitted_subscription": isa_passed }),
            ));
        }
        SurvivorChanges { accounts, effects: PackEffects::new(fx), warnings }
    }

    /// One pair: tax-free cash from a workplace pension or SIPP into cash savings (docs/07 §7.8;
    /// seam walk-through S2).
    fn conversions(&self) -> &[ConversionSpec] {
        &self.conversions
    }

    /// The amount is tax-free cash, a PCLS (uk.md §3.4): `PensionTaxFree`, using both lump sum
    /// allowances (§3.3), designating three times it to drawdown, and not a trigger of the MPAA
    /// (§3.7). Refused before the normal minimum pension age (§3.1) and above a quarter of the
    /// uncrystallised funds or the allowances left (§3.4; docs/07 §7.8).
    fn characterise_conversion(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue> {
        if !is_dc(from) || to.role != Role::Cash {
            return Err(issue(
                "conversion_not_allowed",
                "Tax-free cash can only be taken from a workplace pension or SIPP into cash savings",
            ));
        }
        let owner = from.owner;
        if !self.new_access(ctx, owner) {
            return Err(issue(
                "tax_free_cash_before_minimum_pension_age",
                "Tax-free cash can't be taken before the normal minimum pension age",
            ));
        }
        let share = self.share(ctx, from.id);
        let room = tax_free_room(from.balance, share, self.left(ctx, owner));
        let amount = amount.max(0.0);
        if amount > room * (1.0 + 1e-9) + 1e-6 {
            return Err(Issue {
                code: "uk.tax_free_cash_above_limit".to_owned(),
                path: String::new(),
                message: format!(
                    "The tax-free cash asked for is more than the {room:.2} the pension and the lump sum allowances \
                     allow"
                ),
                citation: None,
            });
        }
        let balance = from.balance.max(0.0);
        let left = balance - amount;
        let new_share = if left > 1e-9 { ((share * balance + 3.0 * amount) / left).clamp(0.0, 1.0) } else { 0.0 };
        let mut parts = parts_for(owner, &[(Character::PensionTaxFree, amount)]);
        parts.effects = PackEffects::new(UkEffects {
            lsa_used: vec![(owner.clone(), amount)],
            lsdba_used: vec![(owner.clone(), amount)],
            drawdown_share: vec![(from.id.clone(), new_share)],
            ..UkEffects::default()
        });
        Ok(parts)
    }

    /// A workplace pension or SIPP can buy a lifetime annuity (uk.md §3.6).
    fn annuity_sources(&self) -> &[KindId] {
        &self.annuity_sources
    }

    /// Buying a lifetime annuity (uk.md §3.6): tax-free cash first when asked, a quarter of the
    /// uncrystallised part within the allowances left, and the rest is the premium. The annuity's
    /// income is pension income (`Character::Annuity`, §2.4). Buying one that can fall by more
    /// than the retail prices index allows is a first flexible access and triggers the MPAA; a
    /// level or rising one does not, nor a price-linked one that never falls or falls no more than
    /// RPI (§3.6, §3.7, §9 Q10). The split is by the crystallised share, so the share is unchanged.
    fn annuity_purchase(
        &self,
        ctx: &PeriodCtx,
        from: &AccountView,
        annuity: &AnnuityEvent,
        when: YearMonth,
        amount: f64,
        tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        let owner = from.owner;
        // uk.md §3.1: no benefit before the normal minimum pension age, by the same test as
        // `access` (which keeps funds already in drawdown open, §9 Q7).
        if self.access(ctx, from) != Access::Open {
            return Err(issue(
                "annuity_before_minimum_pension_age",
                "A pension cannot buy an annuity before the normal minimum pension age",
            ));
        }
        let left = self.left(ctx, owner);
        let share = self.share(ctx, from.id);
        // uk.md §3.1, §9 Q7: while new access is closed only funds already in drawdown may pay, so
        // asking for more than that is refused, not shrunk.
        if !self.new_access(ctx, owner) && amount > share * from.balance.max(0.0) + 1e-6 {
            return Err(issue(
                "annuity_before_minimum_pension_age",
                "Only funds already in drawdown can buy an annuity before the normal minimum pension age",
            ));
        }
        let p = buy_annuity(amount, from.balance, share, left, tax_free_first, self.new_access(ctx, owner));
        let mut fx = UkEffects::default();
        if p.tax_free > 0.0 {
            // §3.3: the tax-free part uses both allowances.
            fx.lsa_used.push((owner.clone(), p.tax_free));
            fx.lsdba_used.push((owner.clone(), p.tax_free));
        }
        // uk.md §3.6: the whole pot bought leaves nothing in drawdown, as for a withdrawal.
        if amount >= from.balance - 1e-9 {
            fx.drawdown_share.push((from.id.clone(), 0.0));
        }
        // uk.md §3.6, §3.7 [S55 item 6; S56 item 5]: only an annuity whose income can fall is a
        // first flexible access, immediately before its first payment. The income starts the month
        // after purchase (docs/07 §7.11 step 3), so the MPAA applies from that month's tax year, and
        // in it only inputs from that month on count (§3.7, §15.3; #348). An earlier trigger is kept.
        let fall = self.accounts.get(from.id).and_then(|a| a.annuity_fall);
        if triggers_mpaa(annuity.escalation, fall) {
            fx.mpaa_triggered.push((owner.clone(), when.add_months(1)));
        }
        Ok(AnnuityFunding {
            premium: p.premium,
            tax_free_cash: p.tax_free,
            income_character: Character::Annuity,
            effects: PackEffects::new(fx),
        })
    }

    /// A main home has full private residence relief (uk.md §14.3). Another property's gain for
    /// each owner with share s is s × (proceeds − costs − share sold × basis); with no basis it is
    /// taken as nil, so the whole of the proceeds less costs is gain, and the pack warns (uk.md
    /// §14.3, Orchestrator ruling on #130).
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        if sale.usage == PropertyUse::MainHome {
            return IncomeParts::default();
        }
        let warnings = if sale.cost_basis.is_none() {
            vec![Warning {
                period: Some(ctx.period),
                ..warning(
                    "uk.property_basis_taken_as_nil",
                    None,
                    json!({ "property": sale.property, "gain_treated_as_whole": sale.proceeds - sale.costs }),
                )
            }]
        } else {
            Vec::new()
        };
        let basis = sale.cost_basis.unwrap_or(0.0);
        let gain = sale.proceeds - sale.costs - basis * sale.share;
        // uk.md §14.3, §6.4: the share of an owner who has died passed to the survivor, who is
        // taxed on it with their own, with one exempt amount.
        let mut owners: Vec<(PersonId, f64)> = Vec::new();
        let mut inherited = 0.0;
        for (p, share) in &sale.owners {
            if ctx.alive.contains(p) || ctx.alive.is_empty() {
                owners.push((p.clone(), *share));
            } else {
                inherited += share;
            }
        }
        if inherited != 0.0
            && let Some(survivor) = ctx.alive.first()
        {
            match owners.iter_mut().find(|(p, _)| p == survivor) {
                Some((_, share)) => *share += inherited,
                None => owners.push((survivor.clone(), inherited)),
            }
        }
        IncomeParts {
            parts: owners.iter().map(|(p, share)| (p.clone(), Character::PropertyGain, gain * share)).collect(),
            warnings,
            ..IncomeParts::default()
        }
    }

    /// The targets of uk.md §19, each a person's ([`crate::targets`]).
    fn targets(&self) -> &[TargetSpec] {
        &self.targets
    }

    /// How much more pension income `person` can have before reaching `target` (uk.md §19): the
    /// level on their NSND income less what they have now, solved through the taper (§2.5), with
    /// their gross relief-at-source contributions extending the limits and lowering adjusted net
    /// income (§5.2) and any Marriage Allowance they transfer lowering their allowance (§16.3).
    /// `uk.tax_free_only` is the tax-free cash the lump sum allowances leave (§3.3, §3.4) until a
    /// withdrawal this period has paid taxable pension income, when it is nil: a drawdown pays its
    /// tax-free cash first, so the first taxable pound marks the end of it. Every target is a
    /// person's; asked for the household, there is no room.
    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64 {
        let Some(person) = person else { return 0.0 };
        if target.as_str() == TAX_FREE_ONLY {
            let drawn = ctx
                .state
                .get::<UkState>()
                .and_then(|s| s.pension_taxable_drawn.get(person))
                .filter(|(period, _)| *period == ctx.period)
                .map_or(0.0, |(_, amount)| *amount);
            return if drawn > 1e-9 { 0.0 } else { self.left(ctx, person).cap() };
        }
        let Some(level) = self.target_level(ctx, target) else { return 0.0 };
        let year = self.year(ctx, income);
        let Some(i) = year.people.iter().position(|p| p == person) else { return 0.0 };
        let Some(inc) = year.incomes.get(i) else { return 0.0 };
        // The Marriage Allowance the person transfers this year, as the tax computes it.
        let household = income_tax::household(&year.figures, &year.incomes, year.marriage);
        let transferred = household.people.get(i).map_or(0.0, |t| t.marriage_transferred);
        room_to(&year.figures, inc, transferred, level)
    }

    /// The cliffs of the period's settled income (docs/07 §6.3), each with the amount by which
    /// income crossed it: a savings allowance cut by income above the basic or higher rate limit
    /// (uk.md §2.8), and a Marriage Allowance election that could not apply this year (§16.3).
    /// Each fires only once income has crossed the cliff, not when it comes within reach of one.
    fn end_period(&self, ctx: &PeriodCtx, _accts: &[AccountView], income: &IncomeBreakdown) -> PeriodEnd {
        let year = self.year(ctx, income);
        let household = income_tax::household(&year.figures, &year.incomes, year.marriage);
        let at = |code, person: Option<&PersonId>, data| Warning {
            code,
            period: Some(ctx.period),
            person: person.cloned(),
            account: None,
            data,
        };
        let mut warnings = Vec::new();
        for (person, tax) in year.people.iter().zip(&household.people) {
            if tax.savings_allowance_lost > 0.0 {
                warnings.push(at(
                    "uk.savings_allowance_reduced",
                    Some(person),
                    json!({
                        "savings_allowance": tax.savings_allowance,
                        "full_allowance": year.figures.full_savings_allowance(),
                        "over_by": tax.over_savings_limit,
                    }),
                ));
            }
        }
        // uk.md §9 Q5, Q37: whether s.192(4) extends a Scottish taxpayer's UK limits is not
        // settled. The pack extends them; say so where the other reading would change the
        // household's tax (income tax and capital gains tax, any Marriage Allowance included), on
        // each Scottish taxpayer who pays in at source, and by how much.
        if year.figures.is_scottish() && year.incomes.iter().any(|i| i.ras_gross > 0.0) {
            let other =
                income_tax::household_without_scottish_uk_extension(&year.figures, &year.incomes, year.marriage);
            let household_difference = other.total.v - household.total.v;
            if household_difference.abs() >= UNSETTLED_EPS {
                for (((person, income), with), without) in
                    year.people.iter().zip(&year.incomes).zip(&household.people).zip(&other.people)
                {
                    if income.ras_gross <= 0.0 {
                        continue;
                    }
                    let (tax_with, tax_without) = (with.tax.v + with.cgt.v, without.tax.v + without.cgt.v);
                    warnings.push(at(
                        "uk.scottish_relief_extension_unsettled",
                        Some(person),
                        json!({
                            "relief_at_source_gross": income.ras_gross,
                            "tax_with_extension": tax_with,
                            "tax_without_extension": tax_without,
                            "difference": tax_without - tax_with,
                            "savings_allowance_with_extension": with.savings_allowance,
                            "savings_allowance_without_extension": without.savings_allowance,
                            "household_tax_with_extension": household.total.v,
                            "household_tax_without_extension": other.total.v,
                            "household_difference": household_difference,
                        }),
                    ));
                }
            }
        }
        if let (Some(m), Some(outcome)) = (year.marriage, household.marriage) {
            let reason = match outcome {
                MarriageOutcome::Applied { .. } => None,
                MarriageOutcome::GiverIncomeAboveAllowance { over } => {
                    Some((m.giver, "giver_income_above_allowance", over))
                }
                MarriageOutcome::ReceiverAboveBasicRate { over } => {
                    Some((m.receiver, "receiver_above_basic_rate", over))
                }
                // The couple's tax would rise by this much (Orchestrator ruling on #107).
                MarriageOutcome::WouldCostMore { extra } => Some((m.giver, "would_cost_more", extra)),
            };
            if let Some((who, reason, over)) = reason {
                warnings.push(at(
                    "uk.marriage_allowance_not_applied",
                    year.people.get(who),
                    json!({ "reason": reason, "over_by": over }),
                ));
            }
        }
        warnings.extend(self.pension_tests(ctx, &year));
        warnings.extend(self.scottish_target_warnings(ctx));
        // uk.md §14.1, §8 S13 (C9): a net loss of the period is carried forward, and losses
        // brought forward that its gains used are taken off.
        let losses: Vec<(PersonId, f64)> = year
            .people
            .iter()
            .zip(&household.people)
            .map(|(person, tax)| (person.clone(), tax.loss_added - tax.loss_used))
            .filter(|(_, delta)| delta.is_finite() && *delta != 0.0)
            .collect();
        let effects = PackEffects::new(UkEffects { cgt_losses: losses, ..UkEffects::default() });
        PeriodEnd { effects, warnings }
    }
}
