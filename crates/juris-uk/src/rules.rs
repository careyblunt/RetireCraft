//! The UK pack's compiled rules: the skeleton (#74). Access ages follow the milestones (uk.md §3.1,
//! §13.3). Income tax, capital gains tax, tax-free cash and the pension allowances, contribution
//! relief and limits, the State Pension, defined benefit schemes and the rules on death come with
//! #75, #76 and #77. Until then each hook that stands in for them says so with a warning, and the
//! tax hook returns a zero line labelled as not computed, so no result looks like a real UK one
//! (AGENTS.md rule 15, docs/07 R5). Every hook is a pure function of its arguments (R3).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetSpec, TaxLine, TaxResult, Warning,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::kinds::{BENEFICIARY_DRAWDOWN, DC_WORKPLACE, LIFETIME_ISA, SIPP};
use crate::milestones::{lisa_open, pension_open};

/// The pack keeps no state yet; this is the value its `PackState` wraps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UkState;

/// The label on the zero tax line every period carries until #75.
pub const TAX_NOT_COMPUTED: &str = "UK tax not computed yet";

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct UkRules {
    book: Book,
    births: BTreeMap<PersonId, Date>,
    /// Warnings raised once for the run: what the skeleton does not compute.
    warnings: Vec<Warning>,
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

impl UkRules {
    /// Rules from the run's figures, each person's date of birth, and the run-level warnings.
    pub fn new(book: Book, births: BTreeMap<PersonId, Date>, warnings: Vec<Warning>) -> Self {
        Self { book, births, warnings }
    }

    /// The last month of the period: access is decided by where the period ends, so a period in
    /// which an age is reached is open (uk.md §1 point 3, §9 Q11).
    fn last_month(ctx: &PeriodCtx) -> retirecraft_core::YearMonth {
        ctx.end.add_months(-1)
    }
}

impl Rules for UkRules {
    fn initial_state(&self) -> PackState {
        PackState::new(UkState)
    }

    fn apply(&self, _state: &mut PackState, _effects: &PackEffects) {}

    fn state_view(&self, _state: &PackState) -> Vec<StateLine> {
        Vec::new()
    }

    /// No entitlement is turned into a stream yet (#77); the run-level warnings name each one,
    /// along with everything else the skeleton does not compute.
    fn entitlement_streams(&self) -> EntitlementOutput {
        EntitlementOutput { warnings: self.warnings.clone(), ..EntitlementOutput::default() }
    }

    fn characterise_entitlement_lump(&self, _ctx: &PeriodCtx, _lump: &EntitlementLump) -> IncomeParts {
        IncomeParts::default()
    }

    /// Stub (#76): everything asked for lands, with no relief and no limit; the run-level warning
    /// `uk.pension_rules_not_applied` says so.
    fn contribute(
        &self,
        _ctx: &PeriodCtx,
        _income: &IncomeBreakdown,
        _accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        req.iter()
            .map(|r| ContributionResult {
                account: r.account.clone(),
                to_pot: r.employee.max(0.0) + r.employer.max(0.0),
                cost_to_member: r.employee.max(0.0),
                refused: 0.0,
                effects: PackEffects::none(),
                warnings: Vec::new(),
            })
            .collect()
    }

    /// The UK has no required withdrawals.
    fn required_withdrawals(&self, _ctx: &PeriodCtx, _accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        Vec::new()
    }

    /// A workplace pension or SIPP is closed until normal minimum pension age in force for the
    /// period, and can close again when that age rises (uk.md §3.1, Appendix E case 8). A Lifetime
    /// ISA withdrawal before the 60th birthday bears the withdrawal charge (uk.md §13.3). The
    /// rule that funds designated before 6 April 2028 keep paying (§9 Q7) comes with #76.
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        let Some(birth) = self.births.get(acct.owner).copied() else { return Access::Open };
        let month = Self::last_month(ctx);
        match acct.kind.as_str() {
            DC_WORKPLACE | SIPP => {
                if pension_open(birth, month, &self.book) {
                    Access::Open
                } else {
                    Access::Closed
                }
            }
            LIFETIME_ISA if !lisa_open(birth, month) => {
                Access::Penalised { rate: self.book.get(ctx.tax_year, "lifetime_isa_withdrawal_charge").unwrap_or(0.0) }
            }
            _ => Access::Open,
        }
    }

    /// Minimal (#76, #77): a pension withdrawal is all taxable pension income, with no tax-free
    /// cash yet; a beneficiary's drawdown from a member who died under 75 is tax-free (uk.md §6.2).
    /// An ISA or cash withdrawal is not income (§13.1, §16.1). A general investment account's
    /// withdrawal realises a gain at average cost (§14.2): X × (1 − B/V).
    fn characterise(&self, _ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
        match acct.role {
            Role::PreTaxPension => {
                let tax_free = acct.kind.as_str() == BENEFICIARY_DRAWDOWN
                    && acct.pack.0.get("tax_free").and_then(Value::as_bool) == Some(true);
                let character = if tax_free { Character::TaxFree } else { Character::PensionTaxable };
                parts_for(owner, &[(character, gross)])
            }
            Role::Taxable => {
                let gain_share = match acct.cost_basis {
                    Some(basis) if acct.balance > 0.0 => 1.0 - basis / acct.balance,
                    Some(_) => 0.0,
                    None => 1.0,
                };
                let gain = gross * gain_share.min(1.0);
                parts_for(owner, &[(Character::RealisedGain, gain), (Character::TaxFree, (gross - gain).max(0.0))])
            }
            _ => parts_for(owner, &[(Character::TaxFree, gross)]),
        }
    }

    /// Stub (#75): interest and dividends are not yet counted as income.
    fn characterise_growth(&self, _ctx: &PeriodCtx, _acct: &AccountView, _growth: Growth) -> IncomeParts {
        IncomeParts::default()
    }

    /// Stub (#75): no tax. Each person gets one line, labelled as not computed, with the income it
    /// would tax as its base, so the inspector never shows a zero as a real result; the run-level
    /// warning `uk.tax_not_computed` says the same.
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let mut result = TaxResult::default();
        for person in people {
            let base = income.by_person.get(person).map_or(0.0, |parts| {
                parts
                    .iter()
                    .filter(|(c, _)| !matches!(c, Character::PensionTaxFree | Character::TaxFree | Character::Windfall))
                    .map(|(_, a)| *a)
                    .sum()
            });
            result.lines.push(TaxLine { label_key: TAX_NOT_COMPUTED, person: Some(person.clone()), base, amount: 0.0 });
            result.margins.insert(person.clone(), Margin { marginal_rate: 0.0, next_threshold: None });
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

    /// None yet: the tax-free cash pair (seam walk-through S2) comes with #76.
    fn conversions(&self) -> &[ConversionSpec] {
        &[]
    }

    fn characterise_conversion(
        &self,
        _ctx: &PeriodCtx,
        _from: &AccountView,
        _to: &AccountView,
        _amount: f64,
    ) -> Result<IncomeParts, Issue> {
        Err(issue("conversion_not_modelled", "The UK pack does not model conversions yet"))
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

    /// None yet: the targets of uk.md §19 need the tax of #75.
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

    fn end_period(&self, _ctx: &PeriodCtx, _accts: &[AccountView], _income: &IncomeBreakdown) -> PeriodEnd {
        PeriodEnd::default()
    }
}
