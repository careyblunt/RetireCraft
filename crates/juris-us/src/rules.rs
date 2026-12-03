//! The US pack's compiled rules for one plan (docs/07 §6.1). Every hook is a pure function of its
//! arguments (R3); pack state changes only through [`UsEffects`].
//!
//! **What this skeleton does.** Filing status, and the survivor's change to single (us.md §2); the
//! Roth character split before 59½ (§4.4, #66); withdrawals' characters (§4.1). **What it does not
//! do yet, and says so** (rule 15): federal and state tax (#80, #83) give no tax, with the warning
//! [`TAX_NOT_COMPUTED`]; contribution limits, access and the 10% additional tax, required
//! distributions, conversions and the §6.2 successions (#81) are not applied, with
//! [`ACCOUNT_RULES_NOT_APPLIED`]; Social Security (#82) pays nothing, with
//! [`SOCIAL_SECURITY_NOT_PAID`]. Each warning is raised once per run, with the run's other
//! warnings, through `entitlement_streams`.
//!
//! **The #66 approach.** §72(t) charges its 10% on the part of an early withdrawal that is income,
//! not on the gross, and for a Roth account that part depends on how much basis is left (us.md
//! §8 U1). So a Roth account stays `Access::Open`, and `characterise` gives the early, taxable part
//! its own character, [`EARLY_DISTRIBUTION`]: ordinary income on which `tax` (#80) also charges the
//! additional tax. The basis part is `TaxFree`, and the basis used is an effect, so a second
//! withdrawal sees what the first left.

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};
use serde_json::json;

use crate::figures::YearFigures;
use crate::kinds::{PLAN_KINDS, ROTH_KINDS};
use crate::milestones;
use crate::schema::issue;

/// The character of the part of an early withdrawal that is income and bears the §72(t)
/// additional tax (us.md §4.3, §4.4, §8 U1; #66).
pub const EARLY_DISTRIBUTION: &str = "us.early_distribution";

/// Raised once a run while federal and state tax are not computed (#80, #83).
pub const TAX_NOT_COMPUTED: &str = "us.tax_not_computed";
/// Raised once a run while the account rules are not applied (#81).
pub const ACCOUNT_RULES_NOT_APPLIED: &str = "us.account_rules_not_applied";
/// Raised when a plan has Social Security, which pays nothing yet (#82).
pub const SOCIAL_SECURITY_NOT_PAID: &str = "us.social_security_not_paid";
/// Raised for each person born in 1959, whose RMD age is unsettled in law (us.md §5.1, §9 Q1).
pub const RMD_AGE_1959_UNSETTLED: &str = "us.rmd_age_1959_unsettled";
/// Raised when an early Roth withdrawal is treated as earnings because no basis was entered.
pub const ROTH_BASIS_UNKNOWN: &str = "us.roth_basis_unknown";
/// Raised when someone dies and no one is left to inherit (never, while the core calls `on_death`
/// only with a survivor).
pub const NO_SURVIVOR: &str = "us.no_survivor";

/// A property sold with no basis entered: its basis is taken as zero (us.md §13.2, §9 Q25).
pub const PROPERTY_BASIS_UNKNOWN: &str = "us.property_basis_unknown";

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
}

/// The changes a hook makes to [`UsState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsEffects {
    /// File single from this tax year.
    pub single_from: Option<i32>,
    /// Roth basis used, by account.
    pub basis_used: Vec<(AccountId, f64)>,
    /// Roth basis added by a contribution, by account.
    pub basis_added: Vec<(AccountId, f64)>,
}

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct UsRules {
    filing: FilingStatus,
    people: BTreeMap<PersonId, PersonFacts>,
    figures: BTreeMap<i32, YearFigures>,
    initial: UsState,
    run_warnings: Vec<Warning>,
}

fn warning(code: &'static str, person: Option<PersonId>, data: serde_json::Value) -> Warning {
    Warning { code, period: None, person, account: None, data }
}

fn parts_for(owner: &PersonId, pairs: &[(Character, f64)]) -> IncomeParts {
    IncomeParts {
        parts: pairs.iter().filter(|(_, a)| *a != 0.0).map(|(c, a)| (owner.clone(), c.clone(), *a)).collect(),
        ..IncomeParts::default()
    }
}

