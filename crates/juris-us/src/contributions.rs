//! Contributions (us.md §11): the limits on what a person pays in, the employer's share, the
//! relief that takes pre-tax amounts off income, and the `PackMaximum` amount.
//!
//! **Order.** Each request's member amount is worked out first, in the order of the requests, then
//! each employer amount, so the employer fills what §415(c) leaves after every deferral (us.md
//! §11.2) and a match follows what the member was allowed to pay (#50).
//!
//! **What happens to an amount over a limit.** Where us.md says the excess is refused, it is
//! `refused`, with a warning that names the limit: the §402(g) and 457(b) deferral limits with
//! their catch-ups and the pay cap (§11.1), the Roth catch-up rule (§11.1), §415(c) (§11.2), the
//! §401(a)(17) pay limit on the employer's share (§11.3), the IRA limit, the IRA deduction's
//! phase-out and the Roth IRA's (§11.4), and employer money sent to a Roth 401(k) (§11.3, §8 U8).
//! Where us.md doesn't say, the excess is credited as asked, is not taken off income, and the
//! warning names the limit it is over: the SIMPLE IRA limits (§11.5), the SEP's 25% of pay
//! (§11.3), the HSA limit (§11.6), and employer money where the pack has no limit for it.

use std::collections::{BTreeMap, BTreeSet};

use retirecraft_core::model::account::Role;
use retirecraft_core::model::stream::overlap_fraction;
use retirecraft_core::{
    AccountId, AccountView, Character, ContributionRequest, ContributionResult, IncomeBreakdown, PackData, PackEffects,
    PeriodCtx, PersonId, Warning, YearMonth,
};
use serde_json::json;

use crate::accounts::{self, CatchUp};
use crate::figures::IRA_PHASEOUT_FLOOR;
use crate::kinds::{
    ACTIVE_PARTICIPANT_KINDS, GOV_457B, HSA, ROTH_401K, ROTH_IRA, SEP_IRA, SIMPLE_IRA, TRAD_401K, TRAD_IRA,
};
use crate::rules::{
    ACTIVE_PARTICIPANT_OVERRIDDEN, AccountFacts, Coverage, FilingStatus, Ledger, Planned, PlannedAmount, UsEffects,
    UsRules, UsState, about,
};

/// Amounts closer than this are the same.
const EPS: f64 = 0.005;

/// The share of the SEP employer's contribution limit in a person's pay (us.md §11.3
/// [S39 §402(h)(2)(A)]). A rate the statute fixes.
const SEP_SHARE_OF_PAY: f64 = 0.25;

/// One request's answer as it is worked out.
struct Draft {
    account: AccountId,
    owner: Option<PersonId>,
    /// The member's amount asked.
    asked: f64,
    /// The member's amount within the limits.
    member: f64,
    /// The member's amount over a limit us.md doesn't refuse: credited, with a warning.
    member_credited: f64,
    /// The employer's amount asked.
    employer_asked: f64,
    /// The employer's amount within the limits.
    employer: f64,
    /// The employer's amount over a limit us.md doesn't refuse: credited, with a warning.
    employer_credited: f64,
    ledger: Ledger,
    roth_basis: f64,
    warnings: Vec<Warning>,
}

impl Draft {
    fn result(self, tax_year: i32) -> ContributionResult {
        let member = self.member + self.member_credited;
        let employer = self.employer + self.employer_credited;
        let fx = UsEffects {
            ledger: self.owner.iter().map(|o| (o.clone(), tax_year, self.ledger)).collect(),
            basis_added: if self.roth_basis > 0.0 { vec![(self.account.clone(), self.roth_basis)] } else { Vec::new() },
            ..UsEffects::default()
        };
        let effects = if fx == UsEffects::default() { PackEffects::none() } else { PackEffects::new(fx) };
        ContributionResult {
            account: self.account,
            to_pot: member + employer,
            cost_to_member: member,
            refused: (self.asked - member).max(0.0) + (self.employer_asked - employer).max(0.0),
            effects,
            warnings: self.warnings,
        }
    }
}

fn earnings(income: &IncomeBreakdown, person: &PersonId) -> f64 {
    income.by_person.get(person).and_then(|m| m.get(&Character::Earnings)).copied().unwrap_or(0.0).max(0.0)
}

/// What the call has seen before a request: who is an active participant (us.md §11.4), and each
/// person's contributions in the requests already worked out.
#[derive(Clone, Copy)]
struct Seen<'a> {
    active: &'a BTreeSet<PersonId>,
    call: &'a BTreeMap<PersonId, Ledger>,
}

/// What a deferral request leaves (us.md §11.1): the ordinary part, the catch-up part, and what
/// each limit cut.
struct Deferral {
    ordinary: f64,
    catch_up: f64,
    over_limit: f64,
    roth_rule: f64,
    over_pay: f64,
    limit: f64,
    catch_up_limit: f64,
}

impl UsRules {
    /// A limit for the period: the tax year's figure, scaled for a stub.
    fn limit(&self, ctx: &PeriodCtx, name: &str) -> f64 {
        self.year_figures(ctx.tax_year).map_or(0.0, |y| y.get(name)) * self.share(ctx)
    }

    /// The least an IRA phase-out leaves unless it reaches zero: fixed in the statute, so a stub
    /// year does not scale it (us.md §11.4).
    pub(crate) fn phase_out_floor(&self, ctx: &PeriodCtx) -> f64 {
        self.year_figures(ctx.tax_year).map_or(0.0, |y| y.get(IRA_PHASEOUT_FLOOR))
    }

    fn catch_up_of(&self, ctx: &PeriodCtx, person: &PersonId) -> CatchUp {
        self.people.get(person).map_or(CatchUp::None, |p| accounts::catch_up(p.birth.year, ctx.tax_year))
    }

