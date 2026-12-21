//! The Figures screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`FiguresModel`] and turns what the user
//! does into [`FiguresIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.

use super::fields::{Buffers, Number, NumberInput, choice, field_key, form, number_field_at, reset_question};
use super::figures::{FigureRow, FiguresIntent, FiguresModel, Unit};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::flat;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};

/// The Figures screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct FiguresScreen {
    /// The view model.
    pub model: FiguresModel,
    buffers: Buffers,
    /// "Back to the built-in value" was pressed last pass, and the button is gone with the change: the focus goes to
    /// the value field (C9).
    focus_value: bool,
}

/// What one pass drew: what the user asked, and the value field the focus may go to. The reset question gives the
/// focus back to the button that asked it itself, as craft-ui's prompts do.
#[derive(Default)]
struct Drawn {
    intents: Vec<FiguresIntent>,
    value_field: Option<Id>,
}

/// How the change form's field shows a figure of `unit` in `currency`.
fn number_kind(unit: Option<Unit>, currency: &str) -> Number<'_> {
    match unit {
        Some(Unit::Money) => Number::Money(currency),
        Some(Unit::Rate) => Number::Percent,
        Some(Unit::Age | Unit::Years) => Number::Whole(Some(tr("years"))),
        Some(Unit::Months) => Number::Whole(Some(tr("months"))),
        _ => Number::Whole(None),
    }
}