impl UsRules {
    /// The rules, from what `prepare` resolved. `has_social_security` says whether the plan has a
    /// Social Security entitlement, which pays nothing yet.
    pub fn new(
        filing: FilingStatus,
        people: BTreeMap<PersonId, PersonFacts>,
        figures: BTreeMap<i32, YearFigures>,
        initial: UsState,
        has_social_security: bool,
    ) -> Self {
        let mut run_warnings = vec![
            warning(TAX_NOT_COMPUTED, None, json!({ "detail": "Federal and state income tax are not computed yet." })),
            warning(
                ACCOUNT_RULES_NOT_APPLIED,
                None,
                json!({ "detail": "Contribution limits, early-withdrawal additional tax, required minimum \
                                   distributions, conversions and inherited accounts are not applied yet." }),
            ),
        ];
        if has_social_security {
            run_warnings.push(warning(
                SOCIAL_SECURITY_NOT_PAID,
                None,
                json!({ "detail": "Social Security benefits are not paid in the projection yet." }),
            ));
        }
        for (id, p) in &people {
            if milestones::rmd_age_unsettled(p.birth) {
                run_warnings.push(warning(RMD_AGE_1959_UNSETTLED, Some(id.clone()), json!({ "age_used": 73 })));
            }
        }
        Self { filing, people, figures, initial, run_warnings }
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

    /// The figures for a tax year of the plan, resolved in `prepare` (docs/07 §6.4).
    pub fn figures_for(&self, tax_year: i32) -> Option<&YearFigures> {
        self.figures.get(&tax_year)
    }

    /// Whether the owner is 59½ for the whole period (us.md §1.2, §4.3): one answer for the
    /// period, decided from its first month, so access opens from the first period that starts on
    /// or after the milestone and never before it (us.md §1.3).
    fn reached_59_half(&self, owner: &PersonId, ctx: &PeriodCtx) -> bool {
        self.people.get(owner).and_then(|p| p.age_59_half).is_some_and(|m| m <= ctx.start)
    }

    /// The Rule of 55 (us.md §4.3, [S12 §72(t)(2)(A)(v)]): the owner retired in or after the
    /// calendar year they turned 55, and the whole period is after retirement: it starts on or after the
    /// month after the retirement month (us.md §1.3, §4.3). A plan account
    /// only: it doesn't apply to an IRA [S12 §72(t)(3)(A)]. The model has one retirement month per
    /// person (§8 U5).
    fn rule_of_55(&self, owner: &PersonId, kind: &str, ctx: &PeriodCtx) -> bool {
        PLAN_KINDS.contains(&kind)
            && self.people.get(owner).is_some_and(|p| {
                p.retirement.year >= p.birth.year.saturating_add(55) && p.retirement.add_months(1) <= ctx.start
            })
    }

    /// A Roth withdrawal (us.md §4.4): basis first, as `TaxFree`, then earnings. From 59½ the
    /// earnings are a qualified distribution, `TaxFree` too (the five-year period is assumed met,
    /// §10). Before it they are income: [`EARLY_DISTRIBUTION`], or `PensionTaxable` where the Rule
    /// of 55 lifts the additional tax from a Roth 401(k). The ordering rule is the Roth IRA's
    /// [S17 §408A(d)(4)(B)]; a Roth 401(k)'s pro-rata rule (§72(e)(8)) was not read (§4.4) and #81
    /// settles it.
    fn characterise_roth(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let state = ctx.state.get::<UsState>();
        let left = state.and_then(|s| s.roth_basis.get(acct.id)).copied().unwrap_or(0.0).max(0.0);
        let from_basis = gross.clamp(0.0, left);
        let earnings = gross - from_basis;
        let earnings_character = if self.reached_59_half(acct.owner, ctx) {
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
            parts.warnings.push(Warning {
                code: ROTH_BASIS_UNKNOWN,
                period: Some(ctx.period),
                person: Some(acct.owner.clone()),
                account: Some(acct.id.clone()),
                data: serde_json::Value::Null,
            });
        }
        parts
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
        lines
    }

    /// No streams yet (#82 adds Social Security); the run's warnings for what the skeleton doesn't
    /// do, and the 1959 RMD warning (us.md §9 Q1).
    fn entitlement_streams(&self) -> EntitlementOutput {
        EntitlementOutput { warnings: self.run_warnings.clone(), ..EntitlementOutput::default() }
    }

    /// The pack pays no one-time lump sums from an entitlement.
    fn characterise_entitlement_lump(&self, _ctx: &PeriodCtx, _lump: &EntitlementLump) -> IncomeParts {
        IncomeParts::default()
    }

    /// No limits yet (#81): everything asked for lands, under [`ACCOUNT_RULES_NOT_APPLIED`]. The
    /// member's own contribution to a Roth account adds to its basis, which comes out first and
    /// untaxed (us.md §4.4 [S17 §408A(d)(4)(B)]).
    fn contribute(
        &self,
        _ctx: &PeriodCtx,
        _income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        req.iter()
            .map(|r| {
                let employee = r.employee.max(0.0);
                let roth = accts.iter().any(|a| *a.id == r.account && ROTH_KINDS.contains(&a.kind.as_str()));
                let effects = if roth && employee > 0.0 {
                    PackEffects::new(UsEffects {
                        basis_added: vec![(r.account.clone(), employee)],
                        ..UsEffects::default()
                    })
                } else {
                    PackEffects::none()
                };
                ContributionResult {
                    account: r.account.clone(),
                    to_pot: employee + r.employer.max(0.0),
                    cost_to_member: employee,
                    refused: 0.0,
                    effects,
                    warnings: Vec::new(),
                }
            })
            .collect()
    }

    /// No required distributions yet (#81).
    fn required_withdrawals(&self, _ctx: &PeriodCtx, _accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        Vec::new()
    }

    /// Open. A Roth account stays open before 59½ on purpose: its additional tax falls on the
    /// early part `characterise` marks (#66). The other kinds' access rules (us.md §4.3) come in
    /// #81.
    fn access(&self, _ctx: &PeriodCtx, _acct: &AccountView) -> Access {
        Access::Open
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
            Role::PreTaxPension => parts_for(owner, &[(Character::PensionTaxable, gross)]),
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

    /// Savings interest is income as it accrues (us.md §4.1). A brokerage account's dividends need
    /// a yield assumption that #80 brings; growth inside every other kind is not income until
    /// withdrawn (§4.1).
    fn characterise_growth(&self, _ctx: &PeriodCtx, acct: &AccountView, growth: Growth) -> IncomeParts {
        match acct.role {
            Role::Cash => parts_for(acct.owner, &[(Character::Interest, growth.amount.max(0.0))]),
            _ => IncomeParts::default(),
        }
    }

    /// No tax yet (#80, #83): a zero line that says so, and the run carries [`TAX_NOT_COMPUTED`].
    /// Under joint filing the line is the household's; otherwise one for each person. The base is
    /// 0 too: with no tax computed there is no taxable income to show.
    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let mut result = TaxResult::default();
        match self.filing_status(ctx) {
            FilingStatus::MarriedFilingJointly => result.lines.push(TaxLine {
                label_key: "US tax is not computed yet",
                person: None,
                base: 0.0,
                amount: 0.0,
            }),
            FilingStatus::Single => result.lines.extend(people.iter().map(|p| TaxLine {
                label_key: "US tax is not computed yet",
                person: Some((*p).clone()),
                base: 0.0,
                amount: 0.0,
            })),
        }
        for p in people {
            result.margins.insert(p.clone(), Margin { marginal_rate: 0.0, next_threshold: None });
        }
        result
    }

    /// The survivor files single from the next tax year (us.md §2.3, §6.2, §9 Q6): the year of
    /// death stays joint, since `on_death`'s changes apply from the next period and periods are
    /// calendar years. Every account of the deceased becomes the survivor's as it was; the §6.2
    /// kinds and the basis step-up come with #81.
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let Some(survivor) = ctx.alive.iter().find(|p| *p != who) else {
            return SurvivorChanges {
                warnings: vec![warning(NO_SURVIVOR, Some(who.clone()), serde_json::Value::Null)],
                ..SurvivorChanges::default()
            };
        };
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
        let effects = match self.filing {
            FilingStatus::MarriedFilingJointly => PackEffects::new(UsEffects {
                single_from: Some(ctx.tax_year.saturating_add(1)),
                ..UsEffects::default()
            }),
            FilingStatus::Single => PackEffects::none(),
        };
        SurvivorChanges { accounts, effects, warnings: Vec::new() }
    }

