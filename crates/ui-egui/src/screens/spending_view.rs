//! The Spending screen's view (docs/07 §11.2 "Spending", §11.7 C1, C7, C9): it reads the [`SpendingModel`] and the
//! shell's [`SpendingRun`], and turns what the user does into [`SpendingIntent`]s, which it hands to the model once the
//! pass has drawn, and into the run's settings. It changes nothing itself.
//!
//! Everything here is outcomes of a rule and a share the user set; nothing says a level or a rule is better (R17).

use super::common::{Names, boundary_words};
use super::data::{GuardrailMeasureItem, SpendingClass, SpendingRuleItem, StreamItem};
use super::fields::{
    Buffers, ChartKind, ChartNotes, Ctx, Held, Number, NumberInput, Questions, SeriesChart, boundary_field, choice,
    choice_at, field_key, form, number_field, questions_fold, reading_notices, removal_question, required_text_field,
    series_chart_with, text_field_at, what_if_notice,
};
use super::income::IncomeModel;
use super::income_view::{growth_field, owner_entries};
use super::needs::{self, AddForm, Need};
use super::spending::{
    ExpenseDraft, MeasureKind, RestoreKind, RuleKind, SpendingIntent, SpendingModel, release_label, trigger_label,
};
use super::spending_run::{
    Outcome, PathsCut, Scope, Settings, SpendingResults, SpendingRun, Step, level_text, set_aside_text,
};
use crate::chart::{TableData, TableOptions, table};
use crate::flat::{self, flat};
use crate::format::{decimal, integer, money, percent};
use crate::i18n::{tr, tr_text, trf};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;
use std::collections::BTreeMap;

/// The Spending screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct SpendingScreen {
    /// The view model.
    pub model: SpendingModel,
    buffers: Buffers,
    /// Whether the add form is open, so the focus goes back to its button when it closes.
    adding: bool,
    /// Where the focus goes once the next pass has drawn: a question or a form closed, or a form opened.
    focus_back: Option<Back>,
    /// Choices of an expense's fields that need a value, held by their field's key until it is typed.
    held: BTreeMap<String, Held>,
    /// The view model's revision the held choices were made under.
    seen: u64,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    first: Option<Id>,
}

/// The control the focus goes to when a question or a form closes, or a form opens (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the expense shown, or the add button when that expense is gone.
    Remove,
    /// The add button.
    Add,
    /// The first field of the add form that has just opened.
    Form,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
struct Drawn {
    intents: Vec<SpendingIntent>,
    add: Option<Id>,
    remove_button: Option<Id>,
    first_field: Option<Id>,
    /// New settings for the run.
    settings: Option<Settings>,
    /// The run is to run again.
    run_again: bool,
    /// The screen's first control.
    first: Option<Id>,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

/// The key prefix of the new expense form's fields.
const NEW: &str = "+";
/// The key prefix of the rule editor's fields.
const RULE: &str = "!";
/// The key prefix of the run's settings.
const SETTINGS: &str = "?";
/// The key the cuts chart's readout is kept under.
const CUTS: &str = "#";
/// The key the chart of paths cut by tax year keeps its readout under.
const PATHS_CUT: &str = "%";

/// Whose numbers a part of the screen shows, in words: the what-if copy's, or the household's own (C4).
fn source(what_if: bool) -> &'static str {
    if what_if { tr("what-if copy, not saved") } else { tr("the household's own") }
}

fn class_entries() -> Vec<Entry<SpendingClass>> {
    vec![
        Entry::new(SpendingClass::Essential, tr("Essential: never cut")),
        Entry::new(SpendingClass::Discretionary, tr("Discretionary: a guardrail may cut it")),
    ]
}

