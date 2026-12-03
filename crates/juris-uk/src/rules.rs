//! The UK pack's compiled rules. Access ages follow the milestones (uk.md §3.1, §13.3). Income tax
//! is computed (#75; uk.md §2, §5.2, §16.3, in [`crate::income_tax`]). Capital gains tax,
//! tax-free cash and the pension allowances, contribution relief and limits, the State Pension,
//! defined benefit schemes and the rules on death come with #76 and #77. Until then each hook that
//! stands in for them says so with a warning, and gains carry a tax line labelled as not computed,
//! so no result looks like a real UK one (AGENTS.md rule 15, docs/07 R5). Every hook is a pure
//! function of its arguments (R3).

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::{
    Access, AccountId, AccountView, AnnuityFunding, Character, ContributionRequest, ContributionResult, ConversionSpec,
    Date, EntitlementLump, EntitlementOutput, Growth, IncomeBreakdown, IncomeParts, Issue, KindId, Margin, PackEffects,
    PackState, PeriodCtx, PeriodEnd, PersonId, PropertySale, PropertyUse, Rules, StateLine, Succession,
    SurvivorChanges, TargetId, TargetSpec, TaxLine, TaxResult, Warning, YearMonth,
};
use serde_json::{Value, json};

use crate::book::Book;
use crate::income_tax::{self, Marriage, MarriageOutcome, PersonIncome, YearFigures};
use crate::kinds::{BENEFICIARY_DRAWDOWN, DC_WORKPLACE, LIFETIME_ISA, SCOTLAND, SIPP};
use crate::milestones::{lisa_open_for_period, pension_open_for_period};

/// The pack's state (uk.md §2.1 "Model at 1.0"): each person's gross relief-at-source
/// contributions in each tax year (§5.2), keyed by tax year so no start-of-year hook is needed
/// (docs/07 §6.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UkState {
    /// Gross relief-at-source contributions by person and tax year.
    pub ras_gross: BTreeMap<(PersonId, i32), f64>,
}

/// Changes to [`UkState`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UkEffects {
    /// Gross relief-at-source contributions to add, by person and tax year.
    pub ras_gross: Vec<(PersonId, i32, f64)>,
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
}

/// The rules for one plan.
#[derive(Clone, Debug)]
pub struct UkRules {
    book: Book,
    people: People,
    /// Warnings raised once for the run: what the pack does not compute.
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
    figures: YearFigures,
    marriage: Option<Marriage>,
}

impl UkRules {
    /// Rules from the run's figures, the household's facts, and the run-level warnings.
    pub fn new(book: Book, people: People, warnings: Vec<Warning>) -> Self {
        Self { book, people, warnings }
    }

    /// Everyone with income or alive in the period, their income by component, the year's figures
    /// and any Marriage Allowance election in force.
    fn year(&self, ctx: &PeriodCtx, income: &IncomeBreakdown) -> Year {
        let ids: BTreeSet<&PersonId> = income.by_person.keys().chain(ctx.alive.iter()).collect();
        let people: Vec<PersonId> = ids.into_iter().cloned().collect();
        let ras = ctx.state.get::<UkState>();
        let (incomes, gains) = people
            .iter()
            .map(|p| {
                let (mut inc, gains) = components(income.by_person.get(p));
                inc.ras_gross = ras.and_then(|s| s.ras_gross.get(&(p.clone(), ctx.tax_year))).copied().unwrap_or(0.0);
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
        Year { people, incomes, gains, figures, marriage }
    }
}

impl Rules for UkRules {
    fn initial_state(&self) -> PackState {
        PackState::new(UkState::default())
    }

    fn apply(&self, state: &mut PackState, effects: &PackEffects) {
        let (Some(state), Some(effects)) = (state.get_mut::<UkState>(), effects.get::<UkEffects>()) else { return };
        for (person, year, amount) in &effects.ras_gross {
            *state.ras_gross.entry((person.clone(), *year)).or_insert(0.0) += amount;
        }
    }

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
    /// `uk.pension_rules_not_applied` says so. What it does record is the member's gross
    /// contribution to a relief-at-source scheme, which extends their rate limits and reduces
    /// their adjusted net income in `tax` (uk.md §2.5, §5.2).
    fn contribute(
        &self,
        ctx: &PeriodCtx,
        _income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        req.iter()
            .map(|r| {
                let employee = r.employee.max(0.0);
                let ras = accts.iter().find(|a| *a.id == r.account).filter(|a| relief_at_source(a) && employee > 0.0);
                let effects = match ras {
                    Some(a) => {
                        PackEffects::new(UkEffects { ras_gross: vec![(a.owner.clone(), ctx.tax_year, employee)] })
                    }
                    None => PackEffects::none(),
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

    /// The UK has no required withdrawals.
    fn required_withdrawals(&self, _ctx: &PeriodCtx, _accts: &[AccountView]) -> Vec<(AccountId, f64)> {
        Vec::new()
    }

    /// Access is open for a period only if it is open for the whole period (uk.md §1): decided
    /// on the day the period starts. A workplace pension or SIPP is closed until the owner has
    /// reached the normal minimum pension age in force for the period, and closes again when that
    /// age rises (uk.md §3.1, Appendix E case 8). A Lifetime ISA withdrawal bears the withdrawal
    /// charge until a period that starts on or after the 60th birthday (uk.md §13.3). The rule
    /// that funds designated before 6 April 2028 keep paying (§9 Q7) comes with #76.
    fn access(&self, ctx: &PeriodCtx, acct: &AccountView) -> Access {
        let Some(birth) = self.people.births.get(acct.owner).copied() else { return Access::Open };
        match acct.kind.as_str() {
            DC_WORKPLACE | SIPP => {
                if pension_open_for_period(birth, ctx.start, &self.book) {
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

    /// Minimal (#76, #77): a pension withdrawal is all taxable pension income, with no tax-free
    /// cash yet; a beneficiary's drawdown from a member who died under 75 is tax-free (uk.md §6.2).
    /// An ISA or cash withdrawal is not income (§13.1, §16.1). A general investment account's
    /// withdrawal realises a gain at average cost (§14.2): X × (1 − B/V); with no basis no gain is
    /// worked out and the pack warns (`uk.gia_basis_missing`), as for a property sale.
    fn characterise(&self, ctx: &PeriodCtx, acct: &AccountView, gross: f64) -> IncomeParts {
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
        PeriodEnd { warnings, ..PeriodEnd::default() }
    }
}
