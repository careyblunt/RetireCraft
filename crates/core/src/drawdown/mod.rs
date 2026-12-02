// Ported from `ProportionalDrawdown` and the `DrawdownStrategy` trait in
// `crates/engine/src/strategies/drawdown.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: accounts are `DrawAccount`s and tax comes through the pack's hooks (see `solve.rs`);
// a closed account is not drawn; the strategy takes the period's `Settlement`, not a tax model.
//
//! Drawdown: the waterfall that turns a scenario's policy (`model::drawdown`) into withdrawals
//! (docs/07 §7.4). Issue #31 owns this module.

use crate::solve::{DrawAccount, Settlement, Withdrawal, gross_up, order_by_id};
use crate::time::YearMonth;

pub mod phased;

/// Decides which accounts fund a spending shortfall. Implementations gross up through the
/// pack's hooks so the *net* covers the need, and change `accounts` (balances and basis) to record
/// the withdrawal. The caller makes `Withdrawal::state` the period's pack state.
pub trait DrawdownStrategy {
    /// Draws `net_needed` from `accounts`, stacked on the settlement's base income.
    fn withdraw(&self, s: &Settlement, net_needed: f64, accounts: &mut [DrawAccount]) -> Withdrawal;

    /// The id of the drawdown phase in force at `month`, for a strategy that has phases: what
    /// `PeriodSnapshot::drawdown_phase` reports.
    fn phase(&self, _month: YearMonth) -> Option<&str> {
        None
    }
}

/// Withdraws from every drawable account in proportion to its balance: the default policy,
/// `DrawdownPolicy::Proportional`. [`phased::PhasedDrawdown`] is the ordered alternative.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProportionalDrawdown;

impl DrawdownStrategy for ProportionalDrawdown {
    fn withdraw(&self, s: &Settlement, net_needed: f64, accounts: &mut [DrawAccount]) -> Withdrawal {
        let total: f64 = accounts.iter().filter(|a| a.drawable()).map(|a| a.balance).sum();
        if net_needed <= 0.0 || total <= 0.0 {
            return Withdrawal::none(s.base, s.ctx.state);
        }
        let order = order_by_id(accounts);
        let shares: Vec<f64> = accounts.iter().map(|a| if a.drawable() { a.balance / total } else { 0.0 }).collect();
        gross_up(s, net_needed, total, accounts, &order, |gross, out| {
            for (amount, share) in out.iter_mut().zip(&shares) {
                *amount = gross * share;
            }
        })
    }
}