impl FiguresScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A measuring run leaves the request for the real run, which makes it (#212).
        if pass::take_flag(&ctx, &mut self.focus_value)
            && let Some(id) = drawn.value_field
        {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let cleared = drawn.intents.iter().any(|i| matches!(i, FiguresIntent::ClearValue(_)));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if cleared {
            self.focus_value = true;
            ctx.request_repaint();
        }
        pass::announce(&ctx, || self.model.take_said());
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(year) = self.model.year().cloned() else { return };
        if let Some(later) = self.model.later_years() {
            Text::new(later).shade(Shade::Muted).show(ui);
        }
        if self.model.what_if() {
            Notice::new(
                Tone::Info,
                tr("What-if: figures belong to the pack, not the household, so they can't be changed in the what-if mode. The table shows the figures in use."),
            )
            .show(ui);
        }
        // Without the form (the what-if mode), a problem shows here; else beside the value field.
        if self.model.what_if()
            && let Some(problem) = self.model.problem()
        {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let years = self.model.years();
        if years.len() > 1 {
            let entries: Vec<Entry<i32>> = years.iter().map(|(y, label)| Entry::new(*y, label.clone())).collect();
            if let Some(picked) = choice(ui, tr("Tax year"), year.tax_year, &entries) {
                out.intents.push(FiguresIntent::ShowYear(picked));
            }
        }
        let rows = self.model.rows();
        self.figures_table(ui, &year.label, &rows);
        if !self.model.what_if() {
            self.change_form(ui, &year.label, year.tax_year, out);
            let reset = flat::icon_button(tr("Reset to built-in"), flat::RESET)
                .description(tr("Shows which of your changes to this tax year would be cleared, then asks."))
                .show(ui);
            if reset.clicks > 0 {
                out.intents.push(FiguresIntent::AskReset);
            }
        }
        self.check(ui);
        self.scheduled(ui);
        self.sources(ui, &year.label);
        if let Some(reset) = self.model.reset().cloned() {
            match reset_question(ui, &reset, tr("Reset to built-in")) {
                Some(true) => out.intents.push(FiguresIntent::ConfirmReset),
                Some(false) => out.intents.push(FiguresIntent::CancelReset),
                None => {}
            }
        }
    }

    fn figures_table(&self, ui: &mut Ui, year: &str, rows: &[FigureRow]) {
        let heading = trf("Figures in use for {year}", &[("year", year)]);
        let headers = vec![
            tr("Figure").to_owned(),
            tr("Value").to_owned(),
            tr("Tax year").to_owned(),
            tr("Source").to_owned(),
            tr("Edited").to_owned(),
            tr("Can be changed").to_owned(),
        ];
        let cells = rows
            .iter()
            .map(|r| {
                let edited = if r.edited { tr("Edited") } else { tr("Not edited") };
                let changeable = r.locked.clone().unwrap_or_else(|| tr("Yes").to_owned());
                vec![
                    r.label.clone(),
                    r.value.clone(),
                    r.tax_year.clone(),
                    r.source.clone(),
                    edited.to_owned(),
                    changeable,
                ]
            })
            .collect();
        // The names and short columns take their full width; the value (a bracket table is long), the source and why a figure is locked wrap.
        let options = TableOptions { widths: Widths::Text { wrap: &[1, 3, 5] }, ..TableOptions::full_height() };
        let data = TableData { label: heading.clone(), headers, rows: cells };
        Panel::new(heading).show(ui, |ui| table(ui, &data, &options));
    }

    /// The form that changes one figure of the tax year shown: the figure, its value, and its way back to the built-in
    /// value when it is changed. Only figures that may be changed here are offered; a changed figure the form can't
    /// change, one whose value is not one number, still gets its way back. A refused edit shows beside the field.
    fn change_form(&mut self, ui: &mut Ui, year: &str, tax_year: i32, out: &mut Drawn) {
        let editable = self.model.editable();
        let picked = self.model.picked();
        let others: Vec<FigureRow> = self.model.clearable().into_iter().filter(|r| !r.editable).collect();
        let problem = self.model.problem().map(str::to_owned);
        let currency = self.model.currency().to_owned();
        let name = trf("Change a figure of {year}", &[("year", year)]);
        let buffers = &mut self.buffers;
        let (intents, value_field) = form(ui, 3, &name, |ui| {
            let mut intents = Vec::new();
            let mut value_field = None;
            match &picked {
                None => {
                    Text::new(tr("No figure of this tax year can be changed here.")).shade(Shade::Muted).show(ui);
                    if let Some(problem) = &problem {
                        Notice::new(Tone::Warn, problem.clone()).show(ui);
                    }
                }
                Some(picked) => {
                    let entries: Vec<Entry<String>> =
                        editable.iter().map(|r| Entry::new(r.id.clone(), r.label.clone())).collect();
                    if let Some(id) = choice(ui, tr("Figure"), picked.id.clone(), &entries) {
                        intents.push(FiguresIntent::Pick(id));
                    }
                    if let Some(problem) = &problem {
                        Notice::new(Tone::Warn, problem.clone()).show(ui);
                    }
                    let key = field_key(&format!("{tax_year}/{}", picked.id), 0);
                    let help =
                        trf("In use: {value}. {source}.", &[("value", &picked.value), ("source", &picked.source)]);
                    let input =
                        NumberInput::new(&picked.label, &key, picked.number, number_kind(picked.unit, &currency))
                            .required()
                            .help(&help);
                    let (committed, id) = number_field_at(ui, buffers, input);
                    value_field = id;
                    if let Some(Some(value)) = committed {
                        intents.push(FiguresIntent::SetValue { figure: picked.id.clone(), value });
                    }
                    if picked.edited
                        && flat::icon_button(tr("Back to the built-in value"), flat::RESET)
                            .description(tr("Clears your change to this figure."))
                            .show(ui)
                            .clicks
                            > 0
                    {
                        intents.push(FiguresIntent::ClearValue(picked.id.clone()));
                    }
                }
            }
            for other in &others {
                let label = trf("Back to the built-in value: {figure}", &[("figure", &other.label)]);
                if flat::icon_button(label, flat::RESET)
                    .description(tr("Clears your change to this figure."))
                    .show(ui)
                    .clicks
                    > 0
                {
                    intents.push(FiguresIntent::ClearValue(other.id.clone()));
                }
            }
            (intents, value_field)
        });
        out.intents.extend(intents);
        out.value_field = value_field;
    }

    fn check(&self, ui: &mut Ui) {
        outline::heading(ui, tr("Check of your changes"));
        match self.model.check_lines() {
            Ok(lines) => {
                for line in lines {
                    Text::new(line).show(ui);
                }
                for warning in self.model.check_warnings() {
                    crate::sentences::show(ui, &warning);
                }
            }
            Err(why) => {
                Notice::new(Tone::Warn, why).show(ui);
            }
        }
    }

    fn scheduled(&self, ui: &mut Ui) {
        let heading = tr("Changes of law already made for later years").to_owned();
        let rows: Vec<Vec<String>> =
            self.model.scheduled().into_iter().map(|r| vec![r.label, r.from_text, r.value, r.source]).collect();
        let headers = vec![
            tr("Figure").to_owned(),
            tr("From tax year").to_owned(),
            tr("Value").to_owned(),
            tr("Source").to_owned(),
        ];
        let options = TableOptions { widths: Widths::Text { wrap: &[3] }, ..TableOptions::full_height() };
        let data = TableData { label: heading.clone(), headers, rows };
        Panel::new(heading).show(ui, |ui| {
            if data.rows.is_empty() {
                Text::new(tr("The pack lists no changes of law for later years.")).shade(Shade::Muted).show(ui);
            } else {
                table(ui, &data, &options);
            }
        });
    }

    fn sources(&self, ui: &mut Ui, year: &str) {
        let heading = trf("Sources of the figures for {year}", &[("year", year)]);
        let rows: Vec<Vec<String>> = self.model.sources().into_iter().map(|s| vec![s]).collect();
        let data = TableData { label: heading.clone(), headers: vec![tr("Source").to_owned()], rows };
        Panel::new(heading).show(ui, |ui| table(ui, &data, &TableOptions::full_height()));
    }
}
