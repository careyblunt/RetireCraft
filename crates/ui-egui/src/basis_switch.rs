//! The switch between today's money (real) and the money of each year (nominal) on a chart of simulated paths (#666,
//! epic #669).
//!
//! `monte_carlo` gives each tax year's `deflator_end`, the prices at the year's end relative to the plan's start: a real
//! figure times it is nominal. So a chart changes basis by scaling what it holds, with no run. That is right only for a
//! figure that is a stock at the year's end, such as the accounts' percentiles. It is not right for a running sum over
//! years, such as `withdrawn_so_far`, whose terms each have their own year's prices.
//!
//! The switch starts at the basis the plan itself is in, and the pick is one choice for the Results screens: a
//! [`BasisSwitch`] is a handle on shared state, so the shell makes one and gives a clone to each Results tab
//! ([`crate::shell::ShellModel::basis`]), and a pick on one tab shows on the others. The pick is forgotten when the
//! plan's own basis changes. It is the view's own state, as "Show as table" is; the CLI and MCP give either basis through
//! the operation's `real` argument.
//!
//! A chart of the simulated paths reads [`BasisSwitch::real`], draws the switch with [`BasisSwitch::show`] and scales
//! each figure with [`scale`].

use crate::format::basis;
use crate::i18n::{tr, trf};
use crate::pass;
use craft::egui::Ui;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::pickers::Select;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// What a pick or a plan's basis is, as a byte: 0 none, 1 today's money, 2 the money of each year.
fn byte(real: bool) -> u8 {
    if real { 1 } else { 2 }
}

#[derive(Debug, Default)]
struct Shared {
    /// The basis the user picked; 0 while the plan's own stands.
    chosen: AtomicU8,
    /// The plan's own basis last seen; 0 before any.
    plan: AtomicU8,
}

/// Which basis a chart's amounts are shown in: the plan's own until the user picks the other. Clones share the pick.
#[derive(Clone, Debug, Default)]
pub struct BasisSwitch {
    shared: Arc<Shared>,
}

impl BasisSwitch {
    /// Whether amounts are shown in today's money, given whether the plan's own basis is. A change of the plan's own
    /// basis since the last look forgets the pick.
    pub fn real(&self, plan_real: bool) -> bool {
        let plan = byte(plan_real);
        if self.shared.plan.swap(plan, Ordering::Relaxed) != plan {
            self.shared.chosen.store(0, Ordering::Relaxed);
        }
        match self.shared.chosen.load(Ordering::Relaxed) {
            0 => plan_real,
            chosen => chosen == 1,
        }
    }

    /// Picks a basis, as the control does: `true` for today's money.
    pub fn choose(&self, real: bool) {
        self.shared.chosen.store(byte(real), Ordering::Relaxed);
    }

    /// Draws the switch, its label beside it in a row of its own so the two move together, and takes a pick. Returns
    /// whether amounts are now shown in today's money. A pick is said in the live region, and the chart under it
    /// changes at once: nothing runs.
    pub fn show(&self, ui: &mut Ui, plan_real: bool) -> bool {
        let now = self.real(plan_real);
        let entries = [
            Entry::new(true, tr("Today's money").to_owned()),
            Entry::new(false, tr("The money of each year").to_owned()),
        ];
        let mut picked = now;
        Row::new().gap(Gap::Item).show(ui, |ui, _| {
            Text::new(tr("Amounts shown in:")).show(ui);
            Select::new(tr("Amounts shown in").to_owned(), Bind::bound(&mut picked), &entries)
                .description(tr(
                    "Changes the chart's amounts between today's money and the money of each year, with no new run.",
                ))
                .show(ui);
        });
        if picked != now {
            self.choose(picked);
            let said = trf("Amounts shown {basis}.", &[("basis", basis(picked))]);
            pass::announce(ui.ctx(), || [said]);
        }
        self.real(plan_real)
    }
}

/// What a figure in the basis it was given in (`held_real`) is multiplied by to show it in the basis asked for
/// (`show_real`), in a tax year whose prices at its end stand at `deflator_end` times the plan's start. A real figure
/// times the deflator is nominal, so the other way divides. A deflator that is not a positive number leaves the figure
/// as it is: callers refuse such a result before they draw it.
pub fn scale(held_real: bool, show_real: bool, deflator_end: f64) -> f64 {
    if held_real == show_real || !(deflator_end.is_finite() && deflator_end > 0.0) {
        1.0
    } else if held_real {
        deflator_end
    } else {
        1.0 / deflator_end
    }
}
