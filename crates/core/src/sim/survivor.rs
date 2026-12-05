// Ported from `crates/engine/src/sim/survivor.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: the widow(er)'s benefit goes to the US pack; a continuation is the survivor's income
// (owner = the survivor), not the household's, and is made only when someone outlives the owner;
// the step-down applies only when someone survives the first death; a death is the month after the
// death month (`AtDeath`, #29); what happens to the deceased's accounts is the pack's `on_death`
// (C5), applied here from the period after the death.
//
//! What happens at a death (docs/07 §7.2): the survivor continuation of streams and the expense
//! step-down stay in the core; what happens to the deceased's accounts is the pack's `on_death`
//! (§6.1, C5, C8), whose changes [`apply_successions`] makes from the next period.

use std::collections::BTreeMap;

use crate::issue::Warning;
use crate::juris::{Succession, SurvivorChanges};
use crate::model::account::Role;
use crate::model::ids::{KindId, PersonId};
use crate::solve::DrawAccount;
use crate::time::YearMonth;

use super::{ResolvedStream, push_warning};

/// The person who outlives `who`: the first, in plan order, whose death month is later.
pub(crate) fn survivor_of<'a>(deaths: &'a [(PersonId, YearMonth)], who: &PersonId) -> Option<&'a PersonId> {
    let died = deaths.iter().find(|(p, _)| p == who).map(|(_, d)| *d)?;
    deaths.iter().find(|(p, d)| p != who && *d > died).map(|(p, _)| p)
}

/// The reduced continuations of every stream that carries a `survivor_percentage` (a pension's
/// survivor annuity), and the end of each such stream's full amount moved to the owner's death.
///
/// A continuation starts the month after the owner's death month (`AtDeath`) and runs to the end
/// of the plan. It is the survivor's income, so it is taxed on them (§6.6). With no one outliving
/// the owner there is no continuation, nor is there for a stream that was not in payment in the
/// death month: one that starts later (or never, its end coming first) or that has already ended.
/// A stream pays in the months `start..end`, so it is in payment when `start <= death < end`. The
/// end here is clipped to the plan's end, which changes nothing: a death at or past it would start
/// a continuation after the plan ends. Its growth stays anchored where the stream's was, so a
/// defined benefit's indexation keeps counting from its first payment.
pub(crate) fn continuations(
    streams: &mut [ResolvedStream],
    deaths: &[(PersonId, YearMonth)],
    plan_end: YearMonth,
) -> Vec<ResolvedStream> {
    let mut out = Vec::new();
    for base in streams.iter_mut() {
        let (Some(share), Some(owner)) = (base.stream.survivor_percentage, base.stream.owner.clone()) else {
            continue;
        };
        let Some(death) = deaths.iter().find(|(p, _)| *p == owner).map(|(_, d)| *d) else { continue };
        let in_payment = base.start <= death && death < base.end;
        let died = death.add_months(1);
        base.end = base.end.min(died);
        if !in_payment {
            continue;
        }
        let Some(survivor) = survivor_of(deaths, &owner) else { continue };
        let mut stream = base.stream.clone();
        stream.id = format!("survivor-{}", base.stream.id);
        stream.name = format!("{} (survivor share)", base.stream.name);
        stream.owner = Some(survivor.clone());
        stream.annual_amount = base.stream.annual_amount * share;
        stream.survivor_percentage = None;
        out.push(ResolvedStream {
            stream,
            start: died,
            end: plan_end,
            growth_from: base.growth_from,
            continues: Some(base.stream.id.clone()),
        });
    }
    out
}

/// The month household spending steps down, and by what factor: the month after the first death
/// that someone survives. `None` when nobody survives a death, or the factor is 1.
pub(crate) fn step_down(deaths: &[(PersonId, YearMonth)], factor: f64) -> Option<(YearMonth, f64)> {
    if factor == 1.0 {
        return None;
    }
    let (first, month) = deaths.iter().min_by_key(|(_, d)| *d)?;
    survivor_of(deaths, first)?;
    Some((month.add_months(1), factor))
}

/// Makes what `on_death` decided about the deceased's accounts (C5, C8). `Retitle` gives the
/// account its new owner, kind, pack facts and, when given, cost basis; its role follows its new
/// kind. `MoveInto` adds the balance and cost basis to the target and empties the account; it is
/// not a contribution. An account the pack did not name stays as it was, with a warning.
pub(crate) fn apply_successions(
    accounts: &mut [DrawAccount],
    who: &PersonId,
    changes: &SurvivorChanges,
    roles: &BTreeMap<KindId, Role>,
    period: usize,
    warnings: &mut Vec<Warning>,
) {
    for (id, succession) in &changes.accounts {
        match succession {
            Succession::Retitle { owner, kind, pack, cost_basis } => {
                let Some(account) = accounts.iter_mut().find(|a| &a.id == id) else { continue };
                account.owner = owner.clone();
                match roles.get(kind) {
                    Some(role) => account.role = *role,
                    None => {
                        let mut w =
                            super::warning("on_death_unknown_kind", Some(period), serde_json::json!({ "kind": kind }));
                        w.account = Some(id.clone());
                        push_warning(warnings, w);
                    }
                }
                account.kind = kind.clone();
                account.pack = pack.clone();
                if cost_basis.is_some() {
                    account.cost_basis = *cost_basis;
                }
            }
            Succession::MoveInto(target) => {
                let Some(source) = accounts.iter().position(|a| &a.id == id) else { continue };
                let moved = accounts.get(source).map(|a| (a.balance, a.cost_basis));
                let Some((balance, basis)) = moved else { continue };
                let Some(dest) = accounts.iter_mut().find(|a| &a.id == target && &a.id != id) else {
                    let mut w = super::warning(
                        "on_death_unknown_account",
                        Some(period),
                        serde_json::json!({ "target": target }),
                    );
                    w.account = Some(id.clone());
                    push_warning(warnings, w);
                    continue;
                };
                dest.balance += balance;
                if let Some(dest_basis) = dest.cost_basis.as_mut() {
                    *dest_basis += basis.unwrap_or(0.0);
                }
                if let Some(src) = accounts.get_mut(source) {
                    src.balance = 0.0;
                    src.cost_basis = src.cost_basis.map(|_| 0.0);
                }
            }
        }
    }
    for account in accounts.iter().filter(|a| &a.owner == who) {
        if !changes.accounts.iter().any(|(id, _)| id == &account.id) {
            let mut w = super::warning("on_death_account_missing", Some(period), serde_json::Value::Null);
            w.account = Some(account.id.clone());
            w.person = Some(who.clone());
            push_warning(warnings, w);
        }
    }
}
