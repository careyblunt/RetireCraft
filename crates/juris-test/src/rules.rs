//! The flat pack's compiled rules: a flat rate on taxable income above a zero-rate band, no limits
//! and no access ages (docs/07 §6.5). Every hook is a pure function of its arguments (R3); the
//! pack keeps no state, so `apply` changes nothing.

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::model::policy::AnnuityEvent;
use retirecraft_core::model::stream::CashFlowStream;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetScope, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};

use crate::data::PropertyData;
use crate::kinds::{PRETAX, TAX_FREE};

/// The pack has no state to keep; this is the value its `PackState` wraps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlatState;

/// The id of "the top of the zero-rate band".
pub const ZERO_RATE_BAND_TARGET: &str = "flat.zero_rate_band";

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct FlatRules {
    rate: f64,
    /// The zero-rate band of each known tax year, by the year it starts in.
    bands: BTreeMap<i32, f64>,
    streams: Vec<CashFlowStream>,
    conversions: Vec<ConversionSpec>,
    targets: Vec<TargetSpec>,
}

fn issue(code: &str, message: &str) -> Issue {
    Issue { code: format!("flat.{code}"), path: String::new(), message: message.to_owned(), citation: None }
}

fn warning(code: &'static str, ctx: &PeriodCtx, person: Option<PersonId>) -> Warning {
    Warning { code, period: Some(ctx.period), person, account: None, data: serde_json::Value::Null }
}

/// What the pack taxes: everything but the tax-free characters. Gains net against each other, and
/// a net loss is dropped: it neither reduces other income nor carries forward.
fn taxable(parts: &BTreeMap<Character, f64>) -> f64 {
    let mut ordinary = 0.0;
    let mut gains = 0.0;
    for (character, amount) in parts {
        match character {
            Character::PensionTaxFree | Character::Windfall | Character::TaxFree => {}
            Character::RealisedGain | Character::PropertyGain => gains += amount,
            _ => ordinary += amount.max(0.0),
        }
    }
    ordinary + gains.max(0.0)
}

fn parts_for(owner: &PersonId, pairs: &[(Character, f64)]) -> IncomeParts {
    IncomeParts {
        parts: pairs.iter().filter(|(_, a)| *a != 0.0).map(|(c, a)| (owner.clone(), c.clone(), *a)).collect(),
        ..IncomeParts::default()
    }
}

impl FlatRules {
    /// Rules at one flat `rate`, with the zero-rate band of each tax year in `bands`.
    pub fn new(
        rate: f64,
        bands: BTreeMap<i32, f64>,
        streams: Vec<CashFlowStream>,
        conversions: Vec<ConversionSpec>,
        targets: Vec<TargetSpec>,
    ) -> Self {
        Self { rate, bands, streams, conversions, targets }
    }

    /// The zero-rate band for a period: the latest known year at or before it (the pack does not
    /// index), else the earliest known year, scaled by the share of a year the period covers.
    fn band(&self, ctx: &PeriodCtx) -> f64 {
        let full = self
            .bands
            .range(..=ctx.tax_year)
            .next_back()
            .or_else(|| self.bands.iter().next())
            .map_or(0.0, |(_, band)| *band);
        full * ctx.fraction.max(0.0)
    }

    fn income_of(income: &IncomeBreakdown, person: &PersonId) -> f64 {
        income.by_person.get(person).map_or(0.0, taxable)
    }
}

impl Rules for FlatRules {
    fn initial_state(&self) -> PackState {
        PackState::new(FlatState)
    }

    fn apply(&self, _state: &mut PackState, _effects: &PackEffects) {}

    fn state_view(&self, _state: &PackState) -> Vec<StateLine> {
        Vec::new()
    }

    fn entitlement_streams(&self) -> EntitlementOutput {
        EntitlementOutput { streams: self.streams.clone(), ..EntitlementOutput::default() }
    }

    fn characterise_entitlement_lump(&self, _ctx: &PeriodCtx, lump: &EntitlementLump) -> IncomeParts {
        parts_for(&lump.person, &[(Character::StatePension, lump.amount)])
    }

    /// No limits and no relief: everything asked for lands.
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

    /// The member's maximum is the owner's earnings in the period (step 1), whatever the account
    /// and the months.
    fn contribution_maximum(
        &self,
        _ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        _months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        let earnings = income.by_person.get(acct.owner).and_then(|parts| parts.get(&Character::Earnings));
        Some(earnings.map_or(0.0, |e| e.max(0.0)))
    }

    fn required_withdrawals(&self, _ctx: &PeriodCtx, _accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        Vec::new()
    }

    fn access(&self, _ctx: &PeriodCtx, _acct: &AccountView) -> Access {
        Access::Open
    }