    /// The IRA limit for the person and year, traditional and Roth together, with the catch-up at
    /// 50 (us.md §11.4 [S42 §219(b)(5)(B)]).
    pub(crate) fn ira_limit(&self, ctx: &PeriodCtx, person: &PersonId) -> Option<f64> {
        self.people.get(person)?;
        let catch_up =
            if self.catch_up_of(ctx, person) == CatchUp::None { 0.0 } else { self.limit(ctx, "ira_catch_up") };
        Some(self.limit(ctx, "ira_limit") + catch_up)
    }

    /// The range over which the traditional IRA deduction phases out, if it does (us.md §11.4
    /// [S42 §219(g)(2)]): for an active participant, the single or joint range; for someone whose
    /// spouse is one, the spouse's range; otherwise none.
    pub(crate) fn deduction_range(&self, ctx: &PeriodCtx, active: bool, spouse_active: bool) -> Option<(f64, f64)> {
        let range = |from: &str, to: &str| (self.limit(ctx, from), self.limit(ctx, to));
        match (self.filing_status(ctx), active, spouse_active) {
            (FilingStatus::Single, true, _) => {
                Some(range("ira_deduction_phaseout_single_from", "ira_deduction_phaseout_single_to"))
            }
            (FilingStatus::MarriedFilingJointly, true, _) => {
                Some(range("ira_deduction_phaseout_joint_from", "ira_deduction_phaseout_joint_to"))
            }
            (FilingStatus::MarriedFilingJointly, false, true) => {
                Some(range("ira_deduction_phaseout_spouse_from", "ira_deduction_phaseout_spouse_to"))
            }
            _ => None,
        }
    }

    /// The range over which the Roth IRA limit phases out (us.md §11.4 [S43 §408A(c)(3)]).
    pub(crate) fn roth_range(&self, ctx: &PeriodCtx) -> (f64, f64) {
        match self.filing_status(ctx) {
            FilingStatus::Single => {
                (self.limit(ctx, "roth_ira_phaseout_single_from"), self.limit(ctx, "roth_ira_phaseout_single_to"))
            }
            FilingStatus::MarriedFilingJointly => {
                (self.limit(ctx, "roth_ira_phaseout_joint_from"), self.limit(ctx, "roth_ira_phaseout_joint_to"))
            }
        }
    }

    /// Whether the person's catch-ups must be Roth (us.md §11.1 [S40 §414(v)(7)(A)]): their wages
    /// for the year before were over that year's threshold. The year before the plan is a person
    /// fact; later years are the earnings `end_period` recorded, standing for wages from the
    /// employer that sponsors the plan (§8 U5).
    fn roth_catch_up_required(&self, ctx: &PeriodCtx, person: &PersonId) -> bool {
        let before = ctx.tax_year.saturating_sub(1);
        let recorded = ctx.state.get::<UsState>().and_then(|s| s.wages.get(&(person.clone(), before))).copied();
        match recorded {
            Some(wages) => {
                wages > self.year_figures(ctx.tax_year).map_or(f64::INFINITY, |y| y.get("roth_catch_up_wage_threshold"))
            }
            None => ctx.tax_year == self.facts.first_tax_year && self.facts.prior_wages_over.contains(person),
        }
    }

    /// A 401(k), 403(b) or governmental 457(b) deferral (us.md §11.1): the ordinary limit first,
    /// then the catch-up for the person's age in the year once the ordinary limit is reached
    /// (§9 Q37(a)); a pre-tax catch-up refused when it must be Roth; all within pay less the
    /// year's other deferrals.
    fn deferral(
        &self,
        ctx: &PeriodCtx,
        person: &PersonId,
        asked: f64,
        pay: f64,
        used: &Ledger,
        kind: &str,
    ) -> Deferral {
        let gov = kind == GOV_457B;
        let (limit, used_ordinary, used_catch_up) = if gov {
            (self.limit(ctx, "deferral_limit_457b"), used.deferrals_457, used.catch_up_457)
        } else {
            (self.limit(ctx, "elective_deferral_limit"), used.deferrals, used.catch_up)
        };
        let catch_up_limit = match self.catch_up_of(ctx, person) {
            CatchUp::None => 0.0,
            CatchUp::From50 => self.limit(ctx, "catch_up_50"),
            CatchUp::From60To63 => self.limit(ctx, "catch_up_60_63"),
        };
        let ordinary = asked.min((limit - used_ordinary).max(0.0));
        let mut catch_up = (asked - ordinary).min((catch_up_limit - used_catch_up).max(0.0));
        let over_limit = asked - ordinary - catch_up;
        // §11.1: the Roth catch-up rule covers 401(k), 403(b) and governmental 457(b) plans
        // [S40 §414(v)(7)(C)]; the pack can't move the amount to the Roth account (§8 U8).
        let roth_rule = if kind != ROTH_401K && catch_up > 0.0 && self.roth_catch_up_required(ctx, person) {
            std::mem::replace(&mut catch_up, 0.0)
        } else {
            0.0
        };
        let room = (pay - used.paid_from_pay()).max(0.0);
        let within = (ordinary + catch_up).min(room);
        let over_pay = ordinary + catch_up - within;
        let ordinary = ordinary.min(within);
        Deferral { ordinary, catch_up: within - ordinary, over_limit, roth_rule, over_pay, limit, catch_up_limit }
    }