    /// None yet (#81).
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
        Err(issue("conversions_not_yet", "", "Roth conversions are not available in the US pack yet".to_owned()))
    }

    /// None yet (#81).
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
        Err(issue("annuities_not_yet", "", "Annuity purchases are not available in the US pack yet".to_owned()))
    }

    /// Another property's gain for each owner by share, as a gain (us.md §13.3). With no basis
    /// entered the basis is zero, with a warning (§13.2, §9 Q25). A loss is floored at zero: the
    /// pack can't yet mark a property as held for investment or rental, so every other property is
    /// treated as held for personal use (§13.3, §9 Q25). A main home's §121 exclusion comes with
    /// #80; until then its sale gives no income, and no tax is computed for any income
    /// ([`TAX_NOT_COMPUTED`]).
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        if sale.usage == PropertyUse::MainHome {
            return IncomeParts::default();
        }
        let mut warnings = Vec::new();
        if sale.cost_basis.is_none() {
            warnings.push(Warning {
                code: PROPERTY_BASIS_UNKNOWN,
                period: Some(ctx.period),
                person: None,
                account: None,
                data: json!({ "property": sale.property }),
            });
        }
        let gain = (sale.proceeds - sale.costs - sale.cost_basis.unwrap_or(0.0) * sale.share).max(0.0);
        IncomeParts {
            parts: sale.owners.iter().map(|(p, share)| (p.clone(), Character::PropertyGain, gain * share)).collect(),
            warnings,
            ..IncomeParts::default()
        }
    }

    /// None yet (#80).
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
