//! The Scenarios screen's view (docs/07 §11.2 "Scenarios", §11.7 C1, C3, C5, C7, C9): the household's scenarios with
//! rename, clone and delete; the what-if sliders; the comparison of key results and assumptions, side by side, from the
//! shell's `compare` run; and the current scenario's moves between regions. It reads the [`ScenariosModel`] and turns
//! what the user does into [`ScenariosIntent`]s, which it hands to the model once the pass has drawn. It changes nothing
//! itself.

use super::compare::{CompareRun, Landed};
use super::events_view::{Anchors, EditorState, point_field};
use super::fields::{
    Buffers, deletion_question, field_key, form, reading_notices, required_text_field, text_field_at, what_if_notice,
};
use super::scenarios::{
    Comparison, RETIRE_FROM, RETIRE_TO, RETURN_SHIFT, SPENDING_FROM, SPENDING_TO, ScenariosIntent, ScenariosModel,
    points_text,
};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::format::{basis, integer, money, month_text, percent};
use crate::i18n::{tr, tr_text, trf};
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::ShellModel;
use craft::egui::{Id, Ui};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Progress, Shade, Text};
use craft::ui::form::Field;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::access::{Politeness, announce};
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::measure;
use craft::ui::value_drag::Slider;
use retirecraft_money::Style;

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
}

/// How much a comparison shown while a new one runs is dimmed.
const DIMMED: f32 = 0.6;

