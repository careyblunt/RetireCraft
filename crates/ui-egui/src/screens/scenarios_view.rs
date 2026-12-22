//! The Scenarios screen's view (docs/07 §11.2 "Scenarios", §11.7 C1, C3, C5, C7, C9): the household's scenarios with
//! rename, clone and delete; the what-if sliders; the comparison of key results and assumptions, side by side, from the
//! shell's `compare` run; and the current scenario's moves between regions. It reads the [`ScenariosModel`] and turns
//! what the user does into [`ScenariosIntent`]s, which it hands to the model once the pass has drawn. It changes nothing
//! itself.

use super::assumptions::source_line;
use super::assumptions_view::{Fold, assumptions};
use super::compare::{CompareRun, Landed, RESULTS, result_name};
use super::data::Source;
use super::event_fields::{Anchors, EditorState, point_field};
use super::fields::{
    Buffers, Folded, Number, NumberInput, choice_at, deletion_question, field_key, form, month_field, number_field,
    pack_form_with, reading_notices, required_text_field, text_field_at, what_if_notice,
};
use super::needs::{self, AddForm, Need};
use super::scenarios::{
    Comparison, PersonDates, PlanAssumption, RETIRE_FROM, RETIRE_TO, RETURN_SHIFT, SPENDING_FROM, SPENDING_TO,
    ScenariosIntent, ScenariosModel, points_text, result_text, share_text,
};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::flat;
use crate::format::{basis, integer, money, month_text, percent};
use crate::i18n::{tr, tr_text, trf};
use crate::outline::{self, SUBSECTION_LEVEL};
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{ShellModel, View};
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::value_drag::Slider;
use retirecraft_money::Style;
use retirecraft_ops::Assumption;

/// The Scenarios screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct ScenariosScreen {
    /// The view model.
    pub model: ScenariosModel,
    buffers: Buffers,
    state: EditorState,
    /// Where the focus goes once the next pass has drawn.
    focus_back: Option<Back>,
    /// The scenario whose clone form or deletion question is open, for the focus to go back to its button.
    opener: Option<String>,
}

/// The control the focus goes to when a question or a form opens or closes (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The first field of the clone form, just opened.
    CloneForm,
    /// The clone button of the scenario that opened the form.
    Clone,
    /// The delete button of the scenario asked about.
    Delete,
    /// A neutral control once a scenario is gone: the first clone button.
    Neutral,
    /// The first field of the move form, just opened.
    MoveForm,
    /// The add-a-move button.
    AddMove,
    /// After a move is removed: the add-a-move button, or the move form's first field while the form is open.
    Moves,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