impl SpendingScreen {
    /// Shows the screen over the shell's household and run, and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
        if self.seen != self.model.revision() {
            // The fields show the values in force again: nothing waits for a value.
            self.held.clear();
            self.seen = self.model.revision();
        }
        let ctx = ui.ctx().clone();
        // Cuts and sustainable spending are measured against the plan's spending: with none, there is nothing to run, and
        // the screen says what the plan still needs instead (#392).
        let needs = shell.needs();
        let run = if needs::no_spending(&needs) { None } else { shell.spending() };
        if run.as_ref().is_some_and(|r| r.running()) {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let run = run.map(|r| &*r);
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, run, &needs, &mut out);
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: it opens as this screen's own button opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Expense) {
            drawn.intents.push(SpendingIntent::OpenAdd);
        }
        self.first = drawn.first;
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to the add button when the expense it was on is gone. A form opened last pass: the focus goes to its
        // first field, since the add button that opened it is no longer drawn (C9). A measuring pass skips focus
        // requests, so the focus waits for a pass that makes them, as the announcements do.
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add),
            Back::Add => drawn.add,
            Back::Form => drawn.first_field,
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let opens_form = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::OpenAdd));
        if opens_form {
            self.adding = true;
        }
        if drawn.intents.iter().any(|i| matches!(i, SpendingIntent::Select(_))) {
            self.held.clear();
        }
        let keeps = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::CancelRemove));
        let removes = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::ConfirmRemove));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, SpendingIntent::CloseAdd | SpendingIntent::Add));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if let Some(settings) = drawn.settings {
            shell.set_spending_settings(settings);
        }
        if drawn.run_again {
            shell.rerun_spending();
        }
        if let Some(form) = drawn.go {
            shell.ask_form(form);
        }
        if keeps {
            self.focus_back = Some(Back::Remove);
        }
        if removes {
            // Not the next expense's Remove button, which Enter would press again: the add button, which is always
            // drawn.
            self.focus_back = Some(Back::Add);
        }
        if opens_form && self.model.new_item().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form && self.model.new_item().is_none() && std::mem::take(&mut self.adding) {
            self.held.retain(|key, _| !key.starts_with(NEW));
            self.focus_back = Some(Back::Add);
        }
        // A measuring pass drops what is announced in it, so the words wait for a pass that says them.
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    /// The screen's first control, as the last pass drew it: where F6 puts the focus, since the shell draws no tab
    /// above a destination of one view.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    fn page(&mut self, ui: &mut Ui, run: Option<&SpendingRun>, needs: &[Need], out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        reading_notices(ui, reading);
        if self.model.scenario().is_none() {
            Text::new(tr("The household has no scenario, so it has no spending to show.")).show(ui);
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        // How far the run has gone, and a cancelled or failed run with the way to run again, at the top as on the Cash
        // flow screen: the results it is about sit below the expenses and the rule, often past the window's foot.
        if let Some(run) = run {
            run_status(ui, run, out);
        }
        self.expense_lists(ui, out);
        match self.model.new_item().cloned() {
            Some(draft) => self.add_form(ui, &draft, out),
            None => {
                if let Some(stream) = self.model.selected().cloned() {
                    self.expense_detail(ui, &stream, out);
                }
            }
        }
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the expense")) {
                Some(true) => out.intents.push(SpendingIntent::ConfirmRemove),
                Some(false) => out.intents.push(SpendingIntent::CancelRemove),
                None => {}
            }
        }
        self.rule_editor(ui, out);
        if needs::no_spending(needs) {
            outline::heading(ui, tr("Spending cuts and sustainable spending"));
            if needs::blocks(needs) {
                out.go = needs::show(ui, needs, View::Spending);
            } else {
                Text::new(tr(
                    "Spending cuts and sustainable spending are measured against the plan's spending, and it has none yet: use Add an expense to add some.",
                ))
                .show(ui);
            }
            return;
        }
        if !needs.is_empty() {
            out.go = needs::show(ui, needs, View::Spending);
        }
        let Some(run) = run else { return };
        let Some(results) = run.model() else { return };
        if let Some(replayed) = &results.what_if
            && !run.shows_other_mode()
        {
            what_if_notice(ui, replayed);
        }
        self.cuts(ui, &results);
        self.sustainable(ui, run, &results, out);
        figures_and_disclaimer(ui, &results.figures, &results.disclaimer);
    }

    /// The expenses, grouped as essential or discretionary, with the add button.
    fn expense_lists(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let what_if = model.reading().is_some_and(|r| r.what_if.is_some());
        let heading = trf(
            "Expenses in {scenario} ({source})",
            &[("scenario", &model.scenario_name()), ("source", source(what_if))],
        );
        outline::heading(ui, heading);
        Text::new(tr("Amounts are yearly, in the money of the plan's start.")).shade(Shade::Muted).show(ui);
        let currency = model.currency().to_owned();
        for (class, title, empty) in [
            (SpendingClass::Essential, tr("Essential: never cut"), tr("No essential expenses.")),
            (
                SpendingClass::Discretionary,
                tr("Discretionary: a guardrail may cut these"),
                tr("No discretionary expenses."),
            ),
        ] {
            outline::heading(ui, title);
            let expenses = model.expenses_of(class);
            if expenses.is_empty() {
                Text::new(empty).shade(Shade::Muted).show(ui);
            }
            for stream in expenses {
                let label = trf(
                    "{name}: {amount} a year, {growth}, paid by {owner}",
                    &[
                        ("name", &stream.name),
                        ("amount", &money(&currency, stream.annual_amount, Style::NoMinor)),
                        ("growth", &IncomeModel::growth_text(&stream.growth)),
                        ("owner", &model.owner_name(stream.owner.as_deref())),
                    ],
                );
                let on = model.selected_id() == Some(stream.id.as_str());
                let toggle = flat(ui, |ui| {
                    ToggleButton::new(label, Bind::given(on))
                        .icon(flat::ROW_CLOSED)
                        .on_icon(flat::ROW_OPEN)
                        .description(tr("Shows this expense's amount, dates, how it rises and whether it may be cut."))
                        .show(ui)
                });
                out.first = out.first.or(Some(toggle.edit.response.id));
                if toggle.clicks > 0 {
                    out.intents.push(SpendingIntent::Select(stream.id.clone()));
                }
            }
        }
        if model.new_item().is_none() {
            let add = flat::icon_button(tr("Add an expense"), flat::ADD).show(ui);
            out.add = Some(add.response.id);
            out.first = out.first.or(out.add);
            if add.clicks > 0 {
                out.intents.push(SpendingIntent::OpenAdd);
            }
        }
    }

    fn add_form(&mut self, ui: &mut Ui, draft: &ExpenseDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let names = self.model.names();
        let people = self.model.people().to_vec();
        let mut cx =
            Ctx { people: &people, names: &names, buffers: &mut self.buffers, held: &mut self.held, anchors: None };
        let prefix = field_key(NEW, 1);
        let (intents, first) = form(ui, 3, tr("New expense"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), cx.buffers, &field_key(&prefix, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(owner) = choice(ui, tr("Paid by"), draft.owner.clone(), &owner_entries(cx.people)) {
                next.owner = owner;
            }
            let amount_key = field_key(&prefix, 2);
            let input = NumberInput::new(tr("Yearly amount"), &amount_key, draft.amount, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("In the money of the plan's start."));
            if let Some(amount) = number_field(ui, cx.buffers, input) {
                next.amount = amount;
            }
            if let Some(start) = boundary_field(ui, &mut cx, tr("Starts"), &field_key(&prefix, 3), &draft.start) {
                next.start = start;
            }
            if let Some(end) = boundary_field(ui, &mut cx, tr("Ends"), &field_key(&prefix, 4), &draft.end) {
                next.end = end;
            }
            if let Some(growth) = growth_field(ui, &mut cx, &field_key(&prefix, 5), &draft.growth) {
                next.growth = growth;
            }
            if let Some(class) = choice(ui, tr("Kind of spending"), draft.class, &class_entries()) {
                next.class = class;
            }
            if next != *draft {
                intents.push(SpendingIntent::EditNew(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the expense"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(SpendingIntent::Add);
                }
                if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(SpendingIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
        // With no expense and the form open, no toggle or add button is drawn: the form's first field leads.
        out.first = out.first.or(first);
    }

    fn expense_detail(&mut self, ui: &mut Ui, stream: &StreamItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let names = self.model.names();
        let people = self.model.people().to_vec();
        // Keyed by the expense's id, so two expenses never share what is typed.
        let prefix = format!("${}", stream.id);
        let mut cx =
            Ctx { people: &people, names: &names, buffers: &mut self.buffers, held: &mut self.held, anchors: None };
        let changed = form(ui, 2, &stream.name, |ui| {
            let mut next = stream.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), cx.buffers, &field_key(&prefix, 1), &stream.name) {
                next.name = name;
            }
            if let Some(owner) = choice(ui, tr("Paid by"), stream.owner.clone(), &owner_entries(cx.people)) {
                next.owner = owner;
            }
            let amount_key = field_key(&prefix, 2);
            let input = NumberInput::new(
                tr("Yearly amount"),
                &amount_key,
                Some(stream.annual_amount),
                Number::Money(&currency),
            )
            .range(Some(0.0), None)
            .help(tr("In the money of the plan's start."))
            .required();
            if let Some(Some(amount)) = number_field(ui, cx.buffers, input) {
                next.annual_amount = amount;
            }
            if let Some(start) = boundary_field(ui, &mut cx, tr("Starts"), &field_key(&prefix, 3), &stream.start) {
                next.start = start;
            }
            if let Some(end) = boundary_field(ui, &mut cx, tr("Ends"), &field_key(&prefix, 4), &stream.end) {
                next.end = end;
            }
            if let Some(growth) = growth_field(ui, &mut cx, &field_key(&prefix, 5), &stream.growth) {
                next.growth = growth;
            }
            if let Some(class) = choice(ui, tr("Kind of spending"), stream.class, &class_entries()) {
                next.class = class;
            }
            (next != *stream).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(SpendingIntent::UpdateStream(next));
        }
        // Each expense's button is its own control, so nothing that returns the focus to the one that asked lands on
        // the next expense's button once this one is removed.
        let remove = ui
            .push_id(&stream.id, |ui| {
                flat::icon_button(tr("Remove the expense…"), flat::REMOVE)
                    .description(tr("Shows what removing it would change, and asks before anything is removed."))
                    .show(ui)
            })
            .inner;
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(SpendingIntent::AskRemove(stream.id.clone()));
        }
    }

    /// The spending rule's editor: none, or a guardrail with its measure, trigger, release, cut and restore.
    fn rule_editor(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let draft = self.model.rule_draft();
        let heading = trf("Spending rule in {scenario}", &[("scenario", &self.model.scenario_name())]);
        // The rule is the scenario's, so its fold is kept by it: one closed in a scenario is not carried to another.
        let fold = format!("{}#{}", field_key(RULE, 5), self.model.scenario().map_or("", |s| s.id.as_str()));
        let buffers = &mut self.buffers;
        let mut rule = None;
        let next = form(ui, 2, &heading, |ui| {
            let mut next = draft.clone();
            let kinds = vec![
                Entry::new(RuleKind::None, tr("No rule: nothing is cut")),
                Entry::new(RuleKind::Guardrail, tr("A guardrail on discretionary spending")),
            ];
            let (kind, select) = choice_at(ui, tr("Spending rule"), draft.kind, &kinds);
            rule = select;
            if let Some(kind) = kind {
                next.kind = kind;
            }
            if draft.kind == RuleKind::None {
                return (next != draft).then_some(next);
            }
            // The guardrail's workings are advanced (#429 row 64, #432): folded away after the rule's choice. A chosen
            // guardrail needs its shares, so its fold starts open.
            let alerts = (1..=4).map(|n| field_key(RULE, n)).collect();
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                let measures = vec![
                    Entry::new(MeasureKind::PlannedPath, tr("The portfolio against the plan's single path")),
                    Entry::new(
                        MeasureKind::WithdrawalRate,
                        tr("The withdrawal rate against its rate at the first retirement"),
                    ),
                ];
                if let Some(measure) = choice(ui, tr("What the rule measures"), draft.measure, &measures) {
                    next.measure = measure;
                }
                let share =
                    |ui: &mut Ui, buffers: &mut Buffers, label: &str, n: u8, now: Option<f64>, max: Option<f64>| {
                        let key = field_key(RULE, n);
                        let input =
                            NumberInput::new(label, &key, now, Number::Percent).range(Some(0.0), max).required();
                        number_field(ui, buffers, input).flatten()
                    };
                if let Some(v) = share(ui, buffers, trigger_label(draft.measure), 1, draft.trigger, None) {
                    next.trigger = Some(v);
                }
                if let Some(v) = share(ui, buffers, release_label(draft.measure), 2, draft.release, None) {
                    next.release = Some(v);
                }
                if let Some(v) = share(ui, buffers, tr("Cut to discretionary spending"), 3, draft.cut, Some(1.0)) {
                    next.cut = Some(v);
                }
                let restores = vec![
                    Entry::new(RestoreKind::AtOnce, tr("At once, in full")),
                    Entry::new(RestoreKind::InSteps, tr("In steps, a share of the cut each tax year")),
                ];
                if let Some(restore) = choice(ui, tr("How spending is restored"), draft.restore, &restores) {
                    next.restore = restore;
                }
                if draft.restore == RestoreKind::InSteps
                    && let Some(v) = share(ui, buffers, tr("Given back each tax year"), 4, draft.step, Some(1.0))
                {
                    next.step = Some(v);
                }
                None
            };
            let questions = Questions { valued: true, alerts, body: &mut body };
            questions_fold(ui, &fold, tr("Advanced: the guardrail"), questions, buffers);
            (next != draft).then_some(next)
        });
        if let Some(next) = next {
            out.intents.push(SpendingIntent::EditRule(next));
        }
        // The rule's first control leads only when nothing above it takes the focus.
        out.first = out.first.or(rule);
        Text::new(tr(
            "A rule you set: while the measure is past the trigger, discretionary spending is cut by the share you chose, until the measure passes the release. Essential spending is never cut.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        if draft.kind == RuleKind::Guardrail && draft.measure == MeasureKind::WithdrawalRate {
            let stops = match &draft.until {
                Some(until) => boundary_words(until, &Names::with_people(self.model.names())),
                None => tr("never: it applies to the end of the plan").to_owned(),
            };
            Text::new(trf("The rule stops applying: {when}.", &[("when", &stops)])).show(ui);
            Text::new(tr("Changing when the rule stops applying is not built on this screen yet."))
                .shade(Shade::Muted)
                .show(ui);
        }
        if let Some(text) = self.model.dropped_until_text(&draft) {
            Notice::new(Tone::Warn, text).show(ui);
        }
        if self.model.rule_held()
            && let Some(text) = draft.held_text()
        {
            Notice::new(Tone::Info, text).show(ui);
        }
    }

    /// The cuts the rule made: on the single path by tax year, and how often across the simulated paths.
    fn cuts(&mut self, ui: &mut Ui, results: &SpendingResults) {
        let what_if = results.what_if.is_some();
        let Some(years) = &results.cuts else {
            outline::heading(ui, trf("Spending cuts ({source})", &[("source", source(what_if))]));
            Text::new(tr("No spending rule is set in this result, so nothing is cut.")).show(ui);
            return;
        };
        if let Some(why) = &results.rule_set_aside {
            // The run went on without the rule: no chart of cuts it never made, and no "nothing cut" read as its verdict
            // (rule 15).
            outline::heading(ui, trf("Spending cuts ({source})", &[("source", source(what_if))]));
            crate::sentences::notice(&set_aside_text(why)).show(ui);
            return;
        }
        let labels: Vec<String> = years.iter().map(|y| y.label.clone()).collect();
        let series = vec![(tr("Cut on the single path").to_owned(), years.iter().map(|y| y.cut).collect())];
        let heading = trf(
            "Share of discretionary spending cut on the single path, by tax year ({source})",
            &[("source", source(what_if))],
        );
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency: &results.currency,
            shares: true,
            point: tr("Tax year on the cuts chart"),
        };
        let cut = results.years_cut();
        let planned_path =
            matches!(self.model.rule(), SpendingRuleItem::Guardrail { measure: GuardrailMeasureItem::PlannedPath, .. });
        // How to read the chart and what it adds up to are the chart's own: in its panel.
        series_chart_with(ui, CUTS, &chart, &mut self.buffers, ChartNotes::Shown, |ui, _| {
            Text::new(tr("Each tax year's cut is a share of that year's own discretionary spending, so it is the same in today's money and in the money of each year."))
                .shade(Shade::Muted)
                .show(ui);
            if cut == 0 {
                Text::new(tr("On the single path the rule cuts nothing in any tax year.")).show(ui);
                if planned_path {
                    Text::new(tr(
                        "The portfolio measure compares each path with the scenario's single path without its stress tests, so the single path itself is cut only when a stress test is set.",
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                }
            } else {
                Text::new(trf(
                    "On the single path the rule cuts spending in {n} of {total} tax years.",
                    &[
                        ("n", &integer(u64::try_from(cut).unwrap_or(u64::MAX))),
                        ("total", &integer(u64::try_from(years.len()).unwrap_or(u64::MAX))),
                    ],
                ))
                .show(ui);
            }
        });
        if let Some(paths) = &results.paths {
            paths_text(ui, paths, what_if);
            self.paths_cut_chart(ui, paths, &results.currency, what_if);
        }
    }

    /// The share of all the simulated paths the rule cut spending in, by tax year.
    fn paths_cut_chart(&mut self, ui: &mut Ui, paths: &PathsCut, currency: &str, what_if: bool) {
        let heading =
            trf("Share of simulated paths with spending cut, by tax year ({source})", &[("source", source(what_if))]);
        let Some(years) = &paths.by_tax_year else {
            outline::heading(ui, heading);
            Text::new(tr("This result does not say which tax years the simulated paths were cut in, so there is no chart of them."))
                .shade(Shade::Muted)
                .show(ui);
            return;
        };
        let labels: Vec<String> = years.iter().map(|y| y.label.clone()).collect();
        let series = vec![(tr("Paths cut").to_owned(), years.iter().map(|y| y.share).collect())];
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency,
            shares: true,
            point: tr("Tax year on the paths cut chart"),
        };
        series_chart_with(ui, PATHS_CUT, &chart, &mut self.buffers, ChartNotes::Shown, |ui, _| {
            Text::new(tr(
                "Each tax year's share is of all the simulated paths, those that run short included, so it does not change with the share that last.",
            ))
            .shade(Shade::Muted)
            .show(ui);
        });
    }

    /// The sustainable spending: the settings it runs at, the level at each share, and the plan's own.
    fn sustainable(&mut self, ui: &mut Ui, run: &SpendingRun, results: &SpendingResults, out: &mut Drawn) {
        let what_if = results.what_if.is_some();
        outline::heading(ui, trf("Sustainable spending, in today's money ({source})", &[("source", source(what_if))]));
        let settings = run.settings();
        // The settings are the scenario's, so their fold is kept by it, as the rule's is.
        let fold = format!("{}#{}", field_key(SETTINGS, 2), self.model.scenario().map_or("", |s| s.id.as_str()));
        let buffers = &mut self.buffers;
        let chosen = results.chosen();
        let next = form(ui, 3, tr("Settings of the search"), |ui| {
            let mut next = settings;
            // Both settings are advanced (#429 row 65, #432): they start at the operation's defaults, and fold away
            // until one is changed.
            let key = field_key(SETTINGS, 1);
            let changed = |s: &Settings| s.rate.is_some() || s.scope != Scope::default();
            let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
                let input = NumberInput::new(
                    tr("Share of simulated paths the level is to reach"),
                    &key,
                    Some(settings.rate.unwrap_or(chosen.target)),
                    Number::Percent,
                )
                .range(Some(0.01), Some(1.0))
                .required();
                if let Some(Some(rate)) = number_field(ui, buffers, input) {
                    next.rate = Some(rate);
                }
                let scopes = vec![
                    Entry::new(Scope::All, tr("All expenses")),
                    Entry::new(Scope::DiscretionaryOnly, tr("Discretionary expenses only")),
                ];
                if let Some(scope) = choice(ui, tr("Spending the search scales"), settings.scope, &scopes) {
                    next.scope = scope;
                }
                (next != settings).then(|| changed(&next))
            };
            let questions = Questions { valued: changed(&settings), alerts: vec![key.clone()], body: &mut body };
            questions_fold(ui, &fold, tr("Advanced: settings of the search"), questions, buffers);
            (next != settings).then_some(next)
        });
        out.settings = next;
        Text::new(tr(
            "The share, the band beside it and the spending scaled are settings you can change, not recommendations. The band's shares are the defaults; changing them on this screen is not built yet.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        Text::new(level_text(&chosen, &results.currency)).show(ui);
        let rows = results
            .levels
            .iter()
            .map(|level| {
                let asked = if level.chosen {
                    trf("{share} (the share chosen)", &[("share", &percent(level.target))])
                } else {
                    percent(level.target)
                };
                let amount = match (level.outcome, level.annual_spending) {
                    (Outcome::Found, Some(amount)) => money(&results.currency, amount, Style::NoMinor),
                    (Outcome::AboveSearchRange, _) => tr("Above the largest level tried").to_owned(),
                    _ => tr("Not reached even with none").to_owned(),
                };
                vec![asked, amount, percent(level.success_rate)]
            })
            .collect();
        let data = TableData {
            label: trf("Spending at each share of paths, in today's money ({source})", &[("source", source(what_if))]),
            headers: vec![
                tr("Share of paths asked for").to_owned(),
                tr("Yearly spending, in today's money").to_owned(),
                tr("Share of paths that last at it").to_owned(),
            ],
            rows,
        };
        // The section's heading also covers the search's settings above, so the table's panel has no title of its own.
        Panel::untitled().show(ui, |ui| table(ui, &data, &TableOptions::full_height()));
        let counted = results.counted_in.clone().unwrap_or_else(|| tr("the plan's first month").to_owned());
        Text::new(trf(
            "The plan's own spending, counted in {month}: {amount} a year in today's money. With it, {share} of simulated paths last to the end of the plan.",
            &[
                ("month", &counted),
                ("amount", &money(&results.currency, results.current_spending, Style::NoMinor)),
                ("share", &percent(results.current_success_rate)),
            ],
        ))
        .show(ui);
        let scaled = match results.scope {
            Scope::All => tr("every expense stream"),
            Scope::DiscretionaryOnly => tr("the discretionary expense streams"),
        };
        Text::new(trf(
            "The search scaled {scaled} by one factor, in {runs} runs of {paths} simulated paths each, drawn the same way every time, so the same plan gives the same answer. Debt payments and one-time items are not scaled.",
            &[
                ("scaled", scaled),
                ("runs", &integer(u64::from(results.search_runs))),
                ("paths", &integer(u64::from(results.search_paths))),
            ],
        ))
        .shade(Shade::Muted)
        .show(ui);
    }
}

/// How often the rule cut across the simulated paths, in words.
fn paths_text(ui: &mut Ui, paths: &PathsCut, what_if: bool) {
    outline::heading(
        ui,
        trf("How often the rule cut across the simulated paths ({source})", &[("source", source(what_if))]),
    );
    let lasted = trf(
        "Of {paths} simulated paths, {lasted} last to the end of the plan.",
        &[("paths", &integer(u64::from(paths.paths))), ("lasted", &integer(u64::from(paths.succeeded)))],
    );
    Text::new(lasted).show(ui);
    match paths.cut_share {
        Some(share) => {
            Text::new(trf(
                "In {share} of the paths that last, the rule cut spending at least once. A cut is not a failure.",
                &[("share", &percent(share))],
            ))
            .show(ui);
        }
        None => {
            Text::new(tr("No simulated path lasts, so there is no share of lasting paths with a cut.")).show(ui);
        }
    }
    if let Some(spread) = &paths.periods_cut {
        Text::new(trf(
            "In the lasting paths with a cut, spending was cut in {p50} tax years at the median, {p10} at the 10th percentile and {p90} at the 90th.",
            &[("p50", &decimal(spread.p50, 0)), ("p10", &decimal(spread.p10, 0)), ("p90", &decimal(spread.p90, 0))],
        ))
        .show(ui);
    }
}

/// How far the run has gone, why the last one failed or that it was cancelled, with the way to run again.
fn run_status(ui: &mut Ui, run: &SpendingRun, out: &mut Drawn) {
    if run.shows_other_mode()
        && let Some(landed) = run.landed()
    {
        let text = if landed.what_if.is_some() {
            tr(
                "The results below are of the what-if copy, not of the household: the household's own run has given no result yet.",
            )
        } else {
            tr(
                "The results below are of the household, not of the what-if copy: the what-if run has given no result yet.",
            )
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if let Some(progress) = run.progress() {
        let (done, total) = (u64::from(progress.done), u64::from(progress.total));
        let text = match progress.step {
            Step::Cuts if total == 0 => tr("Projecting the single path.").to_owned(),
            Step::Cuts => trf(
                "Reading the cuts on the single path: {done} of {total} tax years.",
                &[("done", &integer(done)), ("total", &integer(total))],
            ),
            Step::Paths => trf(
                "Running the simulated paths: {done} of {total}.",
                &[("done", &integer(done)), ("total", &integer(total))],
            ),
            Step::Search => trf(
                "Searching for the sustainable spending: {done} simulated paths run so far.",
                &[("done", &integer(done))],
            ),
        };
        Text::new(text).show(ui);
        let share = if total > 0 { done as f64 / total as f64 } else { 0.0 };
        if total > 0 {
            Progress::new(share as f32).label(tr("Spending results progress")).show(ui);
        }
        if run.landed().is_some() {
            Text::new(tr("Updating: the results below are the last ones, until the new run finishes."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }
    if let Some(failure) = run.failure() {
        let text = trf(
            "The spending results could not be worked out: {message} ({code})",
            &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
        );
        Notice::new(Tone::Warn, text).show(ui);
        if run.landed().is_some() {
            Notice::new(
                Tone::Warn,
                tr("The results below are from the run before the one that failed, so they may not show the latest changes."),
            )
            .show(ui);
        }
    }
    if run.cancelled() && !run.running() {
        let text = if run.landed().is_some() {
            tr(
                "The run was cancelled. The results below are from the run before it, so they may not show the latest changes.",
            )
        } else {
            tr("The run was cancelled, so there are no spending results to show.")
        };
        Notice::new(Tone::Warn, text).show(ui);
    }
    if (run.cancelled() || run.failure().is_some()) && !run.running() {
        let again = flat::icon_button(tr("Run again"), flat::AGAIN)
            .description(tr("Works out the cuts and the sustainable spending again."))
            .show(ui);
        out.first = out.first.or(Some(again.response.id));
        out.run_again = again.clicks > 0;
    }
}
