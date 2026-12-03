//! The UK pack's compiled rules. Access ages follow the milestones (uk.md §3.1, §13.3). Income tax
//! is computed (#75; uk.md §2, §5.2, §16.3, in [`crate::income_tax`]), and so are the pension rules
//! (#76; uk.md §3, §5, §15, in [`crate::pensions`]): tax-free cash within the lump sum allowances,
//! UFPLS and drawdown, the MPAA, relief at source and net pay with their limits, the annual
//! allowance as a warning, and the tax-free cash conversion. Capital gains tax, annuity purchase,
//! the State Pension, defined benefit schemes and the rules on death come with #77. Until then each
//! hook that stands in for them says so with a warning, and gains carry a tax line labelled as not
//! computed, so no result looks like a real UK one (AGENTS.md rule 15, docs/07 R5). Every hook is a
//! pure function of its arguments (R3).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::{MatchTier, Role};
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::income_tax::{self, Marriage, MarriageOutcome, PersonIncome, YearFigures};
use crate::kinds::{BENEFICIARY_DRAWDOWN, CASH, DC_WORKPLACE, LIFETIME_ISA, SCOTLAND, SIPP};
use crate::milestones::{FISCAL, lisa_open_for_period, pension_open, pension_open_for_period};
use crate::pensions::{
    Allowances, AnnualAllowance, Method, share_after, share_before, tax_free_room, withdraw, within_limit,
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
}

/// What the pack reads about a defined contribution pension, fixed for the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PensionAccount {
    /// How money comes out (uk.md §3.5).
    pub method: Method,
    /// The employer's matching tiers, so the match can follow the accepted amount (#50).
    pub tiers: Vec<MatchTier>,
    /// The share of the balance in drawdown at the start (§3.2): the amount entered over the
    /// balance observed.
    pub drawdown_share: f64,
}

/// The label on the zero tax line that carries a person's gains until capital gains tax comes
/// with #77.
pub const CGT_NOT_COMPUTED: &str = "UK capital gains tax not computed yet";

/// Facts about the household that the tax rules read, fixed for the run.
#[derive(Clone, Debug, Default)]
pub struct People {
    /// Each person's date of birth.
    pub births: BTreeMap<PersonId, Date>,
    /// The month each person is assumed to die (docs/07 §5.9).
    pub deaths: BTreeMap<PersonId, YearMonth>,
    /// A Marriage Allowance election: who gives, who receives (uk.md §16.3).
    pub marriage: Option<(PersonId, PersonId)>,
    /// The month each person retires (docs/07 §5.2): the MPAA trigger month is the first month of
    /// the period in which the account is open and the owner has retired (seam walk-through
    /// decision 4).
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
    /// Warnings raised once for the run: what the pack does not compute.
    warnings: Vec<Warning>,
    conversions: Vec<ConversionSpec>,
}

/// The one conversion pair (docs/07 §7.8; seam walk-through S2): tax-free cash from a workplace
/// pension or SIPP into cash savings.
fn conversion_pairs() -> Vec<ConversionSpec> {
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
/// (uk.md §3.7: only the months after the trigger), split into those tested when paid and not.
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
/// a workplace pension when its relief field says so.
fn relief_at_source(acct: &AccountView) -> bool {
    match acct.kind.as_str() {
        SIPP => true,
        DC_WORKPLACE => acct.pack.0.get("relief").and_then(Value::as_str) == Some("relief_at_source"),
        _ => false,
    }
}

/// One person's income for the year by component (uk.md §2.4, §2.11 step 1), and their gains,
/// which income tax leaves to capital gains tax.
fn components(parts: Option<&BTreeMap<Character, f64>>) -> (PersonIncome, f64) {
    let mut income = PersonIncome::default();
    let mut gains = 0.0;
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
            Character::RealisedGain | Character::PropertyGain => &mut gains,
            // Not income (uk.md §2.4).
            Character::PensionTaxFree | Character::TaxFree | Character::Windfall => continue,
        };
        *slot += amount;
    }
    (income, gains)
}