    /// The SIMPLE IRA limits on a deferral (us.md §11.5): the plan's limit, within the person's
    /// §402(g) limit [S39 §402(g)(3)(D)], then its catch-up; within pay. Returns what is within and
    /// the limits.
    fn simple(
        &self,
        ctx: &PeriodCtx,
        person: &PersonId,
        asked: f64,
        pay: f64,
        used: &Ledger,
        higher: bool,
    ) -> (f64, f64, f64, f64) {
        let plan_limit = self.limit(ctx, if higher { "simple_deferral_limit_higher" } else { "simple_deferral_limit" });
        let room = (plan_limit - used.simple).min(self.limit(ctx, "elective_deferral_limit") - used.deferrals).max(0.0);
        // §11.5, §9 Q20: a higher-limit plan's catch-up is the same at every age from 50.
        let catch_up_limit = match (self.catch_up_of(ctx, person), higher) {
            (CatchUp::None, _) => 0.0,
            (_, true) => self.limit(ctx, "simple_catch_up_higher"),
            (CatchUp::From50, false) => self.limit(ctx, "simple_catch_up_50"),
            (CatchUp::From60To63, false) => self.limit(ctx, "simple_catch_up_60_63"),
        };
        let ordinary = asked.min(room);
        let catch_up = (asked - ordinary).min((catch_up_limit - used.simple_catch_up).max(0.0));
        let within = (ordinary + catch_up).min((pay - used.paid_from_pay()).max(0.0));
        let ordinary = ordinary.min(within);
        (ordinary, within - ordinary, plan_limit, catch_up_limit)
    }

    /// The HSA limit's room for the months of the request (us.md §11.6): the coverage's yearly
    /// figure for each month of HDHP coverage before Medicare [S44 §223(b)(1)–(2), (b)(7)], one
    /// family limit for the household (§9 Q22), plus the person's own $1,000 from 55
    /// [S44 §223(b)(3)]. Returns (base room, catch-up room).
    fn hsa_room(
        &self,
        ctx: &PeriodCtx,
        account: &AccountId,
        person: &PersonId,
        months: (YearMonth, YearMonth),
        call: &BTreeMap<PersonId, Ledger>,
    ) -> (f64, f64) {
        let facts = self.facts.accounts.get(account).cloned().unwrap_or_default();
        let Some(p) = self.people.get(person) else { return (0.0, 0.0) };
        if !facts.hdhp {
            return (0.0, 0.0);
        }
        // With year-to-date facts the year's limit is whole and the amounts already paid are counted,
        // so the months of coverage run from January (us.md §11.6, §11.8).
        let from =
            if self.full_year(ctx) { YearMonth { year: ctx.tax_year, month: 1 }.min(months.0) } else { months.0 };
        let covered = accounts::months_before(from, months.1, p.birth.month_reaching_age(65)) / 12.0;
        let used = |q: &PersonId| self.ledger(ctx, q).plus(&call.get(q).copied().unwrap_or_default());
        let year = self.year_figures(ctx.tax_year);
        let figure = |name: &str| year.map_or(0.0, |y| y.get(name));
        let base = match facts.coverage {
            Some(Coverage::Family) => {
                let household: f64 = self.people.keys().map(|q| used(q).hsa_family).sum();
                figure("hsa_family") * covered - household
            }
            Some(Coverage::SelfOnly) => figure("hsa_self_only") * covered - used(person).hsa_self,
            None => 0.0,
        };
        let catch_up = if ctx.tax_year.saturating_sub(p.birth.year) >= 55 { figure("hsa_catch_up_55") } else { 0.0 };
        (base.max(0.0), (catch_up * covered - used(person).hsa_catch_up).max(0.0))
    }

    /// Adds an HSA amount within the room to the ledger, base first (us.md §11.6). Returns what
    /// fit.
    fn hsa_fill(&self, account: &AccountId, amount: f64, room: (f64, f64), ledger: &mut Ledger) -> f64 {
        let base = amount.min(room.0);
        let catch_up = (amount - base).min(room.1);
        match self.facts.accounts.get(account).and_then(|a| a.coverage) {
            Some(Coverage::Family) => ledger.hsa_family += base,
            _ => ledger.hsa_self += base,
        }
        ledger.hsa_catch_up += catch_up;
        base + catch_up
    }

    /// The person's pay for the limits that count it: the period's earnings and, in a stub first
    /// year with year-to-date facts, the wages already earned that year (us.md §11.8; the deferrals
    /// already made are in the ledger, so the pay they came from must be too).
    fn pay_of(&self, ctx: &PeriodCtx, income: &IncomeBreakdown, person: &PersonId) -> f64 {
        earnings(income, person) + self.year_to_date(ctx, person).map_or(0.0, |y| y.earnings.max(0.0))
    }

    /// The pay a deferral may come from (us.md §11.1, §11.5): the period's earnings, and of the wages
    /// already earned this year only what the deferrals already made came out of. A deferral comes
    /// out of pay the period pays, so wages to date make no room for new ones.
    fn deferral_pay(&self, ctx: &PeriodCtx, income: &IncomeBreakdown, person: &PersonId) -> f64 {
        let before = self
            .year_to_date(ctx, person)
            .map_or(0.0, |y| y.earnings.max(0.0).min(y.pre_tax_deferrals.max(0.0) + y.roth_deferrals.max(0.0)));
        earnings(income, person) + before
    }

    /// The pay an IRA contribution may come from (us.md §11.4 [S42 §219(b)(1), (c)]): the person's
    /// earnings, or under joint filing the couple's, less the other spouse's IRA contributions.
    fn ira_pay(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        person: &PersonId,
        call: &BTreeMap<PersonId, Ledger>,
    ) -> f64 {
        let own = self.pay_of(ctx, income, person);
        match self.spouse(ctx, person) {
            Some(spouse) => {
                let theirs = self.ledger(ctx, spouse).plus(&call.get(spouse).copied().unwrap_or_default()).ira;
                own + self.pay_of(ctx, income, spouse) - theirs
            }
            None => own,
        }
    }