/// The key prefix of the clone form's field.
const CLONE: &str = "+1";
/// The key prefix of the move form's fields.
const MOVE: &str = "+2";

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
        // A measuring pass makes no focus requests and says nothing, so the focus to give and what to announce wait for
        // a pass that does (#211, #212).
        let measuring = measure::active(&ctx);
        let find = |list: &[(String, Id)], id: Option<&String>| {
            id.and_then(|id| list.iter().find(|(s, _)| s == id)).map(|(_, b)| *b)
        };
        let first_clone = drawn.clone_buttons.first().map(|(_, id)| *id);
        let back = if measuring {
            None
        } else {
            self.focus_back.take().and_then(|back| match back {
                Back::CloneForm => drawn.clone_field,
                Back::Clone => find(&drawn.clone_buttons, self.opener.as_ref()),
                Back::Delete => find(&drawn.delete_buttons, self.opener.as_ref()).or(first_clone),
                Back::Neutral => first_clone,
                Back::MoveForm => drawn.move_field,
                Back::AddMove => drawn.add_move,
                // A move removed: the add button, or while the form is open in its place, the form's first field.
                Back::Moves => drawn.add_move.or(drawn.move_field),
            })
        };
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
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
        if !measuring {
            for text in self.model.take_said() {
                announce(&ctx, &text, Politeness::Polite);
            }
        }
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
            Notice::new(Tone::Warn, warning.clone()).show(ui);
        }
        self.list(ui, out);
        if let Some(removal) = self.model.removal().cloned() {
            match deletion_question(ui, &removal, tr("Delete the scenario")) {
                Some(true) => out.intents.push(ScenariosIntent::ConfirmDelete),
                Some(false) => out.intents.push(ScenariosIntent::CancelDelete),
                None => {}
            }
        }
        self.sliders(ui, what_if, out);
        self.comparison(ui, run, out);
        self.moves(ui, out);
    }

    /// The scenarios: each one's name, which renames it, and its clone and delete buttons; then the clone form.
    fn list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        Text::new(tr("Scenarios of this household")).role(TypeRole::Heading).show(ui);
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
                Text::new(heading).role(TypeRole::BodyStrong).show(ui);
                let label = trf("Name of {scenario}", &[("scenario", name)]);
                let renamed = ui
                    .add_enabled_ui(can_change, |ui| required_text_field(ui, &label, buffers, &field_key(id, 1), name))
                    .inner;
                if let Some(next) = renamed {
                    out.intents.push(ScenariosIntent::Rename { id: id.clone(), name: next });
                }
                Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                    let clone = Button::new(trf("Copy {scenario}…", &[("scenario", name)]))
                        .description(tr("Makes a new scenario with every decision of this one, under a name you give."))
                        .enabled(can_change)
                        .show(ui);
                    out.clone_buttons.push((id.clone(), clone.response.id));
                    if clone.clicks > 0 {
                        out.intents.push(ScenariosIntent::OpenClone(id.clone()));
                    }
                    let delete = Button::new(trf("Delete {scenario}…", &[("scenario", name)]))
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
            let (intents, first) = form(ui, &heading, |ui| {
                let mut intents = Vec::new();
                let (name, first) =
                    text_field_at(ui, tr("New scenario's name"), buffers, &field_key(CLONE, 1), &draft.name);
                if let Some(name) = name {
                    intents.push(ScenariosIntent::EditClone(name));
                }
                Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                    if Button::new(tr("Make the copy")).show(ui).clicks > 0 {
                        intents.push(ScenariosIntent::Clone);
                    }
                    if Button::new(tr("Cancel")).show(ui).clicks > 0 {
                        intents.push(ScenariosIntent::CloseClone);
                    }
                });
                (intents, first)
            });
            out.intents.extend(intents);
            out.clone_field = first;
        }
    }

    /// The what-if sliders: each person's retirement age, the spending and the return.
    fn sliders(&mut self, ui: &mut Ui, what_if: bool, out: &mut Drawn) {
        let Some(sliders) = self.model.sliders() else { return };
        Text::new(tr("Try a change")).role(TypeRole::Heading).show(ui);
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
            if let Some(age) = shown.inner.and_then(|s| s.events.committed().copied()) {
                let age = u8::try_from(age.round().clamp(0.0, 120.0) as i64).unwrap_or(RETIRE_FROM);
                out.intents.push(ScenariosIntent::RetirementAge { person: person.person.clone(), age });
            }
        }
        let currency = self.model.currency().to_owned();
        let mut share = sliders.spending.clamp(SPENDING_FROM, SPENDING_TO);
        let spending_text = trf(
            "{share} of the saved spending: {amount} a year in plan-start money",
            &[
                ("share", &percent(sliders.spending)),
                ("amount", &money(&currency, sliders.saved_spending * sliders.spending, Style::NoMinor)),
            ],
        );
        let shown = Field::new(tr("Spending level")).show(ui, |ui, _| {
            Slider::new(Bind::bound(&mut share), SPENDING_FROM..=SPENDING_TO)
                .step(0.05)
                .value_text(spending_text.clone())
                .show(ui)
        });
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
        if let Some(shift) = shown.inner.and_then(|s| s.events.committed().copied()) {
            out.intents.push(ScenariosIntent::Return(shift));
        }
        Text::new(trf("{spending}. {returns}.", &[("spending", &spending_text), ("returns", &return_text)])).show(ui);
    }

    /// The comparison: the run's state, the key results and the assumptions side by side, and what the differences are.
    fn comparison(&mut self, ui: &mut Ui, run: Option<&CompareRun>, out: &mut Drawn) {
        Text::new(tr("Scenarios side by side")).role(TypeRole::Heading).show(ui);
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
            if run.landed().is_some() {
                Text::new(tr(
                    "Updating: both tables below, dimmed, are from the last run, until the new run finishes.",
                ))
                .shade(Shade::Muted)
                .show(ui);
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
        // While a new run goes, the last comparison stays shown, dimmed, under the line that says it is updating (C3).
        let updating = run.running();
        ui.scope(|ui| {
            if updating {
                ui.multiply_opacity(DIMMED);
            }
            self.landed_comparison(ui, landed);
        });
    }

    /// A comparison that landed: its key results and the scenarios' assumptions and decisions, both as the run read the
    /// household, so the two tables are of the same moment.
    fn landed_comparison(&self, ui: &mut Ui, landed: &Landed) {
        let comparison = self.model.comparison(landed);
        let first = comparison.columns.first().cloned().unwrap_or_default();
        Text::new(trf(
            "Each scenario is set beside {first}, the current scenario. A difference says how much more or less it is; it does not say which to choose.",
            &[("first", &first)],
        ))
        .shade(Shade::Muted)
        .show(ui);
        let heading = trf("Key results, {basis}", &[("basis", basis(comparison.real))]);
        compare_table(ui, &heading, tr("Result"), &comparison, &comparison.results);
        if !comparison.paths {
            Text::new(tr("Shares of simulated paths are not shown: tick Run simulated paths too to add them."))
                .shade(Shade::Muted)
                .show(ui);
        }
        compare_table(
            ui,
            tr("Assumptions and decisions"),
            tr("Assumption or decision"),
            &comparison,
            &comparison.assumptions,
        );
        let differing: Vec<&str> =
            comparison.assumptions.iter().filter(|l| l.differs).map(|l| l.label.as_str()).collect();
        Text::new(if differing.is_empty() {
            tr("The scenarios make the same assumptions and decisions in every line above.").to_owned()
        } else {
            trf("Lines that differ between the scenarios: {lines}.", &[("lines", &differing.join("; "))])
        })
        .show(ui);
        for warning in &comparison.warnings {
            Text::new(warning.clone()).shade(Shade::Muted).show(ui);
        }
        figures_and_disclaimer(ui, &landed.result.figures, &landed.result.disclaimer);
    }

    /// The current scenario's moves between regions, as a dated list, with the form for a new one.
    fn moves(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some(scenario) = self.model.current().map(|s| s.name.clone()) else { return };
        Text::new(trf("Moves between regions in {scenario}", &[("scenario", &scenario)]))
            .role(TypeRole::Heading)
            .show(ui);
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
                let remove = Button::new(trf(
                    "Remove the move to {region} ({when})",
                    &[("region", &row.region), ("when", &when)],
                ))
                .description(tr("Removes the move from this scenario. Undo puts it back."))
                .show(ui);
                if remove.clicks > 0 {
                    out.intents.push(ScenariosIntent::RemoveMove(row.index));
                }
            });
        }
        for warning in self.model.moves_warnings() {
            Notice::new(Tone::Warn, warning.clone()).show(ui);
        }
        Text::new(tr(
            "Regions are named by the pack's codes: the list of a pack's regions is not available on this screen yet.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        let Some(draft) = self.model.new_move().cloned() else {
            let add = Button::new(tr("Add a move"))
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
        let region_help = match self.model.region() {
            Some(code) => {
                trf("The pack's code for the region. This household's own region is {code}.", &[("code", code)])
            }
            None => tr("The pack's code for the region.").to_owned(),
        };
        let heading = trf("New move in {scenario}", &[("scenario", &scenario)]);
        let state = &mut self.state;
        let (intents, first) = form(ui, &heading, |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (region, first) =
                text_field_at(ui, tr("Region code"), &mut state.buffers, &field_key(MOVE, 1), &draft.region);
            if let Some(region) = region {
                next.region = region;
            }
            Text::new(region_help.clone()).shade(Shade::Muted).show(ui);
            if let Some(point) =
                point_field(ui, tr("Moves at"), &field_key(MOVE, 2), draft.from.as_ref(), &anchors, state)
            {
                next.from = Some(point);
            }
            if next != draft {
                intents.push(ScenariosIntent::EditMove(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if Button::new(tr("Add the move")).show(ui).clicks > 0 {
                    intents.push(ScenariosIntent::AddMove);
                }
                if Button::new(tr("Cancel adding the move")).show(ui).clicks > 0 {
                    intents.push(ScenariosIntent::CloseMove);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.move_field = first;
    }
}

/// A comparison's lines as a table: what each line is, its value in each scenario, and whether the values differ, in
/// words, so a difference is not shown by colour alone (C9).
fn compare_table(
    ui: &mut Ui,
    heading: &str,
    first: &str,
    comparison: &Comparison,
    lines: &[super::scenarios::CompareLine],
) {
    Text::new(heading.to_owned()).role(TypeRole::Heading).show(ui);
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
    table(ui, &TableData { label: heading.to_owned(), headers, rows }, &options);
}