/// A period's household, as the income tax computation takes it.
struct Year {
    people: Vec<PersonId>,
    incomes: Vec<PersonIncome>,
    gains: Vec<f64>,
    /// Net pay contributions taken off each person's earnings (uk.md §5.3).
    net_pay: Vec<f64>,
    figures: YearFigures,
    marriage: Option<Marriage>,
}

impl UkRules {
    /// Rules from the run's figures, the household's facts, the defined contribution pensions and
    /// the run-level warnings.
    pub fn new(
        book: Book,
        people: People,
        accounts: BTreeMap<AccountId, PensionAccount>,
        warnings: Vec<Warning>,
    ) -> Self {
        Self { book, people, accounts, warnings, conversions: conversion_pairs() }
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

    /// The month a first flexible access in this period is taken to happen (seam walk-through
    /// decision 4): the owner's retirement month if it falls inside the period, else its first.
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
        let (incomes, gains) = people
            .iter()
            .map(|p| {
                let (mut inc, gains) = components(income.by_person.get(p));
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
                (inc, gains)
            })
            .unzip();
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
        Year { people, incomes, gains, net_pay, figures, marriage }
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

    /// One contribution to a workplace pension or SIPP (uk.md §3.7, §5, §15): the MPAA refuses
    /// what is above it once it applies, the employer's match following the member's accepted
    /// amount (#50); relief at source or net pay within relievable earnings and before 75; and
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
        let tiers = self.accounts.get(acct.id).map_or(&[][..], |a| a.tiers.as_slice());
        let (relieved_before, mpaa_before) = this_call.get(owner).copied().unwrap_or((0.0, 0.0));
        let mut warnings = Vec::new();

        // §3.7, §15.3: once the MPAA applies, money purchase inputs after the trigger above
        // £10,000 a year are refused (the Orchestrator's brief for #76; uk.md §15.5 would credit
        // them and warn).
        let trigger = state.and_then(|s| s.mpaa_triggered.get(owner)).copied();
        let (member, employer_paid) = match trigger {
            Some(t) => {
                let counts = share_after(r.months, t);
                let room = self.mpaa_room(ctx, owner, t) - mpaa_before;
                let (member, paid) = within_limit(asked, employer, counts, room, earnings, tiers);
                let refused = asked + employer - member - paid;
                if refused > 1e-9 {
                    warnings.push(at(
                        ctx,
                        "uk.mpaa_contribution_refused",
                        owner,
                        Some(acct.id),
                        json!({
                            "allowance": self.limit(ctx, "money_purchase_annual_allowance"),
                            "already_counted": self.limit(ctx, "money_purchase_annual_allowance") - room,
                            "member_refused": asked - member,
                            "employer_refused": employer - paid,
                        }),
                    ));
                }
                (member, paid)
            }
            None => (asked, employer),
        };
        let counted_now = trigger.map_or(0.0, |t| share_after(r.months, t) * (member + employer_paid));

        // §15.1: relief on the member's contributions before 75, up to relievable earnings.
        let net_pay = !relief_at_source(acct);
        let before_75 = self
            .people
            .births
            .get(owner)
            .and_then(|b| b.month_reaching_age(75))
            .map_or(1.0, |m| share_before(r.months, m));
        let eligible = member * before_75;
        let room = self.relief_room(ctx, owner, earnings, net_pay, relieved_before);
        let given = eligible.min(room);
        if member - eligible > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.no_relief_after_75",
                owner,
                Some(acct.id),
                json!({ "unrelieved": member - eligible }),
            ));
        }
        if eligible - given > 1e-9 {
            warnings.push(at(
                ctx,
                "uk.relief_limit_exceeded",
                owner,
                Some(acct.id),
                json!({ "unrelieved": eligible - given, "relievable": room, "earnings": earnings }),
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
            refused: (asked + employer - to_pot).max(0.0),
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
        for (account, share) in &state.drawdown_share {
            lines.push(StateLine {
                label_key: "Share of the pension in drawdown",
                person: None,
                account: Some(account.clone()),
                value: *share,
            });
        }
        lines
    }

    /// No entitlement is turned into a stream yet (#77); the run-level warnings name each one,
    /// along with everything else the skeleton does not compute.
    fn entitlement_streams(&self) -> EntitlementOutput {
        EntitlementOutput { warnings: self.warnings.clone(), ..EntitlementOutput::default() }
    }

    fn characterise_entitlement_lump(&self, _ctx: &PeriodCtx, _lump: &EntitlementLump) -> IncomeParts {
        IncomeParts::default()
    }

    /// A workplace pension or SIPP applies the pension rules (uk.md §3.7, §5, §15; see
    /// [`UkRules::pension_contribution`]). Other accounts take what is asked; the ISA and Lifetime
    /// ISA rules come with #77, and the run-level warning `uk.contribution_rules_not_applied` says
    /// so.
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        // Relief given and MPAA inputs counted by earlier requests of this call, per person.
        let mut this_call = BTreeMap::new();
        req.iter()
            .map(|r| match accts.iter().find(|a| *a.id == r.account).filter(|a| is_dc(a)) {
                Some(acct) => self.pension_contribution(ctx, income, acct, r, &mut this_call),
                None => {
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
    /// relievable earnings left (uk.md §15.1), nil once 75, and within the MPAA once it applies
    /// (§3.7). Employer money is left to `contribute`. Other kinds have no maximum yet (#77).
    fn contribution_maximum(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        if !is_dc(acct) {
            return None;
        }
        let owner = acct.owner;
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
        let mut most = self.relief_room(ctx, owner, earnings, !relief_at_source(acct), 0.0);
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
    /// with no basis no gain is worked out and the pack warns (`uk.gia_basis_missing`), as for a
    /// property sale.
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
        match acct.role {
            Role::PreTaxPension if is_dc(acct) => self.pension_withdrawal(ctx, acct, gross),
            Role::PreTaxPension => {
                let tax_free = acct.kind.as_str() == BENEFICIARY_DRAWDOWN
                    && acct.pack.0.get("tax_free").and_then(Value::as_bool) == Some(true);
                let character = if tax_free { Character::TaxFree } else { Character::PensionTaxable };
                parts_for(owner, &[(character, gross)])
            }
            Role::Taxable => {
                let gain_share = match acct.cost_basis {
                    Some(basis) if acct.balance > 0.0 => 1.0 - basis / acct.balance,
                    Some(_) | None => 0.0,
                };
                let gain = gross * gain_share.min(1.0);
                // On a loss the gain is negative; the part paid back tax-free is never more than
                // what was withdrawn.
                let mut parts = parts_for(
                    owner,
                    &[(Character::RealisedGain, gain), (Character::TaxFree, (gross - gain).clamp(0.0, gross.max(0.0)))],
                );
                // No basis, no gain worked out, as for a property sale.
                if acct.cost_basis.is_none() && gross > 0.0 {
                    parts.warnings.push(Warning {
                        period: Some(ctx.period),
                        account: Some(acct.id.clone()),
                        ..warning("uk.gia_basis_missing", Some(owner.clone()), json!({}))
                    });
                }
                parts
            }
            _ => parts_for(owner, &[(Character::TaxFree, gross)]),
        }
    }

    /// A cash account's return is interest, savings income of its owner (uk.md §16.1). ISA and
    /// Lifetime ISA growth is free of tax (§13.1) and a pension's is not income while invested
    /// (§16.1). A general investment account's interest and dividends are not split out yet: the
    /// run-level warning `uk.tax_not_computed` names them.
    fn characterise_growth(&self, _ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        match acct.role {
            Role::Cash if growth.amount > 0.0 => parts_for(acct.owner, &[(Character::Interest, growth.amount)]),
            _ => IncomeParts::default(),
        }
    }

    /// Income tax for each person (uk.md §2.11), in lines band by band with the allowance, its
    /// taper and any Marriage Allowance shown; each person's margin on their next pound of pension
    /// income, which in the taper is 1.5 times the band rate (§2.5). Gains are shown on a line of
    /// their own, labelled as not computed until capital gains tax comes with #77.
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let year = self.year(ctx, income);
        let household = income_tax::household(&year.figures, &year.incomes, year.marriage);
        let mut result = TaxResult { total: household.total.v.max(0.0), ..TaxResult::default() };
        for (i, ((person, tax), gains)) in year.people.iter().zip(&household.people).zip(&year.gains).enumerate() {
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
            if *gains != 0.0 {
                result.lines.push(TaxLine {
                    label_key: CGT_NOT_COMPUTED,
                    person: Some(person.clone()),
                    base: *gains,
                    amount: 0.0,
                });
            }
            let (marginal_rate, next_threshold) = income_tax::margin(&year.figures, &year.incomes, year.marriage, i);
            result.margins.insert(person.clone(), Margin { marginal_rate, next_threshold });
        }
        result
    }

    /// Stub (#77): every account of the deceased passes to the survivor as it is, with
    /// `uk.death_rules_not_applied`.
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let survivor = ctx.alive.iter().find(|p| *p != who);
        let warnings = vec![Warning {
            period: Some(ctx.period),
            ..warning("uk.death_rules_not_applied", Some(who.clone()), Value::Null)
        }];
        let Some(survivor) = survivor else { return SurvivorChanges { warnings, ..SurvivorChanges::default() } };
        let accounts = accts
            .iter()
            .filter(|a| a.owner == who)
            .map(|a| {
                let succession = Succession::Retitle {
                    owner: survivor.clone(),
                    kind: a.kind.clone(),
                    pack: a.pack.clone(),
                    cost_basis: None,
                };
                (a.id.clone(), succession)
            })
            .collect();
        SurvivorChanges { accounts, warnings, ..SurvivorChanges::default() }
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

    /// None yet: annuity purchase comes with #76.
    fn annuity_sources(&self) -> &[KindId] {
        &[]
    }

    fn annuity_purchase(
        &self,
        _ctx: &PeriodCtx,
        _from: &AccountView,
        _amount: f64,
        _tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        Err(issue("annuity_not_modelled", "The UK pack does not model annuity purchases yet"))
    }

    /// A main home has full private residence relief (uk.md §14.3). Another property's gain for
    /// each owner with share s is s × (proceeds − costs − share sold × basis); with no basis no
    /// gain is worked out and the pack warns.
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        if sale.usage == PropertyUse::MainHome {
            return IncomeParts::default();
        }
        let Some(basis) = sale.cost_basis else {
            return IncomeParts {
                warnings: vec![Warning {
                    period: Some(ctx.period),
                    ..warning("uk.property_basis_missing", None, json!({ "property": sale.property }))
                }],
                ..IncomeParts::default()
            };
        };
        let gain = sale.proceeds - sale.costs - basis * sale.share;
        IncomeParts {
            parts: sale.owners.iter().map(|(p, share)| (p.clone(), Character::PropertyGain, gain * share)).collect(),
            ..IncomeParts::default()
        }
    }

    /// None yet: the targets of uk.md §19 come with #77.
    fn targets(&self) -> &[TargetSpec] {
        &[]
    }

    fn target_room(
        &self,
        _ctx: &PeriodCtx,
        _target: &TargetId,
        _person: Option<&PersonId>,
        _income: &IncomeBreakdown,
    ) -> f64 {
        0.0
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
        PeriodEnd { warnings, ..PeriodEnd::default() }
    }
}
