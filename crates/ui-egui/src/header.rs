//! The header every Check and Results screen opens with (#560): the household and the plan, then one muted paragraph
//! that says, once, that the household is a sample and that the result is of one path. The screens drew these
//! separately, each in its own words and its own place, so a reader met them again on every screen and under every
//! one a line or two lower. Here they are one compact block, in the same words on every screen.
//!
//! Nothing is dropped (rule 15): the sample note, and the note that one path shows no spread and no chance of any
//! outcome, are each said in full. The results' notices that are more than a note stay their own: the what-if copy, a
//! result of the other mode, a failed run and the run's progress. The disclaimer and the figures' tax year (R18) are
//! under each screen, by [`crate::projection::figures_and_disclaimer`].

use crate::i18n::{tr, trf};
use crate::outline;
use craft::egui::Ui;
use craft::ui::contract::Show as _;
use craft::ui::display::{Shade, Text};

/// What the header says of a result.
#[derive(Clone, Copy, Debug)]
pub struct Header<'a> {
    /// The household's name.
    pub household: &'a str,
    /// The plan's name.
    pub plan: &'a str,
    /// Whether the household is a sample.
    pub sample: bool,
    /// Whether the result is the single path at the plan's own assumptions, which shows no spread.
    pub one_path: bool,
}

impl Header<'_> {
    /// The title: the household and the plan.
    pub fn title(&self) -> String {
        trf("{household}: {plan}", &[("household", self.household), ("plan", self.plan)])
    }

    /// The notes under the title, in one paragraph; `None` when there is none to say.
    pub fn notes(&self) -> Option<String> {
        let mut said: Vec<&str> = Vec::new();
        if self.sample {
            said.push(tr("This is a sample household, not a real one."));
        }
        if self.one_path {
            said.push(tr("One path at the plan's own assumptions: it shows no spread and no chance of any outcome."));
        }
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// Draws the title and, under it, the notes.
    pub fn show(&self, ui: &mut Ui) {
        outline::title(ui, self.title());
        if let Some(notes) = self.notes() {
            Text::new(notes).shade(Shade::Muted).show(ui);
        }
    }
}