struct Drawn {
    intents: Vec<ScenariosIntent>,
    /// Each scenario's clone and delete buttons, by its id.
    clone_buttons: Vec<(String, Id)>,
    delete_buttons: Vec<(String, Id)>,
    clone_field: Option<Id>,
    move_field: Option<Id>,
    add_move: Option<Id>,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

/// The key results of spending or measured against it: with no spending they mean nothing yet, and are left out (#392).
const SPENDING_MEASURED: [&str; 4] = ["lifetime_spending", "shortfall_total", "success_rate", "cut_share"];

/// The key prefix of the clone form's field.
const CLONE: &str = "+1";
/// The key prefix of the move form's fields.
const MOVE: &str = "+2";
/// The key prefix of the plan's assumptions' fields.
const ASSUMPTIONS: &str = "+3";
/// The key prefix of the plan's twelve figures' fields, and of their fold.
const FIGURES: &str = "+4";
/// The key prefix of the pack's decisions' fields, and of their fold.
const DECISIONS: &str = "+5";
/// The key prefix of each person's retirement month and life expectancy fields (#457).
const DATES: &str = "+6";

impl ScenariosScreen {
    /// Shows the Scenarios screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        // The comparison runs, or runs again, when what it is of changed since it last ran (C3, C4).
        if let Some(ask) = self.model.ask()
            && let Some(run) = shell.compare(ask)
            && run.running()
        {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let what_if = shell.what_if();
        let run = shell.compare_run();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, run, what_if, &mut out);
            out
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A measuring run leaves the focus to give and what to announce for the real run, which makes them (#211, #212).
        let find = |list: &[(String, Id)], id: Option<&String>| {
            id.and_then(|id| list.iter().find(|(s, _)| s == id)).map(|(_, b)| *b)
        };
        let first_clone = drawn.clone_buttons.first().map(|(_, id)| *id);
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::CloneForm => drawn.clone_field,
            Back::Clone => find(&drawn.clone_buttons, self.opener.as_ref()),
            Back::Delete => find(&drawn.delete_buttons, self.opener.as_ref()).or(first_clone),
            Back::Neutral => first_clone,
            Back::MoveForm => drawn.move_field,
            Back::AddMove => drawn.add_move,
            // A move removed: the add button, or while the form is open in its place, the form's first field.
            Back::Moves => drawn.add_move.or(drawn.move_field),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        if let Some(form) = drawn.go {
            shell.ask_form(form);
        }
        for intent in drawn.intents {
            if let ScenariosIntent::OpenClone(id) | ScenariosIntent::AskDelete(id) = &intent {
                self.opener = Some(id.clone());
            }
            let wanted = match &intent {
                ScenariosIntent::OpenClone(_) => Some(Back::CloneForm),
                ScenariosIntent::CloseClone | ScenariosIntent::Clone => Some(Back::Clone),
                ScenariosIntent::CancelDelete => Some(Back::Delete),
                ScenariosIntent::ConfirmDelete => Some(Back::Neutral),
                ScenariosIntent::OpenMove => Some(Back::MoveForm),
                ScenariosIntent::CloseMove | ScenariosIntent::AddMove => Some(Back::AddMove),
                ScenariosIntent::RemoveMove(_) => Some(Back::Moves),
                _ => None,
            };
            self.model.apply(shell, intent);
            let (clone_open, move_open) = (self.model.clone_draft().is_some(), self.model.new_move().is_some());
            // A form whose add was refused stays open, and the focus stays in it.
            let focus = wanted.filter(|back| match back {
                Back::CloneForm => clone_open,
                Back::Clone => !clone_open,
                Back::MoveForm => move_open,
                Back::AddMove => !move_open,
                Back::Delete | Back::Neutral | Back::Moves => true,
            });
            if focus.is_some() {
                self.focus_back = focus;
            }
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, run: Option<&CompareRun>, what_if: bool, out: &mut Drawn) {
        if let Some(reading) = self.model.reading() {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        self.list(ui, out);
        if let Some(removal) = self.model.removal().cloned() {
            match deletion_question(ui, &removal, tr("Delete the scenario")) {
                Some(true) => out.intents.push(ScenariosIntent::ConfirmDelete),
                Some(false) => out.intents.push(ScenariosIntent::CancelDelete),
                None => {}
            }
        }
        self.assumptions(ui, out);
        self.sliders(ui, what_if, out);
        self.comparison(ui, run, out);
        self.moves(ui, out);
    }

    /// The scenarios: each one's name, which renames it, and its clone and delete buttons; then the clone form.
    fn list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        outline::heading(ui, tr("Scenarios of this household"));
        Text::new(tr(
            "A scenario is a set of decisions over the household's facts. The current one is chosen in the top bar.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        let current = self.model.scenario().map(str::to_owned);
        let scenarios: Vec<(String, String)> =
            self.model.scenarios().iter().map(|s| (s.id.clone(), s.name.clone())).collect();
        if scenarios.is_empty() {
            Text::new(tr("The household has no scenarios.")).show(ui);
        }
        // In the what-if mode the actions it would always refuse are turned off, and the screen says why (R15).
        if let Some(limits) = self.model.what_if_limits() {
            Notice::new(Tone::Info, limits).show(ui);
        }
        let can_delete = self.model.can_delete();
        for (id, name) in &scenarios {
            let can_change = self.model.can_rename_or_copy(id);
            let buffers = &mut self.buffers;
            // Each scenario's controls are kept apart by its id, so two never share a widget.
            ui.push_id(id, |ui| {
                let heading = if current.as_deref() == Some(id.as_str()) {
                    trf("{scenario} (the current scenario)", &[("scenario", name)])
                } else {
                    name.clone()
                };
                outline::subheading(ui, heading);
                let label = trf("Name of {scenario}", &[("scenario", name)]);
                let renamed = ui
                    .add_enabled_ui(can_change, |ui| required_text_field(ui, &label, buffers, &field_key(id, 1), name))
                    .inner;
                if let Some(next) = renamed {
                    out.intents.push(ScenariosIntent::Rename { id: id.clone(), name: next });
                }
                Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                    let clone = flat::icon_button(trf("Copy {scenario}…", &[("scenario", name)]), flat::COPY)
                        .description(tr("Makes a new scenario with every decision of this one, under a name you give."))
                        .enabled(can_change)
                        .show(ui);
                    out.clone_buttons.push((id.clone(), clone.response.id));
                    if clone.clicks > 0 {
                        out.intents.push(ScenariosIntent::OpenClone(id.clone()));
                    }
                    let delete = flat::icon_button(trf("Delete {scenario}…", &[("scenario", name)]), flat::REMOVE)
                        .description(tr("Shows what deleting it would change, and asks before anything is deleted."))
                        .enabled(can_delete)
                        .show(ui);
                    out.delete_buttons.push((id.clone(), delete.response.id));
                    if delete.clicks > 0 {
                        out.intents.push(ScenariosIntent::AskDelete(id.clone()));
                    }
                });
            });
        }
        if let Some(draft) = self.model.clone_draft().cloned() {
            let heading = trf("New copy of {scenario}", &[("scenario", &self.model.name_of(&draft.from))]);
            let buffers = &mut self.buffers;
            let (intents, first) = form(ui, 3, &heading, |ui| {
                let mut intents = Vec::new();
                let (name, first) =
                    text_field_at(ui, tr("New scenario's name"), buffers, &field_key(CLONE, 1), &draft.name);
                if let Some(name) = name {
                    intents.push(ScenariosIntent::EditClone(name));
                }
                Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                    if flat::icon_button(tr("Make the copy"), flat::CONFIRM).show(ui).clicks > 0 {
                        intents.push(ScenariosIntent::Clone);
                    }
                    if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                        intents.push(ScenariosIntent::CloseClone);
                    }
                });
                (intents, first)
            });
            out.intents.extend(intents);
            out.clone_field = first;
        }
    }

    /// The current scenario's assumptions, each with what it is, its value and where the value came from (#431, #433):
    /// a couple's survivor share, unfolded; the twelve figures Create asks, under the line that sums them up, in their
    /// "Advanced" fold; and the pack's decisions for the plan, drawn by the shared pack form with its own fold.
    fn assumptions(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some((id, scenario)) = self.model.current().map(|s| (s.id.clone(), s.name.clone())) else { return };
        outline::heading(ui, trf("Assumptions in {scenario}", &[("scenario", &scenario)]));
        if let Some(why) = self.model.defaults_error() {
            Notice::new(Tone::Warn, trf("The country's published figures could not be read: {why}", &[("why", why)]))
                .show(ui);
        }
        let dates = self.model.dates();
        if !dates.is_empty() {
            outline::subheading(ui, tr("Retirement and life expectancy"));
            Text::new(tr("Each person's dates in this plan. Another plan keeps its own.")).shade(Shade::Muted).show(ui);
            for person in &dates {
                if let Some(dates) = self.dates(ui, &scenario, person) {
                    out.intents.push(ScenariosIntent::Dates { person: person.person.clone(), dates });
                }
            }
        }
        for (i, item) in self.model.plan_assumptions().iter().enumerate() {
            let key = field_key(ASSUMPTIONS, u8::try_from(i + 1).unwrap_or(u8::MAX));
            if let Some(share) = self.survivor_share(ui, &key, item) {
                out.intents.push(ScenariosIntent::SurvivorShare(share));
            }
        }
        if let Some(figures) = self.model.figures() {
            outline::subheading(ui, tr("Inflation and returns"));
            let field = |a: Assumption| format!("{FIGURES}/{}", a.path());
            // Kept by the plan, so a fold opened in one plan is not carried to another (#443).
            let key = format!("{FIGURES}/#{id}");
            let fold = Fold {
                key: &key,
                field: &field,
                arithmetic: figures.arithmetic(),
                valued: figures.valued(),
                title: tr("Advanced: assumptions"),
                lead: None,
            };
            for (assumption, value) in assumptions(ui, &figures, &fold, &mut self.buffers) {
                out.intents.push(ScenariosIntent::Figure(assumption, value));
            }
        }
        if let Some((fields, values)) = self.model.decisions() {
            outline::subheading(ui, tr("The country's rules for this plan"));
            let title = tr("Advanced: the country's rules for this plan");
            let folded = Folded::plain(title).in_scope(&id);
            let currency = self.model.currency();
            // A decision that names a person, such as Marriage Allowance, offers the household's people (#434).
            self.buffers.offer_people(self.model.people());
            let edits = pack_form_with(ui, DECISIONS, &fields, values, &mut self.buffers, currency, folded);
            if !edits.is_empty() {
                out.intents.push(ScenariosIntent::Decisions(edits));
            }
        }
    }

    /// A person's retirement month and life expectancy in the plan `scenario` (#457), each field named with the person,
    /// so a couple's four never share a name (rule 21); or the line that the plan sets none for them. What was
    /// committed, if anything: an emptied life expectancy commits nothing and says why beside the field.
    fn dates(&mut self, ui: &mut Ui, scenario: &str, person: &PersonDates) -> Option<super::data::PersonPolicyItem> {
        let name = [("person", person.name.as_str())];
        let Some(dates) = person.dates else {
            Text::new(trf(
                "No retirement month or life expectancy is set for {person} in {scenario}.",
                &[("person", &person.name), ("scenario", scenario)],
            ))
            .show(ui);
            return None;
        };
        let prefix = format!("{DATES}/{}", person.person);
        let mut next = dates;
        let label = trf("Retirement month: {person}", &name);
        if let Some(month) = month_field(ui, &label, &mut self.buffers, &field_key(&prefix, 1), Some(dates.retirement))
        {
            next.retirement = month;
        }
        let key = field_key(&prefix, 2);
        let label = trf("Life expectancy: {person}", &name);
        let age = Some(f64::from(dates.life_expectancy_age));
        let input = NumberInput::new(&label, &key, age, Number::Whole(Some(tr("years"))))
            .range(Some(1.0), Some(120.0))
            .help(tr("The age the plan assumes they live to."))
            .required();
        if let Some(Some(age)) = number_field(ui, &mut self.buffers, input) {
            next.life_expectancy_age = age.round().clamp(1.0, 120.0) as u8;
        }
        (next != dates).then_some(next)
    }

    /// The survivor share's field, with a short line under it saying where its value came from (the full reference in
    /// its tooltip and in the field's accessible description), then what the share is and an example worked on the
    /// plan's own spending. What was committed, if anything.
    fn survivor_share(&mut self, ui: &mut Ui, key: &str, item: &PlanAssumption) -> Option<Option<f64>> {
        let (short, full) = source_lines(item);
        let input =
            NumberInput::new(tr("Spending that continues after the first death"), key, item.value, Number::Percent)
                .range(Some(0.0), Some(1.0))
                .description(&full);
        let committed = number_field(ui, &mut self.buffers, input);
        Text::new(short).shade(Shade::Muted).show(ui).on_hover_text(full);
        Text::new(tr(
            "When one of you dies, the household usually spends less, but not half as much: the home, heating and many bills cost about the same for one person. This share is how much of your household's spending the plan keeps paying for after the first death.",
        ))
        .show(ui);
        let spending = self.model.spending();
        if let Some(share) = item.value
            && spending > 0.0
        {
            let currency = self.model.currency().to_owned();
            Text::new(trf(
                "At {share}, this plan's spending of {before} a year becomes {after} a year after the first death, in plan-start money.",
                &[
                    ("share", &share_text(share)),
                    ("before", &money(&currency, spending, Style::NoMinor)),
                    ("after", &money(&currency, spending * share, Style::NoMinor)),
                ],
            ))
            .shade(Shade::Muted)
            .show(ui);
        }
        committed
    }

    /// The what-if sliders: each person's retirement age, the spending and the return.
    fn sliders(&mut self, ui: &mut Ui, what_if: bool, out: &mut Drawn) {
        let Some(sliders) = self.model.sliders() else { return };
        outline::heading(ui, tr("Try a change"));
        Text::new(if what_if {
            tr(
                "What-if mode is on: each slider's change is held on a copy and shown on every results screen. Nothing is saved unless the edits are kept as a new scenario.",
            )
        } else {
            tr(
                "Moving a slider turns what-if mode on, so the change is held on a copy and shown on every results screen. Nothing is saved unless the edits are kept as a new scenario.",
            )
        })
        .shade(Shade::Muted)
        .show(ui);
        for person in &sliders.ages {
            let label = trf("Retirement age: {person}", &[("person", &person.name)]);
            let mut age = f64::from(person.age.clamp(RETIRE_FROM, RETIRE_TO));
            let text = trf("{age} years", &[("age", &person.age.to_string())]);
            let shown = Field::new(label.clone()).show(ui, |ui, _| {
                Slider::new(Bind::bound(&mut age), f64::from(RETIRE_FROM)..=f64::from(RETIRE_TO))
                    .step(1.0)
                    .value_text(text.clone())
                    .show(ui)
            });
            Text::new(text).show(ui);
            if let Some(age) = shown.inner.and_then(|s| s.events.committed().copied()) {
                let age = u8::try_from(age.round().clamp(0.0, 120.0) as i64).unwrap_or(RETIRE_FROM);
                out.intents.push(ScenariosIntent::RetirementAge { person: person.person.clone(), age });
            }
        }
        let currency = self.model.currency().to_owned();
        let mut share = sliders.spending.clamp(SPENDING_FROM, SPENDING_TO);
        // A plan with no expenses yet has no amount to scale: £0 a year would read as a level it was set to (#392).
        let spending_text = if sliders.saved_spending > 0.0 {
            trf(
                "{share} of the saved spending: {amount} a year in plan-start money",
                &[
                    ("share", &percent(sliders.spending)),
                    ("amount", &money(&currency, sliders.saved_spending * sliders.spending, Style::NoMinor)),
                ],
            )
        } else {
            trf("{share} of the saved spending: the plan has no expenses yet", &[("share", &percent(sliders.spending))])
        };
        let shown = Field::new(tr("Spending level")).show(ui, |ui, _| {
            Slider::new(Bind::bound(&mut share), SPENDING_FROM..=SPENDING_TO)
                .step(0.05)
                .value_text(spending_text.clone())
                .show(ui)
        });
        Text::new(spending_text).show(ui);
        if let Some(share) = shown.inner.and_then(|s| s.events.committed().copied()) {
            out.intents.push(ScenariosIntent::Spending(share));
        }
        let mut shift = sliders.return_shift.clamp(-RETURN_SHIFT, RETURN_SHIFT);
        let return_text = trf("Mean returns {shift} than saved", &[("shift", &points_text(sliders.return_shift))]);
        let return_text =
            if sliders.return_shift == 0.0 { tr("Mean returns as saved").to_owned() } else { return_text };
        let shown = Field::new(tr("Return")).show(ui, |ui, _| {
            Slider::new(Bind::bound(&mut shift), -RETURN_SHIFT..=RETURN_SHIFT)
                .step(0.005)
                .value_text(return_text.clone())
                .show(ui)
        });
        Text::new(return_text).show(ui);
        if let Some(shift) = shown.inner.and_then(|s| s.events.committed().copied()) {
            out.intents.push(ScenariosIntent::Return(shift));
        }
    }

    /// The comparison: the run's state, the key results and the assumptions side by side, and what the differences are.
    fn comparison(&mut self, ui: &mut Ui, run: Option<&CompareRun>, out: &mut Drawn) {
        outline::heading(ui, tr("Scenarios side by side"));
        if self.model.ask().is_none() {
            Text::new(tr(
                "A comparison needs at least two scenarios. Copy this one, change the copy, and the two are compared here.",
            ))
            .show(ui);
            return;
        }
        let mut paths = self.model.paths();
        let toggle = Checkbox::new(Bind::bound(&mut paths))
            .label(tr("Run simulated paths too"))
            .description(tr("Adds each scenario's share of simulated paths that last the plan. It takes longer."))
            .show(ui);
        if let Some(on) = toggle.events.committed() {
            out.intents.push(ScenariosIntent::SetPaths(*on));
        }
        let Some(run) = run else { return };
        if let Some((done, total)) = run.progress() {
            let text = if total == 0 {
                tr("Comparing the scenarios.").to_owned()
            } else {
                trf(
                    "Comparing the scenarios: {done} of {total} simulated paths.",
                    &[("done", &integer(u64::from(done))), ("total", &integer(u64::from(total)))],
                )
            };
            Text::new(text).show(ui);
            let share = if total > 0 { f64::from(done) / f64::from(total) } else { 0.0 };
            Progress::new(share as f32).label(tr("Comparison progress")).show(ui);
            // The last comparison stays shown, at full contrast, under the words that say it is updating (C3).
            if run.landed().is_some() {
                Notice::new(Tone::Info, tr("Updating: the figures below are from the last comparison.")).show(ui);
            }
        }
        if let Some(failure) = run.failure() {
            let mut text = trf(
                "The scenarios could not be compared: {message} ({code})",
                &[("message", &tr_text(&failure.message)), ("code", &failure.code)],
            );
            if run.landed().is_some() {
                text.push(' ');
                text.push_str(tr(
                    "Both tables below, the key results and the assumptions, are from an earlier run, so they may not show the latest changes.",
                ));
            }
            Notice::new(Tone::Warn, text).show(ui);
        }
        if run.cancelled() && !run.running() {
            let text = if run.landed().is_some() {
                tr(
                    "The run was cancelled. Both tables below, the key results and the assumptions, are from an earlier run, so they may not show the latest changes.",
                )
            } else {
                tr("The run was cancelled, so there is no comparison to show.")
            };
            Notice::new(Tone::Warn, text).show(ui);
        }
        let Some(landed) = run.landed() else { return };
        if let Some(replayed) = &landed.what_if {
            what_if_notice(ui, replayed);
        }
        out.go = self.landed_comparison(ui, landed);
    }

    /// A comparison that landed: its key results and the scenarios' assumptions and decisions, both as the run read the
    /// household, so the two tables are of the same moment.
    ///
    /// What the scenarios still need, together, as the run read the household (#392, rule 15): with nothing to project,
    /// it is said in place of the key results; otherwise above them, and with no spending the results measured against
    /// spending are left out. The form a button of it asked for.
    fn landed_comparison(&self, ui: &mut Ui, landed: &Landed) -> Option<AddForm> {
        let mut comparison = self.model.comparison(landed);
        // Each scenario's own needs, in the order of the columns: a scenario is judged on what it has, not its siblings.
        let scenarios = &landed.result.scenarios;
        let needs: Vec<Vec<Need>> =
            scenarios.iter().map(|row| needs::of(&landed.household, &row.scenario.id)).collect();
        if !needs.is_empty() && needs.iter().all(|n| needs::blocks(n)) {
            outline::heading(ui, trf("Key results, {basis}", &[("basis", basis(comparison.real))]));
            return needs.first().and_then(|n| needs::show(ui, n, View::Scenarios));
        }
        let mut form = None;
        for (row, need) in scenarios.iter().zip(&needs).filter(|(_, n)| !n.is_empty()) {
            let title = trf("What {scenario} still needs", &[("scenario", &row.scenario.name)]);
            form = form.or(needs::notice(ui, &title, need, View::Scenarios, needs::blocks(need)));
        }
        // A scenario with nothing to project has no results, and what is measured against spending means nothing for
        // one with no spending: their cells say so, and a difference from a first scenario left blank is no difference.
        let blocked: Vec<bool> = needs.iter().map(|n| needs::blocks(n)).collect();
        let unmeasured: Vec<bool> = needs.iter().map(|n| needs::no_spending(n)).collect();
        for line in &mut comparison.results {
            let Some(key) = RESULTS.iter().copied().find(|key| result_name(key) == line.label) else { continue };
            let measured = SPENDING_MEASURED.contains(&key);
            let blank: Vec<Option<&str>> = (0..line.cells.len())
                .map(|at| {
                    if blocked.get(at).copied().unwrap_or(false) {
                        Some(tr("no result: nothing to project yet"))
                    } else if measured && unmeasured.get(at).copied().unwrap_or(false) {
                        Some(tr("not measured: no spending yet"))
                    } else {
                        None
                    }
                })
                .collect();
            let first_blank = blank.first().is_some_and(Option::is_some);
            for (at, cell) in line.cells.iter_mut().enumerate() {
                if let Some(words) = blank.get(at).copied().flatten() {
                    *cell = words.to_owned();
                    if let Some(value) = line.values.get_mut(at) {
                        *value = None;
                    }
                } else if first_blank && let Some(Some(value)) = line.values.get(at) {
                    *cell = result_text(key, *value, &comparison.currency);
                }
            }
            if first_blank || blank.iter().skip(1).all(Option::is_some) {
                line.differs = false;
            }
        }
        let first = comparison.columns.first().cloned().unwrap_or_default();
        Text::new(trf(
            "Each scenario is set beside {first}, the current scenario. A difference says how much more or less it is; it does not say which to choose.",
            &[("first", &first)],
        ))
        .shade(Shade::Muted)
        .show(ui);
        let heading = trf("Key results, {basis}", &[("basis", basis(comparison.real))]);
        compare_table(ui, &heading, tr("Result"), &comparison, &comparison.results, |ui| {
            if !comparison.paths {
                Text::new(tr("Shares of simulated paths are not shown: tick Run simulated paths too to add them."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        });
        let differing: Vec<&str> =
            comparison.assumptions.iter().filter(|l| l.differs).map(|l| l.label.as_str()).collect();
        let differences = if differing.is_empty() {
            tr("The scenarios make the same assumptions and decisions in every line above.").to_owned()
        } else {
            trf("Lines that differ between the scenarios: {lines}.", &[("lines", &differing.join("; "))])
        };
        compare_table(
            ui,
            tr("Assumptions and decisions"),
            tr("Assumption or decision"),
            &comparison,
            &comparison.assumptions,
            |ui| {
                Text::new(differences.clone()).show(ui);
            },
        );
        for warning in &comparison.warnings {
            crate::sentences::show(ui, warning);
        }
        figures_and_disclaimer(ui, &landed.result.figures, &landed.result.disclaimer);
        form
    }

    /// The current scenario's moves between regions, as a dated list, with the form for a new one.
    fn moves(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some(scenario) = self.model.current().map(|s| s.name.clone()) else { return };
        outline::heading(ui, trf("Moves between regions in {scenario}", &[("scenario", &scenario)]));
        let moves = self.model.moves();
        if moves.is_empty() {
            Text::new(tr("No moves: the household stays in its region.")).show(ui);
        }
        for row in &moves {
            let when = row.month.map_or_else(|| tr("a month the timeline could not work out").to_owned(), month_text);
            let text = trf(
                "{when}: moves to the region {region}, at {point}",
                &[("when", &when), ("region", &row.region), ("point", &row.point)],
            );
            ui.push_id((2u8, row.index), |ui| {
                Text::new(text.clone()).show(ui);
                if row.month.is_none() {
                    Text::new(tr(
                        "The projection sets this move aside, so it does not change where tax is worked out.",
                    ))
                    .show(ui);
                }
                let remove = flat::icon_button(
                    trf("Remove the move to {region} ({when})", &[("region", &row.region), ("when", &when)]),
                    flat::REMOVE,
                )
                .description(tr("Removes the move from this scenario. Undo puts it back."))
                .show(ui);
                if remove.clicks > 0 {
                    out.intents.push(ScenariosIntent::RemoveMove(row.index));
                }
            });
        }
        for warning in self.model.moves_warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        let regions = self.model.regions();
        if regions.is_empty() {
            Text::new(tr("This country's rules have no regions to move between.")).shade(Shade::Muted).show(ui);
            return;
        }
        let Some(draft) = self.model.new_move().cloned() else {
            let add = flat::icon_button(tr("Add a move"), flat::ADD)
                .description(tr("Adds a dated move to another region to this scenario."))
                .show(ui);
            out.add_move = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(ScenariosIntent::OpenMove);
            }
            return;
        };
        let anchors = self
            .model
            .reading()
            .map(|r| Anchors::of_household(&r.household, self.model.milestones()))
            .unwrap_or_default();
        let region_help = self
            .model
            .region()
            .map(|code| trf("This household's own region is {region}.", &[("region", &self.model.region_name(code))]));
        // The regions by name, each standing for the pack's code it is stored as (#434); until one is chosen, a line
        // that asks for one.
        let mut entries: Vec<Entry<String>> = Vec::new();
        if !regions.iter().any(|(code, _)| *code == draft.region) {
            entries.push(Entry::new(draft.region.clone(), tr("Choose a region").to_owned()));
        }
        entries.extend(regions.into_iter().map(|(code, name)| Entry::new(code, name)));
        let heading = trf("New move in {scenario}", &[("scenario", &scenario)]);
        let state = &mut self.state;
        let (intents, first) = form(ui, 3, &heading, |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (region, first) = ui
                .push_id(field_key(MOVE, 1), |ui| choice_at(ui, tr("Region moved to"), draft.region.clone(), &entries))
                .inner;
            if let Some(region) = region {
                next.region = region;
            }
            if let Some(help) = &region_help {
                Text::new(help.clone()).shade(Shade::Muted).show(ui);
            }
            if let Some(point) =
                point_field(ui, tr("Moves at"), &field_key(MOVE, 2), draft.from.as_ref(), &anchors, state)
            {
                next.from = Some(point);
            }
            if next != draft {
                intents.push(ScenariosIntent::EditMove(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the move"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(ScenariosIntent::AddMove);
                }
                if flat::icon_button(tr("Cancel adding the move"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(ScenariosIntent::CloseMove);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.move_field = first;
    }
}

/// Who published a cited source, short (used only for the survivor share, whose titles start with the publisher; a
/// title of another form, such as a default's "the app's own working …", is cut at its first comma): its title up to the first comma ("DWP" for "DWP, Households Below Average
/// Income: …"), the way the packs' titles start; the whole title when it has no comma.
fn publisher(title: &str) -> &str {
    title.split_once(", ").map_or(title, |(head, _)| head).trim()
}

/// Where a plan assumption's value came from: the short line shown under its field, and the full reference, given in
/// the line's tooltip and as the field's accessible description so the keyboard and a screen reader reach it.
fn source_lines(item: &PlanAssumption) -> (String, String) {
    let published = item.default.as_ref().map(|c| {
        let short = trf(
            "Figure from {publisher}: {value}",
            &[("value", &share_text(c.value)), ("publisher", &tr_text(publisher(&c.source.title)))],
        );
        let full = trf(
            "The figure is {value}, from {source}.",
            &[
                ("value", &share_text(c.value)),
                ("source", &source_line(&c.source.title, &c.source.id, c.source.figures_year)),
            ],
        );
        (short, full)
    });
    match (&item.source, published) {
        (Source::Cited { .. }, Some((short, full))) => (short, full),
        // A cited source the pack no longer offers as its default.
        (Source::Cited { source, figures_year, .. }, None) => {
            let full = trf(
                "Published figure, from source {source}, figures for {year}.",
                &[("source", source), ("year", &figures_year.to_string())],
            );
            (tr("Published figure").to_owned(), full)
        }
        (Source::Entered, Some((short, full))) => (
            trf("Your own figure. {published}", &[("published", &short)]),
            trf("Your own figure. {published} Type it to use it.", &[("published", &full)]),
        ),
        (Source::Entered, None) => (
            tr("Your own figure.").to_owned(),
            tr("Your own figure. This country has no published figure for it.").to_owned(),
        ),
        (Source::NotEntered, Some((short, full))) => (
            trf("Not entered: the plan can't be projected. {published}", &[("published", &short)]),
            trf("Not entered: the plan can't be projected until it is. {published} Type it to use it.", &[("published", &full)]),
        ),
        (Source::NotEntered, None) => (
            tr("Not entered: the plan can't be projected.").to_owned(),
            tr("Not entered: the plan can't be projected until it is. This country has no published figure for it, so type the share you expect.").to_owned(),
        ),
    }
}

/// A comparison's lines as a table in a panel titled `heading` (#347): what each line is, its value in each scenario,
/// and whether the values differ, in words, so a difference is not shown by colour alone (C9). Under the table, in the
/// same panel, `after` draws the screen's lines about it.
fn compare_table(
    ui: &mut Ui,
    heading: &str,
    first: &str,
    comparison: &Comparison,
    lines: &[super::scenarios::CompareLine],
    mut after: impl FnMut(&mut Ui),
) {
    let mut headers = vec![first.to_owned()];
    headers.extend(comparison.columns.iter().cloned());
    headers.push(tr("Across the scenarios").to_owned());
    let rows = lines
        .iter()
        .map(|line| {
            let mut row = vec![line.label.clone()];
            row.extend(line.cells.iter().cloned());
            row.push(if line.differs { tr("differs").to_owned() } else { tr("the same").to_owned() });
            row
        })
        .collect();
    let options = TableOptions { widths: Widths::Fill, ..TableOptions::full_height() };
    let data = TableData { label: heading.to_owned(), headers, rows };
    Panel::at(heading.to_owned(), SUBSECTION_LEVEL).show(ui, |ui| {
        table(ui, &data, &options);
        after(ui);
    });
}