    /// A pension withdrawal is taxable. A taxable account's withdrawal is gain in proportion to
    /// the share of its balance above cost basis, and all gain where no basis is known; the rest,
    /// and every other role's withdrawal, is untaxed.
    fn characterise(&self, _ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
        let owner = acct.owner;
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
            _ => parts_for(owner, &[(Character::TaxFree, gross)]),
        }
    }

    /// Growth is untaxed while it stays in an account: gains are taxed when money comes out.
    fn characterise_growth(&self, _ctx: &PeriodCtx, _acct: &AccountView, _growth: Growth) -> IncomeParts {
        IncomeParts::default()
    }

    fn tax(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> TaxResult {
        let band = self.band(ctx);
        let people: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let mut result = TaxResult::default();
        for person in people {
            let base = Self::income_of(income, person);
            let amount = self.rate * (base - band).max(0.0);
            result.total += amount;
            result.lines.push(TaxLine { label_key: "Flat tax", person: Some(person.clone()), base, amount });
            let margin = if base < band {
                Margin { marginal_rate: 0.0, next_threshold: (self.rate > 0.0).then_some(band - base) }
            } else {
                Margin { marginal_rate: self.rate, next_threshold: None }
            };
            result.margins.insert(person.clone(), margin);
        }
        result
    }

    /// Every account of the deceased becomes the survivor's, as it was. With no survivor in the
    /// period nothing can be retitled, and the pack says so.
    fn on_death(&self, ctx: &PeriodCtx, who: &PersonId, accts: &[AccountView]) -> SurvivorChanges {
        let Some(survivor) = ctx.alive.iter().find(|p| *p != who) else {
            return SurvivorChanges {
                warnings: vec![warning("flat.no_survivor", ctx, Some(who.clone()))],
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
        SurvivorChanges { accounts, ..SurvivorChanges::default() }
    }

    fn conversions(&self) -> &[ConversionSpec] {
        &self.conversions
    }

    /// The one pair, pre-tax pension to tax-free wrapper, is taxed as ordinary income.
    fn characterise_conversion(
        &self,
        _ctx: &PeriodCtx,
        from: &AccountView,
        to: &AccountView,
        amount: f64,
    ) -> Result<IncomeParts, Issue> {
        if from.kind != PRETAX || to.kind != TAX_FREE {
            return Err(issue(
                "conversion_not_allowed",
                "Only a pre-tax pension can be converted to a tax-free wrapper",
            ));
        }
        if !amount.is_finite() || amount < 0.0 {
            return Err(issue("conversion_amount", "A conversion amount must be zero or more"));
        }
        Ok(parts_for(from.owner, &[(Character::PensionTaxable, amount)]))
    }

    fn annuity_sources(&self) -> &[KindId] {
        &[]
    }

    fn annuity_purchase(
        &self,
        _ctx: &PeriodCtx,
        _from: &AccountView,
        _annuity: &AnnuityEvent,
        _when: YearMonth,
        _amount: f64,
        _tax_free_first: bool,
    ) -> Result<AnnuityFunding, Issue> {
        Err(issue("no_annuities", "The flat pack has no annuities"))
    }

    /// A main home is untaxed. Another property's gain is the proceeds less costs and the cost
    /// basis of the share sold, less the property's `gain_exempt_share` of it (#104), split among
    /// owners by share; with no basis entered, no gain is worked out and the pack warns.
    fn property_sale(&self, ctx: &PeriodCtx, sale: &PropertySale) -> IncomeParts {
        if sale.usage == PropertyUse::MainHome {
            return IncomeParts::default();
        }
        let Some(basis) = sale.cost_basis else {
            return IncomeParts {
                warnings: vec![warning("flat.property_basis_missing", ctx, None)],
                ..IncomeParts::default()
            };
        };
        // `prepare` checked the facts, so a reading that fails here can't happen; it exempts nothing.
        let exempt = PropertyData::parse(&sale.pack, "pack").map_or(0.0, |p| p.gain_exempt_share);
        let gain = sale.proceeds - sale.costs - basis * sale.share;
        let gain = if gain > 0.0 { gain * (1.0 - exempt) } else { gain };
        IncomeParts {
            parts: sale.owners.iter().map(|(p, share)| (p.clone(), Character::PropertyGain, gain * share)).collect(),
            ..IncomeParts::default()
        }
    }

    fn targets(&self) -> &[TargetSpec] {
        &self.targets
    }

    /// Room under the top of the zero-rate band. With no person, the room of everyone alive.
    fn target_room(
        &self,
        ctx: &PeriodCtx,
        target: &TargetId,
        person: Option<&PersonId>,
        income: &IncomeBreakdown,
    ) -> f64 {
        if target != ZERO_RATE_BAND_TARGET {
            return 0.0;
        }
        let band = self.band(ctx);
        let room = |p: &PersonId| (band - Self::income_of(income, p)).max(0.0);
        match person {
            Some(p) => room(p),
            None => ctx.alive.iter().map(room).sum(),
        }
    }

    fn end_period(&self, _ctx: &PeriodCtx, _accts: &[AccountView], _income: &IncomeBreakdown) -> PeriodEnd {
        PeriodEnd::default()
    }
}

/// The target the pack offers.
pub fn target_specs() -> Vec<TargetSpec> {
    vec![TargetSpec {
        id: ZERO_RATE_BAND_TARGET.to_owned(),
        scope: TargetScope::Person,
        label_key: "Top of the zero-rate band",
    }]
}