    /// The room an IRA request has (us.md §11.4): the combined limit and pay first, then the
    /// phase-out its kind is subject to. Returns (room within the combined limit and pay, room
    /// after the phase-out, the limit).
    fn ira_room(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        person: &PersonId,
        kind: &str,
        active: &BTreeSet<PersonId>,
        call: &BTreeMap<PersonId, Ledger>,
    ) -> (f64, f64, f64) {
        let used = self.ledger(ctx, person).plus(&call.get(person).copied().unwrap_or_default());
        let limit = self.ira_limit(ctx, person).unwrap_or(0.0);
        let combined = (limit - used.ira).min(self.ira_pay(ctx, income, person, call) - used.ira).max(0.0);
        let members = self.members(ctx, person);
        let floor = self.phase_out_floor(ctx);
        let phased = if kind == ROTH_IRA {
            let (from, to) = self.roth_range(ctx);
            let magi = self.ira_magi(ctx, income, &members, call, true);
            accounts::phased(limit, magi, from, to, floor) - used.ira_roth
        } else {
            let spouse_active = self.spouse(ctx, person).is_some_and(|s| active.contains(s));
            match self.deduction_range(ctx, active.contains(person), spouse_active) {
                Some((from, to)) => {
                    let magi = self.ira_magi(ctx, income, &members, call, false);
                    accounts::phased(limit, magi, from, to, floor) - used.ira_deducted
                }
                None => f64::INFINITY,
            }
        };
        (combined, phased.max(0.0).min(combined), limit)
    }

