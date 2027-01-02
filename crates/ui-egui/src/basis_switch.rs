//! The switch between today's money (real) and the money of each year (nominal) on a chart of simulated paths (#666,
//! epic #669).
//!
//! `monte_carlo` gives each tax year's `deflator_end`, the prices at the year's end relative to the plan's start, with
//! its figures: a real figure times it is nominal. So a chart changes basis by scaling what it holds, with no run. The
//! switch starts at the basis the plan itself is in; a choice is the view's own state, as "Show as table" is, and the
//! CLI and MCP give either basis through the operation's `real` argument.
//!
//! It is a shared component: a chart of the simulated paths keeps one [`BasisSwitch`], draws it with
//! [`BasisSwitch::show`] and scales each figure with [`scale`].

use crate::format::basis;
use crate::i18n::{tr, trf};
use crate::pass;
use craft::egui::Ui;
use craft::ui::contract::{Bind, Entry, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::pickers::Select;

/// Which basis a chart's amounts are shown in: the plan's own until the user picks the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BasisSwitch {
    /// The basis the user picked: `Some(true)` for today's money; `None` while the plan's own stands.
    chosen: Option<bool>,
}

impl BasisSwitch {
    /// Whether amounts are shown in today's money, given whether the plan's own basis is.
    pub fn real(&self, plan_real: bool) -> bool {
        self.chosen.unwrap_or(plan_real)
    }

    /// Picks a basis, as the control does: `true` for today's money.
    pub fn choose(&mut self, real: bool) {
        self.chosen = Some(real);
    }

    /// Draws the switch, its label beside it in a row of its own so the two move together, and takes a pick. Returns
    /// whether amounts are now shown in today's money. A pick is said in the live region, and the chart under it
    /// changes at once: nothing runs.
    pub fn show(&mut self, ui: &mut Ui, plan_real: bool) -> bool {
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
            self.chosen = Some(picked);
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