    /// The member's part of one request (us.md §11.1, §11.4–§11.6).
    fn member_part(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        r: &ContributionRequest,
        seen: Seen,
        d: &mut Draft,
    ) {
        let Seen { active, call } = seen;
        let owner = acct.owner;
        let kind = acct.kind.as_str();
        let asked = d.asked;
        let used = self.ledger(ctx, owner).plus(&call.get(owner).copied().unwrap_or_default());
        let pay = self.deferral_pay(ctx, income, owner);
        let warn = |d: &mut Draft, code: &'static str, data: serde_json::Value| {
            d.warnings.push(about(ctx, code, owner, acct.id, data));
        };
        match kind {
            TRAD_401K | ROTH_401K | GOV_457B => {
                let x = self.deferral(ctx, owner, asked, pay, &used, kind);
                let within = x.ordinary + x.catch_up;
                d.member = within;
                // The data names the limit as a literal, and says whether a catch-up is allowed at this age, so
                // the warning's text can name both.
                let has_catch_up = x.catch_up_limit > EPS;
                if x.over_limit > EPS && kind == GOV_457B {
                    warn(
                        d,
                        "us.deferral_limit",
                        json!({
                            "limit": "deferral_limit_457b", "amount": x.limit, "catch_up": x.catch_up_limit,
                            "has_catch_up": has_catch_up, "refused": x.over_limit,
                        }),
                    );
                } else if x.over_limit > EPS {
                    warn(
                        d,
                        "us.deferral_limit",
                        json!({
                            "limit": "elective_deferral_limit", "amount": x.limit, "catch_up": x.catch_up_limit,
                            "has_catch_up": has_catch_up, "refused": x.over_limit,
                        }),
                    );
                }
                if x.roth_rule > EPS {
                    warn(d, "us.roth_catch_up_required", json!({ "refused": x.roth_rule }));
                }
                if x.over_pay > EPS {
                    warn(
                        d,
                        "us.deferral_limit",
                        json!({ "limit": "compensation", "amount": pay, "refused": x.over_pay }),
                    );
                }
                if kind == GOV_457B {
                    d.ledger.deferrals_457 += x.ordinary;
                    d.ledger.catch_up_457 += x.catch_up;
                } else {
                    d.ledger.deferrals += x.ordinary;
                    d.ledger.catch_up += x.catch_up;
                    // §11.2: deferrals count toward §415(c); catch-ups don't [S40 §414(v)(3)(A)].
                    d.ledger.additions += x.ordinary;
                }
                if kind == ROTH_401K {
                    d.roth_basis += within;
                } else {
                    d.ledger.pre_tax += within;
                    d.ledger.deferred_wages += within;
                    // us.md §17.13: New Jersey takes 401(k) deferrals off wages, not 403(b) ones.
                    if kind == TRAD_401K && !self.facts.accounts.get(acct.id).is_some_and(|a| a.is_403b) {
                        d.ledger.deferred_401k += within;
                    }
                }
            }
            SIMPLE_IRA => {
                let higher = self.facts.accounts.get(acct.id).is_some_and(|a| a.higher_limit);
                let (ordinary, catch_up, limit, catch_up_limit) = self.simple(ctx, owner, asked, pay, &used, higher);
                d.member = ordinary + catch_up;
                let over = asked - d.member;
                // §11.8: on `PackMaximum` the excess is refused; otherwise credited (§11.5). The data says
                // which as its `outcome`, so the warning's text can tell them apart.
                let refused = self.on_maximum(acct.id);
                if !refused {
                    d.member_credited = over;
                }
                let has_catch_up = catch_up_limit > EPS;
                if over > EPS && refused {
                    warn(
                        d,
                        "us.simple_deferral_limit",
                        json!({
                            "limit": limit, "catch_up": catch_up_limit, "has_catch_up": has_catch_up,
                            "compensation": pay, "outcome": "refused", "refused": over,
                        }),
                    );
                } else if over > EPS {
                    warn(
                        d,
                        "us.simple_deferral_limit",
                        json!({
                            "limit": limit, "catch_up": catch_up_limit, "has_catch_up": has_catch_up,
                            "compensation": pay, "outcome": "credited", "credited": over,
                        }),
                    );
                }
                d.ledger.simple += ordinary;
                d.ledger.deferrals += ordinary;
                d.ledger.simple_catch_up += catch_up;
                d.ledger.pre_tax += d.member;
                d.ledger.deferred_wages += d.member;
            }
            TRAD_IRA | ROTH_IRA => {
                let (combined, room, limit) = self.ira_room(ctx, income, owner, kind, active, call);
                let capped = asked.min(combined);
                let within = capped.min(room);
                d.member = within;
                if asked - capped > EPS {
                    warn(d, "us.ira_limit", json!({ "limit": limit, "refused": asked - capped }));
                }
                if capped - within > EPS && kind == ROTH_IRA {
                    warn(d, "us.roth_ira_income_limit", json!({ "refused": capped - within }));
                } else if capped - within > EPS {
                    warn(d, "us.ira_not_deductible", json!({ "refused": capped - within }));
                }
                d.ledger.ira += within;
                if kind == ROTH_IRA {
                    d.ledger.ira_roth += within;
                    d.roth_basis += within;
                } else {
                    d.ledger.ira_deducted += within;
                    d.ledger.pre_tax += within;
                }
            }
            HSA => {
                let room = self.hsa_room(ctx, acct.id, owner, r.months, call);
                let fit = self.hsa_fill(acct.id, asked, room, &mut d.ledger);
                d.member = fit;
                let over = asked - fit;
                // §11.8: on `PackMaximum` the excess is refused; otherwise credited (§11.6), as the
                // data's `outcome` says.
                let refused = self.on_maximum(acct.id);
                if !refused {
                    d.member_credited = over;
                }
                d.ledger.pre_tax += fit;
                let room = room.0 + room.1;
                if over > EPS && refused {
                    warn(d, "us.hsa_limit", json!({ "room": room, "outcome": "refused", "refused": over }));
                } else if over > EPS {
                    warn(d, "us.hsa_limit", json!({ "room": room, "outcome": "credited", "credited": over }));
                }
            }
            SEP_IRA => {
                // Only the employer pays into a SEP in the model (us.md §11.3); the member's money
                // is credited with no limit and no deduction.
                d.member_credited = asked;
                if asked > EPS {
                    warn(d, "us.sep_member_contribution_not_modelled", json!({ "credited": asked }));
                }
            }
            _ => d.member = asked,
        }
    }

    /// The employer's part of one request (us.md §11.2, §11.3, §11.6), after every member's part.
    fn employer_part(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        r: &ContributionRequest,
        call: &BTreeMap<PersonId, Ledger>,
        d: &mut Draft,
    ) {
        let owner = acct.owner;
        let kind = acct.kind.as_str();
        // The match is a share of the period's pay; the year's limits count the wages to date too
        // (us.md §11.2, §11.3, §3.8 "Stub period").
        let pay = earnings(income, owner);
        let year_pay = self.pay_of(ctx, income, owner);
        let warn = |d: &mut Draft, code: &'static str, data: serde_json::Value| {
            d.warnings.push(about(ctx, code, owner, acct.id, data));
        };
        // The match follows what the member was allowed to pay (#50).
        let tiers =
            self.facts.accounts.get(acct.id).and_then(|a| a.employer.as_ref()).map_or(&[][..], |e| e.tiers.as_slice());
        let mut employer = accounts::employer_for(d.asked, d.employer_asked, d.member + d.member_credited, pay, tiers);
        if d.employer_asked - employer > EPS {
            warn(d, "us.match_follows_member", json!({ "refused": d.employer_asked - employer }));
        }
        if employer <= 0.0 {
            return;
        }
        let plan = matches!(kind, TRAD_401K | ROTH_401K | GOV_457B | SEP_IRA | SIMPLE_IRA);
        // §11.3: a plan counts no more pay than §401(a)(17) allows, and every employer rule is a
        // share of pay, so the share it reaches is scaled down. In a SIMPLE IRA the limit reaches
        // only the 2% non-elective contribution, not the match [S46 §408(p)(2)(B)(ii)].
        let counted = self.limit(ctx, "compensation_limit");
        if plan && year_pay > counted && year_pay > 0.0 {
            let reached = if kind == SIMPLE_IRA {
                let fixed =
                    self.facts.accounts.get(acct.id).and_then(|a| a.employer.as_ref()).map_or(0.0, |e| e.fixed_percent);
                (fixed.max(0.0) * pay).min(employer)
            } else {
                employer
            };
            let cut = reached * (1.0 - counted / year_pay);
            warn(d, "us.compensation_limit", json!({ "limit": counted, "refused": cut }));
            employer -= cut;
        }
        let used = self.ledger(ctx, owner).plus(&call.get(owner).copied().unwrap_or_default());
        match kind {
            ROTH_401K => {
                // §11.3, §8 U8: employer money lands pre-tax; the pack can't send it there.
                warn(d, "us.employer_to_pre_tax", json!({ "refused": employer }));
            }
            TRAD_401K | SEP_IRA => {
                // §11.2: the employer fills what §415(c) leaves, the lesser of the dollar limit and
                // pay [S41 §415(c)(1)], across the person's 401(k), 403(b) and SEP accounts (§8 U5).
                let room = (self.limit(ctx, "annual_additions_limit").min(year_pay) - used.additions).max(0.0);
                let fit = employer.min(room);
                if employer - fit > EPS {
                    warn(d, "us.annual_additions_limit", json!({ "room": room, "refused": employer - fit }));
                }
                d.ledger.additions += fit;
                d.ledger.plan_active = true;
                if kind == SEP_IRA {
                    // §11.3 [S39 §402(h)(2)]: no more than 25% of pay, which us.md doesn't say to
                    // refuse.
                    let sep_room = (SEP_SHARE_OF_PAY * year_pay.min(counted) - used.sep).max(0.0);
                    let within = fit.min(sep_room);
                    d.employer = within;
                    d.employer_credited = fit - within;
                    d.ledger.sep += fit;
                    if d.employer_credited > EPS {
                        warn(d, "us.sep_limit", json!({ "limit": sep_room, "credited": d.employer_credited }));
                    }
                } else {
                    d.employer = fit;
                }
            }
            SIMPLE_IRA => {
                // §11.3: the rule is tested against the statute once a run.
                d.employer = employer;
                d.ledger.plan_active = true;
            }
            HSA => {
                // §11.6, §9 Q22: employer money counts toward the same limit, after the member's,
                // which `call` already holds.
                let room = self.hsa_room(ctx, acct.id, owner, r.months, call);
                let fit = self.hsa_fill(acct.id, employer, room, &mut d.ledger);
                d.employer = fit;
                d.employer_credited = employer - fit;
                if d.employer_credited > EPS {
                    warn(
                        d,
                        "us.hsa_limit",
                        json!({ "room": room.0 + room.1, "outcome": "credited", "credited": d.employer_credited }),
                    );
                }
            }
            _ => {
                // A 457(b), an IRA, a brokerage account or savings: us.md sets no limit on
                // employer money here, so it is credited as asked.
                d.employer_credited = employer;
                warn(d, "us.employer_contribution_not_limited", json!({ "credited": employer }));
            }
        }
    }

    /// The contribution limits, relief and the employer's share for a period (us.md §11; the
    /// module's doc).
    pub(crate) fn contribute_all(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> Vec<ContributionResult> {
        let view = |r: &ContributionRequest| accts.iter().find(|a| *a.id == r.account);
        let (mut call, mut drafts) = self.member_pass(ctx, income, accts, req);
        for (d, r) in drafts.iter_mut().zip(req) {
            match view(r) {
                Some(a) => {
                    let before = d.ledger;
                    self.employer_part(ctx, income, a, r, &call, d);
                    let added = Ledger { plan_active: d.ledger.plan_active, ..d.ledger.minus(&before) };
                    let entry = call.entry(a.owner.clone()).or_default();
                    *entry = entry.plus(&added);
                }
                None => d.employer = d.employer_asked,
            }
        }
        // §11.4: a person who said they are not an active participant, in a year with plan money,
        // is one all the same, and is told so once, on their first request.
        for person in ctx.alive {
            let plan_money = self.ledger(ctx, person).plan_active || call.get(person).is_some_and(|l| l.plan_active);
            if plan_money
                && self.facts.active_participant.get(person) == Some(&false)
                && let Some(d) = drafts.iter_mut().find(|d| d.owner.as_ref() == Some(person))
            {
                d.warnings.push(Warning {
                    code: ACTIVE_PARTICIPANT_OVERRIDDEN,
                    period: Some(ctx.period),
                    person: Some(person.clone()),
                    account: None,
                    data: json!({ "fact": false, "used": true }),
                });
            }
        }
        drafts.into_iter().map(|d| d.result(ctx.tax_year)).collect()
    }

    /// Who is an active participant for the IRA deduction in the period (us.md §11.4;
    /// [`UsRules::is_active_participant`]): plan money is money already paid this tax year, or asked
    /// in `req`, into a 401(k), 403(b), SEP or SIMPLE IRA.
    fn active_participants(
        &self,
        ctx: &PeriodCtx,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> BTreeSet<PersonId> {
        let asked = |p: &PersonId| {
            req.iter().any(|r| {
                accts.iter().find(|a| *a.id == r.account).is_some_and(|a| {
                    a.owner == p && ACTIVE_PARTICIPANT_KINDS.contains(&a.kind.as_str()) && r.employee + r.employer > 0.0
                })
            })
        };
        ctx.alive
            .iter()
            .filter(|p| self.is_active_participant(ctx, p, self.ledger(ctx, p).plan_active || asked(p)))
            .cloned()
            .collect()
    }

    /// The members' parts of every request (us.md §11.1, §11.4–§11.6) in the order `contribute`
    /// works them: in turn, IRA requests last, so the AGI their phase-outs test is net of the
    /// period's deferrals (§11.4 [S42 §219(g)(3)(A)]). Returns each person's ledger for the call,
    /// and the drafts in the requests' order. A request with money into a 401(k), 403(b), SEP or
    /// SIMPLE IRA marks its owner's year as one with plan money (§11.4), as `end_period` reads it.
    fn member_pass(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        accts: &[AccountView],
        req: &[ContributionRequest],
    ) -> (BTreeMap<PersonId, Ledger>, Vec<Draft>) {
        let view = |r: &ContributionRequest| accts.iter().find(|a| *a.id == r.account);
        let active = self.active_participants(ctx, accts, req);
        let mut call: BTreeMap<PersonId, Ledger> = BTreeMap::new();
        let is_ira = |r: &ContributionRequest| view(r).is_some_and(|a| matches!(a.kind.as_str(), TRAD_IRA | ROTH_IRA));
        let mut order: Vec<usize> = (0..req.len()).collect();
        order.sort_by_key(|i| req.get(*i).is_some_and(is_ira));
        let mut drafts: Vec<Option<Draft>> = req.iter().map(|_| None).collect();
        for i in order {
            let Some(r) = req.get(i) else { continue };
            let mut d = Draft {
                account: r.account.clone(),
                owner: view(r).map(|a| a.owner.clone()),
                asked: r.employee.max(0.0),
                member: 0.0,
                member_credited: 0.0,
                employer_asked: r.employer.max(0.0),
                employer: 0.0,
                employer_credited: 0.0,
                ledger: Ledger::default(),
                roth_basis: 0.0,
                warnings: Vec::new(),
            };
            match view(r) {
                Some(a) => {
                    self.member_part(ctx, income, a, r, Seen { active: &active, call: &call }, &mut d);
                    if ACTIVE_PARTICIPANT_KINDS.contains(&a.kind.as_str()) && r.employee + r.employer > 0.0 {
                        d.ledger.plan_active = true;
                    }
                    let entry = call.entry(a.owner.clone()).or_default();
                    *entry = entry.plus(&d.ledger);
                }
                None => d.member = d.asked,
            }
            if let Some(slot) = drafts.get_mut(i) {
                *slot = Some(d);
            }
        }
        (call, drafts.into_iter().flatten().collect())
    }

    /// Whether the scenario puts `account` on `PackMaximum` (us.md §11.8).
    pub(crate) fn on_maximum(&self, account: &AccountId) -> bool {
        self.facts.planned.iter().any(|p| p.account == *account && p.amount == PlannedAmount::Maximum)
    }

    /// The most the member may pay into `acct` this period under federal law, not counting
    /// employer money (us.md §11.8): their room for the account's kind left this tax year, with
    /// catch-ups, within pay (except for an HSA, and an IRA under §219(c)), after what the
    /// period's other requests will take first ([`UsRules::requests_ahead`]). A stub period's
    /// limits are scaled by its share of the year (§11.8). A pre-tax account leaves out a catch-up
    /// that must be Roth (§11.1). An HSA's room is less the employer money that lands under the
    /// same limit. A SEP (employer money only), a brokerage account and savings have no maximum in
    /// law: `None`, and the core says so.
    pub(crate) fn maximum(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        acct: &AccountView,
        months: (YearMonth, YearMonth),
    ) -> Option<f64> {
        let known = self.maxima_before(ctx, income, acct.id, months);
        self.room(ctx, income, acct.id, months, &known)
    }

    /// Where `contribute` works an account's member request: non-IRA accounts in plan order,
    /// then IRAs in plan order (us.md §11.4). An account with no planned contribution comes after
    /// the planned ones of its group.
    fn rank(&self, account: &AccountId) -> (bool, usize) {
        let ira = self.facts.accounts.get(account).is_some_and(|a| matches!(a.kind.as_str(), TRAD_IRA | ROTH_IRA));
        let position = self.facts.planned.iter().position(|p| p.account == *account).unwrap_or(usize::MAX);
        (ira, position)
    }

    /// The maximum of each `PackMaximum` account that `contribute` works before `target`, in one
    /// pass in that order, each seeing the ones before it (us.md §11.8).
    fn maxima_before(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        target: &AccountId,
        months: (YearMonth, YearMonth),
    ) -> BTreeMap<AccountId, f64> {
        let mut order: Vec<&AccountId> = Vec::new();
        for p in &self.facts.planned {
            if p.amount == PlannedAmount::Maximum && !order.contains(&&p.account) {
                order.push(&p.account);
            }
        }
        order.sort_by_key(|id| self.rank(id));
        let limit = self.rank(target);
        let mut known = BTreeMap::new();
        for id in order {
            if id == target || self.rank(id) >= limit {
                break;
            }
            let most = self.room(ctx, income, id, months, &known).unwrap_or(0.0);
            known.insert(id.clone(), most);
        }
        known
    }

    /// The employer's share the core builds for a member amount of `member` (docs/07 §5.3): a
    /// fixed share of pay and a match, while the owner works.
    fn employer_estimate(&self, ctx: &PeriodCtx, income: &IncomeBreakdown, facts: &AccountFacts, member: f64) -> f64 {
        let salary = earnings(income, &facts.owner);
        match &facts.employer {
            Some(rule) if salary > 0.0 && self.working_share(ctx, &facts.owner) > 0.0 => {
                (rule.fixed_percent.max(0.0) + accounts::matched(&rule.tiers, member / salary)) * salary
            }
            _ => 0.0,
        }
    }

    /// The member's room in `account` after the requests ahead of it, `known` holding the
    /// maximum of each `PackMaximum` account ahead ([`UsRules::maximum`]).
    fn room(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        account: &AccountId,
        months: (YearMonth, YearMonth),
        known: &BTreeMap<AccountId, f64>,
    ) -> Option<f64> {
        let facts = self.facts.accounts.get(account)?;
        let owner = &facts.owner;
        let kind = facts.kind.as_str();
        if !matches!(kind, TRAD_401K | ROTH_401K | GOV_457B | SIMPLE_IRA | TRAD_IRA | ROTH_IRA | HSA) {
            return None;
        }
        let ahead = self.requests_ahead(ctx, income, account, months, known);
        let roles: Vec<(AccountId, PersonId, String, PackData)> = ahead
            .iter()
            .filter_map(|r| {
                let f = self.facts.accounts.get(&r.account)?;
                Some((r.account.clone(), f.owner.clone(), f.kind.clone(), PackData::default()))
            })
            .collect();
        let views: Vec<AccountView> = roles
            .iter()
            .map(|(id, owner, kind, pack)| AccountView {
                id,
                owner,
                kind,
                role: Role::Other,
                balance: 0.0,
                cost_basis: None,
                pack,
            })
            .collect();
        let (call, _) = self.member_pass(ctx, income, &views, &ahead);
        let used = self.ledger(ctx, owner).plus(&call.get(owner).copied().unwrap_or_default());
        let pay = self.deferral_pay(ctx, income, owner);
        let most = match kind {
            TRAD_401K | ROTH_401K | GOV_457B => {
                let x = self.deferral(ctx, owner, f64::INFINITY, pay, &used, kind);
                x.ordinary + x.catch_up
            }
            SIMPLE_IRA => {
                let (ordinary, catch_up, _, _) = self.simple(ctx, owner, f64::INFINITY, pay, &used, facts.higher_limit);
                ordinary + catch_up
            }
            TRAD_IRA | ROTH_IRA => {
                // Every request the core sends with this one counts toward who is an active
                // participant; for an IRA, each other kind's request is among `ahead`.
                let active = self.active_participants(ctx, &views, &ahead);
                self.ira_room(ctx, income, owner, kind, &active, &call).1
            }
            _ => {
                // §11.6, §9 Q22: the employer money that lands under the same limit comes off: other
                // HSAs' (the owner's own, and any family-coverage HSA in the household under a family
                // limit), and this account's fixed share and its match on the member's amount.
                let room = self.hsa_room(ctx, account, owner, months, &call);
                let family = facts.coverage == Some(Coverage::Family);
                let others: f64 = self
                    .facts
                    .accounts
                    .iter()
                    .filter(|(id, f)| {
                        *id != account
                            && f.kind == HSA
                            && (f.owner == *owner || (family && f.coverage == Some(Coverage::Family)))
                    })
                    .map(|(id, f)| {
                        let member: f64 = self
                            .facts
                            .planned
                            .iter()
                            .filter(|p| p.account == *id)
                            .map(|p| self.planned_amount(ctx, income, p, known))
                            .sum();
                        self.employer_estimate(ctx, income, f, member)
                    })
                    .sum();
                let left = room.0 + room.1 - others;
                let total = |m: f64| m + self.employer_estimate(ctx, income, facts, m);
                if left <= 0.0 {
                    0.0
                } else if total(left) <= left {
                    left
                } else {
                    // The largest member amount whose total with its employer money fits: the
                    // total rises with the member's amount, so halve the interval.
                    let (mut lo, mut hi) = (0.0, left);
                    for _ in 0..60 {
                        let mid = 0.5 * (lo + hi);
                        if total(mid) <= left { lo = mid } else { hi = mid }
                    }
                    lo
                }
            }
        };
        Some(most.max(0.0))
    }

    /// The member requests the core will send this period that `contribute` works out before
    /// `account`'s ([`UsRules::rank`]), estimated from the scenario's planned contributions (us.md
    /// §11.8): the account's own other rules, and every planned contribution to an account
    /// ranked before it. A `PackMaximum` rule ahead asks for its maximum in `known`. Each request
    /// carries the employer's share as the core builds it, which only decides who is an active
    /// participant.
    ///
    /// This follows the core's step 2 (docs/07 §5.3) closely but not exactly: earnings stand in for
    /// the salary the core reads, the working share of the period is taken from the retirement
    /// month, and a `PackMaximum` rule's share of a period it covers only in part is its share of
    /// the months. Contributions whose dates couldn't be resolved, or that an event scales, are
    /// counted at their planned amount or not at all, and the run says so
    /// ([`crate::rules::PACK_MAXIMUM_ESTIMATED`]).
    fn requests_ahead(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        account: &AccountId,
        months: (YearMonth, YearMonth),
        known: &BTreeMap<AccountId, f64>,
    ) -> Vec<ContributionRequest> {
        let target = self.rank(account);
        let mut by_account: Vec<(AccountId, f64)> = Vec::new();
        for p in &self.facts.planned {
            let ahead =
                if p.account == *account { p.amount != PlannedAmount::Maximum } else { self.rank(&p.account) < target };
            if !ahead {
                continue;
            }
            let amount = self.planned_amount(ctx, income, p, known);
            match by_account.iter_mut().find(|(id, _)| *id == p.account) {
                Some((_, sum)) => *sum += amount,
                None => by_account.push((p.account.clone(), amount)),
            }
        }
        by_account
            .into_iter()
            .filter_map(|(id, employee)| {
                let facts = self.facts.accounts.get(&id)?;
                let employer = self.employer_estimate(ctx, income, facts, employee);
                Some(ContributionRequest { account: id, employee, employer, months })
            })
            .collect()
    }

    /// The share of the period the person works: up to their retirement month, as the core counts
    /// it for a percentage of earnings (docs/07 §5.3).
    fn working_share(&self, ctx: &PeriodCtx, person: &PersonId) -> f64 {
        self.people.get(person).map_or(0.0, |p| overlap_fraction(ctx.start, ctx.end, ctx.start, p.retirement))
    }

    /// The member's amount one planned contribution asks for in the period ([`requests_ahead`]);
    /// a `PackMaximum` rule's is its maximum in `known`, or nothing if it isn't there.
    ///
    /// [`requests_ahead`]: UsRules::requests_ahead
    fn planned_amount(
        &self,
        ctx: &PeriodCtx,
        income: &IncomeBreakdown,
        p: &Planned,
        known: &BTreeMap<AccountId, f64>,
    ) -> f64 {
        let Ok((start, end)) = p.window else { return 0.0 };
        let active = overlap_fraction(ctx.start, ctx.end, start, end);
        if active <= 0.0 {
            return 0.0;
        }
        let Some(owner) = self.facts.accounts.get(&p.account).map(|a| &a.owner) else { return 0.0 };
        let amount = match &p.amount {
            // The core scales a flat amount by the period's fraction (docs/07 §5.3), not by the
            // year-to-date mode's whole-year share.
            PlannedAmount::Flat(by_year) => {
                by_year.get(&ctx.tax_year).copied().unwrap_or(0.0) * active * Self::period_fraction(ctx)
            }
            PlannedAmount::Percent { percent, step_up, from } => {
                let working = self.working_share(ctx, owner);
                if working <= 0.0 {
                    0.0
                } else {
                    let years = (from.months_until(ctx.start).max(0) / 12) as f64;
                    let rate = step_up.map_or(*percent, |s| (percent + s.points_per_year * years).min(s.cap));
                    rate.max(0.0) * earnings(income, owner) * (active / working).min(1.0)
                }
            }
            PlannedAmount::Maximum => known.get(&p.account).copied().unwrap_or(0.0) * active,
        };
        amount.max(0.0)
    }
}

impl Ledger {
    /// `self` less `other`, field by field; `plan_active` is kept from `self`.
    fn minus(&self, other: &Ledger) -> Ledger {
        Ledger {
            deferrals: self.deferrals - other.deferrals,
            catch_up: self.catch_up - other.catch_up,
            deferrals_457: self.deferrals_457 - other.deferrals_457,
            catch_up_457: self.catch_up_457 - other.catch_up_457,
            simple: self.simple - other.simple,
            simple_catch_up: self.simple_catch_up - other.simple_catch_up,
            additions: self.additions - other.additions,
            sep: self.sep - other.sep,
            ira: self.ira - other.ira,
            ira_roth: self.ira_roth - other.ira_roth,
            ira_deducted: self.ira_deducted - other.ira_deducted,
            hsa_self: self.hsa_self - other.hsa_self,
            hsa_family: self.hsa_family - other.hsa_family,
            hsa_catch_up: self.hsa_catch_up - other.hsa_catch_up,
            pre_tax: self.pre_tax - other.pre_tax,
            converted: self.converted - other.converted,
            plan_active: self.plan_active,
            deferred_wages: self.deferred_wages - other.deferred_wages,
            deferred_401k: self.deferred_401k - other.deferred_401k,
            pa_taxable: self.pa_taxable - other.pa_taxable,
        }
    }
}
