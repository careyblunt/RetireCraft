//! The Withdrawals screen's view (docs/07 §11.2 "Withdrawals", §11.7 C1, C7, C9): the current scenario's drawdown
//! policy, phase by phase, with each phase's order of accounts and floors; its conversions, when the plan allows any;
//! and, from the shell's Cash flow run, which accounts are drawn each year and what was converted. It reads the
//! [`WithdrawalsModel`] and the run, and turns what the user does into [`WithdrawalsIntent`]s, which it hands to the
//! model once the pass has drawn. It changes nothing itself.

use super::cash_flow::CashFlowRun;
use super::cash_flow_view::run_status;
use super::common::{Names, boundary_words, new_id};
use super::data::{
    Boundary, ConversionData, ConversionRuleData, DrawdownData, PhaseData, PhaseRuleData, PhaseStartData,
    StackEntryData, StackSourceData, TargetScopeData,
};
use super::event_fields::{Anchors, EditorState, point_field};
use super::fields::{
    Buffers, ChartKind, ChartNotes, ChartParts, Number, NumberInput, Questions, SeriesChart, choice, choice_at,
    field_key, form, number_field, questions_fold, reading_notices, required_text_field, series_chart_with,
    text_field_at,
};
use super::needs::{self, AddForm, Need};
use super::withdrawals::{ConversionDraft, DrawnModel, PhaseDraft, WithdrawalsIntent, WithdrawalsModel};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::flat;
use crate::format::{basis, money};
use crate::i18n::{tr, trf};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::shell::{Intent, ShellModel, View};
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;

/// The key the chart's readout is kept under.
const CHART: &str = "withdrawals";
/// The key prefix of the phase form's fields.
const PHASE: &str = "+1";
/// The key prefix of the conversion form's fields.
const CONVERSION: &str = "+2";

/// The Withdrawals screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct WithdrawalsScreen {
    /// The view model.
    pub model: WithdrawalsModel,
    state: EditorState,
    /// The chart's readout, kept apart from the editor's fields, which are cleared on each change.
    chart: Buffers,
    /// Where the focus goes once the next pass has drawn.
    focus_back: Option<Back>,
}

/// The control the focus goes to when a form opens or closes, or an item is removed (C9).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Back {
    /// The first field of the phase form, just opened.
    PhaseForm,
    /// The add-a-phase button.
    AddPhase,
    /// The first field of the conversion form, just opened.
    ConversionForm,
    /// The add-a-conversion button.
    AddConversion,
    /// The policy's choice, once a phase is gone.
    Policy,
    /// The choice that adds to the order of the phase with this id, once an entry of its order is gone.
    Stack(String),
    /// Once a conversion is gone: the add-a-conversion button, else the conversion form's first field, else the first
    /// conversion's remove button, else the policy's choice.
    Conversions,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
struct Drawn {
    intents: Vec<WithdrawalsIntent>,
    /// What a removal button asked for, besides its intent: where the focus goes.
    removed: Option<Back>,
    run_again: bool,
    policy: Option<Id>,
    phase_field: Option<Id>,
    add_phase: Option<Id>,
    conversion_field: Option<Id>,
    add_conversion: Option<Id>,
    /// Each phase's choice that adds to its order, by the phase's id.
    stack_adds: Vec<(String, Id)>,
    /// Each conversion's remove button, in order.
    conversion_removes: Vec<Id>,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

impl WithdrawalsScreen {
    /// Shows the Withdrawals screen over the shell's household and its Cash flow run, and carries out what the user asked
    /// in it. What the user asked the shell for: another run.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<Intent> {
        self.model.refresh(shell);
        self.state.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let current = shell.cash_flow_current();
        // A plan with nothing to project has no withdrawals to show: it says what it still needs instead (#392).
        let needs = shell.needs();
        let mut shown = {
            let run = if needs::blocks(&needs) { None } else { shell.cash_flow() };
            if run.as_ref().is_some_and(|r| r.running()) {
                ctx.request_repaint_after(PROGRESS_REPAINT);
            }
            let run = run.map(|r| &*r);
            Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
                let mut out = Drawn::default();
                self.page(ui, run, current, &needs, &mut out);
                out
            })
        };
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A measuring run leaves the focus to give and what to announce for the real run, which makes them (#211, #212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::PhaseForm => drawn.phase_field,
            Back::AddPhase => drawn.add_phase.or(drawn.policy),
            Back::ConversionForm => drawn.conversion_field,
            Back::AddConversion => drawn.add_conversion.or(drawn.conversion_field),
            Back::Policy => drawn.policy,
            Back::Stack(phase) => {
                drawn.stack_adds.iter().find(|(p, _)| *p == phase).map(|(_, id)| *id).or(drawn.policy)
            }
            Back::Conversions => drawn
                .add_conversion
                .or(drawn.conversion_field)
                .or(drawn.conversion_removes.first().copied())
                .or(drawn.policy),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let removed = drawn.removed;
        for intent in drawn.intents {
            let wanted = match &intent {
                WithdrawalsIntent::OpenPhase => Some(Back::PhaseForm),
                WithdrawalsIntent::ClosePhase | WithdrawalsIntent::AddPhase => Some(Back::AddPhase),
                WithdrawalsIntent::OpenConversion => Some(Back::ConversionForm),
                WithdrawalsIntent::CloseConversion | WithdrawalsIntent::AddConversion => Some(Back::AddConversion),
                WithdrawalsIntent::SetDrawdown(_) | WithdrawalsIntent::SetConversions(_) => removed.clone(),
                _ => None,
            };
            self.model.apply(shell, intent);
            let (phase_open, conversion_open) =
                (self.model.new_phase().is_some(), self.model.new_conversion().is_some());
            // A form whose add was refused stays open, and the focus stays in it.
            let focus = wanted.filter(|back| match back {
                Back::PhaseForm => phase_open,
                Back::AddPhase => !phase_open,
                Back::ConversionForm => conversion_open,
                Back::AddConversion => !conversion_open,
                Back::Policy | Back::Stack(_) | Back::Conversions => true,
            });
            if focus.is_some() {
                self.focus_back = focus;
            }
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
        if let Some(form) = drawn.go {
            shell.ask_form(form);
            return None;
        }
        drawn.run_again.then_some(Intent::RerunCashFlow)
    }

    /// The page. `current`: whether the run's result is of the household as it is now; `needs`: what the plan still
    /// needs, said in place of the run's result.
    fn page(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, current: bool, needs: &[Need], out: &mut Drawn) {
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
        if let Some(error) = self.model.lists_error() {
            Notice::new(Tone::Warn, error.to_owned()).show(ui);
        }
        let Some(scenario) = self.model.current().cloned() else {
            Text::new(tr("The household has no scenario, so there is no drawdown policy to show.")).show(ui);
            return;
        };
        let drawn = run.and_then(|run| run.landed().map(|landed| DrawnModel::of(landed, run)));
        self.policy(ui, (&scenario.id, &scenario.name), &scenario.drawdown, out);
        // The run names a conversion it sets aside by its place in the list it read, so that is matched against the
        // list shown only when the run is of the household as it is now (R15).
        let numbered = drawn.as_ref().filter(|_| current);
        self.conversions(ui, (&scenario.id, &scenario.name), &scenario.conversions, numbered, out);
        if needs::blocks(needs) {
            outline::heading(ui, tr("What the plan draws"));
            out.go = needs::show(ui, needs, View::Withdrawals);
        } else if let Some(run) = run {
            outline::heading(ui, tr("What the plan draws"));
            if !needs.is_empty() {
                out.go = needs::show(ui, needs, View::Withdrawals);
            }
            out.run_again = run_status(ui, run);
            if run.failure().is_some() && run.landed().is_some() {
                Text::new(tr(
                    "The withdrawals below are from an earlier run, so they may not show the latest changes.",
                ))
                .show(ui);
            }
            if let Some(drawn) = &drawn {
                self.drawn(ui, drawn);
            }
            if let Some(landed) = run.landed() {
                figures_and_disclaimer(ui, &landed.output.figures, &landed.output.disclaimer);
            }
        }
    }

    /// The drawdown policy: proportional, or phased with each phase's start, rule and order of accounts.
    fn policy(&mut self, ui: &mut Ui, (scenario_id, scenario): (&str, &str), policy: &DrawdownData, out: &mut Drawn) {
        outline::heading(ui, trf("How accounts are drawn in {scenario}", &[("scenario", scenario)]));
        let phased = matches!(policy, DrawdownData::Phased(_));
        let entries = vec![
            Entry::new(false, tr("In proportion to each account's balance")),
            Entry::new(true, tr("In phases, each with its own order of accounts")),
        ];
        let (picked, id) = choice_at(ui, tr("Drawdown policy"), phased, &entries);
        out.policy = id;
        if let Some(picked) = picked
            && picked != phased
        {
            let next = if picked {
                // A phased policy needs a phase from the plan's start: it starts with one that has no order yet.
                DrawdownData::Phased(vec![PhaseData {
                    // An id of its own, the same in every language: none is taken in a list of none.
                    id: new_id("", &[]),
                    name: tr("From the start of the plan").to_owned(),
                    start: PhaseStartData::Boundary(Boundary::PlanStart),
                    rule: PhaseRuleData::Stack,
                    stack: Vec::new(),
                }])
            } else {
                DrawdownData::Proportional
            };
            out.intents.push(WithdrawalsIntent::SetDrawdown(next));
        }
        let DrawdownData::Phased(phases) = policy else {
            Text::new(tr(
                "Each year's withdrawals are taken from every account the household can draw, in proportion to its balance.",
            ))
            .shade(Shade::Muted)
            .show(ui);
            return;
        };
        Text::new(tr(
            "Each phase runs from its start until the next phase starts. Within a phase, accounts are drawn in the order listed, each down to its floor, before the next.",
        ))
        .shade(Shade::Muted)
        .show(ui);
        // The phases are advanced (#429 row 73, #432): folded away under the policy's choice. A phased policy needs its
        // phases, so the fold starts open.
        self.folded(ui, (&format!("1/#{scenario_id}"), tr("Advanced: phases")), true, |screen, ui| {
            let names = screen.model.names();
            for (i, phase) in phases.iter().enumerate() {
                ui.push_id((1u8, &phase.id), |ui| screen.phase(ui, phases, i, &names, out));
            }
            screen.phase_form(ui, phases.is_empty(), out);
        });
    }

    /// A fold titled `title` and keyed under `key` around what `draw` draws (#432), open to begin with when it holds
    /// `valued`. The screen's fields keep what is typed in the fold's buffers while it draws.
    fn folded(&mut self, ui: &mut Ui, (key, title): (&str, &str), valued: bool, draw: impl FnOnce(&mut Self, &mut Ui)) {
        let mut buffers = std::mem::take(&mut self.state.buffers);
        let mut draw = Some(draw);
        let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
            std::mem::swap(buffers, &mut self.state.buffers);
            if let Some(draw) = draw.take() {
                draw(self, ui);
            }
            std::mem::swap(buffers, &mut self.state.buffers);
            None
        };
        let questions = Questions { valued, alerts: Vec::new(), body: &mut body };
        questions_fold(ui, key, title, questions, &mut buffers);
        self.state.buffers = buffers;
    }

    /// One phase: its name, its start, its rule and its order of accounts, with the controls that change them.
    fn phase(&mut self, ui: &mut Ui, phases: &[PhaseData], i: usize, names: &Names, out: &mut Drawn) {
        let Some(phase) = phases.get(i) else { return };
        let n = (i + 1).to_string();
        let with = |edit: &dyn Fn(&mut PhaseData)| {
            let mut next = phases.to_vec();
            if let Some(p) = next.get_mut(i) {
                edit(p);
            }
            WithdrawalsIntent::SetDrawdown(DrawdownData::Phased(next))
        };
        outline::subheading(ui, trf("Phase {n}: {name}", &[("n", &n), ("name", &phase.name)]));
        let key = |k: u8| field_key(&format!("1/{}", phase.id), k);
        let label = trf("Name of phase {n}", &[("n", &n)]);
        if let Some(name) = required_text_field(ui, &label, &mut self.state.buffers, &key(1), &phase.name) {
            out.intents.push(with(&|p| p.name = name.clone()));
        }
        match &phase.start {
            PhaseStartData::Boundary(Boundary::PlanStart) if i == 0 => {
                Text::new(tr("Starts at the start of the plan, as the first phase must.")).show(ui);
            }
            PhaseStartData::Boundary(start) => {
                let anchors = self.anchors();
                let label = trf("Phase {n} starts at", &[("n", &n)]);
                if let Some(point) = point_field(ui, &label, &key(2), Some(start), &anchors, &mut self.state) {
                    out.intents.push(with(&|p| p.start = PhaseStartData::Boundary(point.clone())));
                }
                Text::new(trf("Starts at {point}.", &[("point", &boundary_words(start, names))])).show(ui);
            }
            PhaseStartData::AccessOpens(kind) => {
                Text::new(trf(
                    "Starts when money in {kind} can first be taken out without a penalty.",
                    &[("kind", &self.model.kind_name(kind))],
                ))
                .show(ui);
            }
        }
        self.rule(ui, phase, &n, &|rule| with(&|p| p.rule = rule.clone()), out);
        self.stack(ui, phase, &n, &|stack| with(&|p| p.stack = stack.clone()), out);
        if i > 0 {
            let remove =
                flat::icon_button(trf("Remove phase {n} ({name})", &[("n", &n), ("name", &phase.name)]), flat::REMOVE)
                    .description(tr("Removes the phase: the phase before it runs on in its place. Undo puts it back."))
                    .show(ui);
            if remove.clicks > 0 {
                let mut next = phases.to_vec();
                next.remove(i);
                out.intents.push(WithdrawalsIntent::SetDrawdown(DrawdownData::Phased(next)));
                out.removed = Some(Back::Policy);
            }
        }
    }

    /// What a phase draws for: the order alone, or up to one of the plan's targets.
    fn rule(
        &mut self,
        ui: &mut Ui,
        phase: &PhaseData,
        n: &str,
        with: &dyn Fn(&PhaseRuleData) -> WithdrawalsIntent,
        out: &mut Drawn,
    ) {
        let current = match &phase.rule {
            PhaseRuleData::Stack => None,
            PhaseRuleData::FillTarget { target, .. } => Some(target.clone()),
        };
        let mut entries = vec![Entry::new(None, tr("What spending needs, in the order below").to_owned())];
        entries.extend(self.model.targets().iter().map(|t| {
            Entry::new(Some(t.id.clone()), trf("Up to {target}", &[("target", &self.model.target_name(&t.id))]))
        }));
        if let Some(target) = &current
            && !self.model.targets().iter().any(|t| t.id == *target)
        {
            entries.push(Entry::new(Some(target.clone()), self.model.target_name(target)));
        }
        let label = trf("Phase {n} draws", &[("n", n)]);
        if let Some(picked) = choice(ui, &label, current.clone(), &entries)
            && picked != current
        {
            let rule = match picked {
                None => PhaseRuleData::Stack,
                Some(target) => {
                    let person = self.person_scoped(&target).then(|| self.first_person()).flatten();
                    PhaseRuleData::FillTarget { target, person }
                }
            };
            out.intents.push(with(&rule));
        }
        if let PhaseRuleData::FillTarget { target, person } = &phase.rule
            && self.person_scoped(target)
        {
            let people: Vec<Entry<Option<String>>> = self
                .model
                .reading()
                .map(|r| r.household.people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect())
                .unwrap_or_default();
            let label = trf("Phase {n}: whose target", &[("n", n)]);
            if let Some(picked) = choice(ui, &label, person.clone(), &people)
                && picked != *person
            {
                out.intents.push(with(&PhaseRuleData::FillTarget { target: target.clone(), person: picked }));
            }
        }
    }

    /// Whether the target is one person's: one that needs whose it is.
    fn person_scoped(&self, target: &str) -> bool {
        self.model.targets().iter().any(|t| t.id == target && t.scope == TargetScopeData::Person)
    }

    /// The household's first person, whose a person's target is until another is chosen.
    fn first_person(&self) -> Option<String> {
        self.model.reading().and_then(|r| r.household.people.first()).map(|p| p.id.clone())
    }

    /// A phase's order of accounts: each entry with its floor, and the controls to move it up, take it out, and add one.
    fn stack(
        &mut self,
        ui: &mut Ui,
        phase: &PhaseData,
        n: &str,
        with: &dyn Fn(&Vec<StackEntryData>) -> WithdrawalsIntent,
        out: &mut Drawn,
    ) {
        let currency = self.model.currency().to_owned();
        if phase.stack.is_empty() {
            Text::new(tr(
                "No order is set, so the phase draws every account in proportion to its balance until one is added.",
            ))
            .show(ui);
        }
        for (j, entry) in phase.stack.iter().enumerate() {
            let source = self.source_name(&entry.source);
            let place = (j + 1).to_string();
            ui.push_id((3u8, j), |ui| {
                Text::new(trf("{place}. {source}", &[("place", &place), ("source", &source)])).show(ui);
                let label = trf("Phase {n}, {source}: keep at least", &[("n", n), ("source", &source)]);
                let key = field_key(&format!("1/{}/{}", phase.id, j), 1);
                let input = NumberInput::new(&label, &key, Some(entry.floor), Number::Money(&currency))
                    .range(Some(0.0), None)
                    .required();
                if let Some(Some(floor)) = number_field(ui, &mut self.state.buffers, input) {
                    let mut next = phase.stack.clone();
                    if let Some(e) = next.get_mut(j) {
                        e.floor = floor;
                    }
                    out.intents.push(with(&next));
                }
                Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                    if j > 0 {
                        let up = flat::icon_button(
                            trf("Draw {source} sooner in phase {n}", &[("source", &source), ("n", n)]),
                            flat::EARLIER,
                        )
                        .description(tr("Moves it one place up the order."))
                        .show(ui);
                        if up.clicks > 0 {
                            let mut next = phase.stack.clone();
                            next.swap(j - 1, j);
                            out.intents.push(with(&next));
                        }
                    }
                    let remove = flat::icon_button(
                        trf("Take {source} out of phase {n}", &[("source", &source), ("n", n)]),
                        flat::REMOVE,
                    )
                    .description(tr("Takes it out of the phase's order. Undo puts it back."))
                    .show(ui);
                    if remove.clicks > 0 {
                        let mut next = phase.stack.clone();
                        next.remove(j);
                        out.intents.push(with(&next));
                        // The choice that adds to this phase's order is drawn below its entries, so the focus stays
                        // in the phase.
                        out.removed = Some(Back::Stack(phase.id.clone()));
                    }
                });
            });
        }
        let mut sources: Vec<Entry<Option<StackSourceData>>> =
            vec![Entry::new(None, tr("Choose an account or a kind").to_owned())];
        if let Some(reading) = self.model.reading() {
            sources.extend(reading.household.accounts.iter().map(|a| {
                let source = StackSourceData::Account(a.id.clone());
                Entry::new(Some(source), a.name.clone())
            }));
        }
        let mut kinds: Vec<String> = self
            .model
            .reading()
            .map(|r| r.household.accounts.iter().map(|a| a.kind.clone()).collect())
            .unwrap_or_default();
        kinds.sort();
        kinds.dedup();
        sources.extend(kinds.into_iter().map(|kind| {
            let name = trf("Every {kind} account", &[("kind", &self.model.kind_name(&kind))]);
            Entry::new(Some(StackSourceData::Kind(kind)), name)
        }));
        sources.retain(|e| !matches!(e.value(), Some(Some(s)) if phase.stack.iter().any(|x| x.source == *s)));
        if sources.len() > 1 {
            let label = trf("Phase {n}: add to the order", &[("n", n)]);
            let (picked, id) = choice_at(ui, &label, None, &sources);
            if let Some(id) = id {
                out.stack_adds.push((phase.id.clone(), id));
            }
            if let Some(Some(source)) = picked {
                let mut next = phase.stack.clone();
                next.push(StackEntryData { source, floor: 0.0 });
                out.intents.push(with(&next));
            }
        }
    }

    /// An entry of an order in words.
    fn source_name(&self, source: &StackSourceData) -> String {
        match source {
            StackSourceData::Account(id) => self.model.account_name(id),
            StackSourceData::Kind(kind) => trf("every {kind} account", &[("kind", &self.model.kind_name(kind))]),
        }
    }

    /// The points a phase may start at.
    fn anchors(&self) -> Anchors {
        self.model.reading().map(|r| Anchors::of_household(&r.household, self.model.milestones())).unwrap_or_default()
    }

    /// The add-a-phase button, or the form for a new phase.
    fn phase_form(&mut self, ui: &mut Ui, first: bool, out: &mut Drawn) {
        let Some(draft) = self.model.new_phase().cloned() else {
            let add = flat::icon_button(tr("Add a phase"), flat::ADD)
                .description(tr("Adds a phase, from a point in the plan, with an order of accounts of its own."))
                .show(ui);
            out.add_phase = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(WithdrawalsIntent::OpenPhase);
            }
            return;
        };
        let anchors = self.anchors();
        let state = &mut self.state;
        let (intents, field) = form(ui, 3, tr("New phase"), |ui| {
            let mut intents = Vec::new();
            let mut next: PhaseDraft = draft.clone();
            let (name, field) =
                text_field_at(ui, tr("Phase name"), &mut state.buffers, &field_key(PHASE, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if first {
                Text::new(tr("Starts at the start of the plan, as the first phase must.")).show(ui);
            } else {
                let current = match &draft.start {
                    Some(PhaseStartData::Boundary(b)) => Some(b),
                    _ => None,
                };
                if let Some(point) =
                    point_field(ui, tr("Phase starts at"), &field_key(PHASE, 2), current, &anchors, state)
                {
                    next.start = Some(PhaseStartData::Boundary(point));
                }
            }
            if next != draft {
                intents.push(WithdrawalsIntent::EditPhase(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the phase"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(WithdrawalsIntent::AddPhase);
                }
                if flat::icon_button(tr("Cancel adding the phase"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(WithdrawalsIntent::ClosePhase);
                }
            });
            (intents, field)
        });
        out.intents.extend(intents);
        out.phase_field = field;
    }

    /// The conversions, when the plan allows any: each with what the projection made of it, and the form for a new one.
    fn conversions(
        &mut self,
        ui: &mut Ui,
        (scenario_id, scenario): (&str, &str),
        list: &[ConversionData],
        drawn: Option<&DrawnModel>,
        out: &mut Drawn,
    ) {
        if self.model.pairs().is_empty() {
            // §11.2: the editor is shown only when the plan allows a conversion. A conversion kept from elsewhere is
            // still said, since the projection sets it aside.
            if list.is_empty() {
                return;
            }
        }
        outline::heading(ui, trf("Conversions in {scenario}", &[("scenario", scenario)]));
        let pairs: Vec<String> = self
            .model
            .pairs()
            .iter()
            .map(|p| {
                trf(
                    "{label}: from {from} to {to}",
                    &[
                        ("label", &crate::i18n::tr_text(&p.label_key)),
                        ("from", &self.model.kind_name(&p.from)),
                        ("to", &self.model.kind_name(&p.to)),
                    ],
                )
            })
            .collect();
        if pairs.is_empty() {
            Text::new(tr("The rules of this plan allow no conversions, so the ones below are set aside.")).show(ui);
        } else {
            Text::new(trf("The rules of this plan allow: {pairs}.", &[("pairs", &pairs.join("; "))]))
                .shade(Shade::Muted)
                .show(ui);
        }
        if list.is_empty() {
            Text::new(tr("No conversions: no money is moved between accounts.")).show(ui);
        }
        // The conversions are advanced (#429 row 74, #432): folded away, open when there is one.
        self.folded(ui, (&format!("2/#{scenario_id}"), tr("Advanced: conversions")), !list.is_empty(), |screen, ui| {
            let names = screen.model.names();
            let currency = screen.model.currency().to_owned();
            for (i, conversion) in list.iter().enumerate() {
                let n = (i + 1).to_string();
                let (from, to) = (screen.model.account_name(&conversion.from), screen.model.account_name(&conversion.to));
                ui.push_id((2u8, i), |ui| {
                    let rule = screen.conversion_rule(&conversion.rule, &currency);
                    Text::new(trf(
                        "{n}. From {from} to {to}: {rule}, from {start} to {end}.",
                        &[
                            ("n", &n),
                            ("from", &from),
                            ("to", &to),
                            ("rule", &rule),
                            ("start", &boundary_words(&conversion.start, &names)),
                            ("end", &boundary_words(&conversion.end, &names)),
                        ],
                    ))
                    .show(ui);
                    if let Some(codes) = drawn.and_then(|d| d.set_aside.get(&(i + 1))) {
                        let sentence = trf(
                            "The projection set conversion {n} aside in some or all years: what it would have moved is not in the amounts below.",
                            &[("n", &n)],
                        );
                        crate::sentences::notice(&set_aside_said(sentence, codes)).show(ui);
                    }
                    if let ConversionRuleData::Fixed { amount, growth } = &conversion.rule {
                        let label = trf("Conversion {n}: amount each year", &[("n", &n)]);
                        let key = field_key(&format!("2/{i}"), 1);
                        let input = NumberInput::new(&label, &key, Some(*amount), Number::Money(&currency))
                            .range(Some(0.0), None)
                            .required();
                        if let Some(Some(amount)) = number_field(ui, &mut screen.state.buffers, input) {
                            let mut next = list.to_vec();
                            if let Some(c) = next.get_mut(i) {
                                c.rule = ConversionRuleData::Fixed { amount, growth: growth.clone() };
                            }
                            out.intents.push(WithdrawalsIntent::SetConversions(next));
                        }
                    }
                    let remove = flat::icon_button(trf(
                        "Remove conversion {n} ({from} to {to})",
                        &[("n", &n), ("from", &from), ("to", &to)],
                    ), flat::REMOVE)
                    .description(tr("Removes the conversion from this scenario. Undo puts it back."))
                    .show(ui);
                    out.conversion_removes.push(remove.response.id);
                    if remove.clicks > 0 {
                        let mut next = list.to_vec();
                        next.remove(i);
                        out.intents.push(WithdrawalsIntent::SetConversions(next));
                        out.removed = Some(Back::Conversions);
                    }
                });
            }
            if let Some(codes) = drawn.and_then(|d| d.set_aside.get(&0)) {
                let sentence =
                    tr("The projection set a conversion aside: what it would have moved is not in the amounts below.");
                crate::sentences::notice(&set_aside_said(sentence.to_owned(), codes)).show(ui);
            }
            if !screen.model.pairs().is_empty() {
                screen.conversion_form(ui, out);
            }
        });
    }

    /// A conversion's rule in words.
    fn conversion_rule(&self, rule: &ConversionRuleData, currency: &str) -> String {
        match rule {
            ConversionRuleData::Fixed { amount, .. } => {
                trf("{amount} a year in plan-start money", &[("amount", &money(currency, *amount, Style::NoMinor))])
            }
            ConversionRuleData::Spread { total, years } => trf(
                "{total} spread over {years} years",
                &[("total", &money(currency, *total, Style::NoMinor)), ("years", &years.to_string())],
            ),
            ConversionRuleData::FillTarget { target, .. } => {
                trf("enough each year to fill {target}", &[("target", &self.model.target_name(target))])
            }
        }
    }

    /// The add-a-conversion button, or the form for a new conversion.
    fn conversion_form(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some(draft) = self.model.new_conversion().cloned() else {
            let add = flat::icon_button(tr("Add a conversion"), flat::ADD)
                .description(tr("Adds a yearly move of money from one account to another, as the plan's rules allow."))
                .show(ui);
            out.add_conversion = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(WithdrawalsIntent::OpenConversion);
            }
            return;
        };
        let currency = self.model.currency().to_owned();
        let optional = |none: &str, list: Vec<(String, String)>| {
            let mut entries = vec![Entry::new(None, none.to_owned())];
            entries.extend(list.into_iter().map(|(id, name)| Entry::new(Some(id), name)));
            entries
        };
        let sources = optional(tr("Choose an account"), self.model.conversion_sources());
        let targets = optional(
            tr("Choose an account"),
            draft.from.as_deref().map(|f| self.model.conversion_targets(f)).unwrap_or_default(),
        );
        let state = &mut self.state;
        let (intents, field) = form(ui, 3, tr("New conversion"), |ui| {
            let mut intents = Vec::new();
            let mut next: ConversionDraft = draft.clone();
            let (from, field) = choice_at(ui, tr("Convert from"), draft.from.clone(), &sources);
            if let Some(from) = from
                && from != draft.from
            {
                next.from = from;
                next.to = None;
            }
            if let Some(to) = choice(ui, tr("Convert into"), next.to.clone(), &targets) {
                next.to = to;
            }
            let key = field_key(CONVERSION, 3);
            let input =
                NumberInput::new(tr("Amount converted each year"), &key, draft.amount, Number::Money(&currency))
                    .range(Some(0.0), None)
                    .required();
            if let Some(Some(amount)) = number_field(ui, &mut state.buffers, input) {
                next.amount = Some(amount);
            }
            Text::new(tr(
                "The amount is in plan-start money and grows with inflation. The conversion runs from the start of the plan to its end.",
            ))
            .shade(Shade::Muted)
            .show(ui);
            if next != draft {
                intents.push(WithdrawalsIntent::EditConversion(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if flat::icon_button(tr("Add the conversion"), flat::CONFIRM).show(ui).clicks > 0 {
                    intents.push(WithdrawalsIntent::AddConversion);
                }
                if flat::icon_button(tr("Cancel adding the conversion"), flat::CLOSE).show(ui).clicks > 0 {
                    intents.push(WithdrawalsIntent::CloseConversion);
                }
            });
            (intents, field)
        });
        out.intents.extend(intents);
        out.conversion_field = field;
    }

    /// Which accounts the run draws each year, as stacked bars or a table, with the plan's totals and what was converted.
    fn drawn(&mut self, ui: &mut Ui, drawn: &DrawnModel) {
        let labels: Vec<String> = drawn.years.iter().map(|y| y.label.clone()).collect();
        let series: Vec<(String, Vec<f64>)> = drawn
            .accounts
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (name.clone(), drawn.years.iter().map(|y| y.by_account.get(i).copied().unwrap_or(0.0)).collect())
            })
            .collect();
        let heading = trf("Withdrawals by account and tax year, {basis}", &[("basis", basis(drawn.real))]);
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: &drawn.currency,
            shares: false,
            point: tr("Year on the withdrawals chart"),
            parts: ChartParts::default(),
        };
        let amount = |v: f64| money(&drawn.currency, v, Style::NoMinor);
        let taken = if drawn.accounts.is_empty() {
            tr("Nothing is taken out of any account on this path.").to_owned()
        } else {
            let totals: Vec<String> = drawn
                .accounts
                .iter()
                .zip(drawn.account_totals())
                .map(|(name, total)| trf("{account}: {amount}", &[("account", name), ("amount", &amount(total))]))
                .collect();
            trf("Taken out over the plan: {totals}.", &[("totals", &totals.join("; "))])
        };
        // What the chart adds up to over the plan is the chart's own: in its panel.
        series_chart_with(ui, CHART, &chart, &mut self.chart, ChartNotes::Shown, |ui, _| {
            Text::new(taken.clone()).show(ui);
        });
        let converted = drawn.converted_total();
        if converted != 0.0
            || !drawn.set_aside.is_empty()
            || self.model.current().is_some_and(|s| !s.conversions.is_empty())
        {
            let years: Vec<&str> =
                drawn.years.iter().filter(|y| y.converted != 0.0).map(|y| y.label.as_str()).collect();
            let mut text = trf(
                "Converted over the plan: {converted}. Extra tax the conversions caused: {tax}.",
                &[("converted", &amount(converted)), ("tax", &amount(drawn.conversion_tax_total()))],
            );
            if let (Some(first), Some(last)) = (years.first(), years.last()) {
                text.push(' ');
                text.push_str(&trf("Converted in tax years {first} to {last}.", &[("first", first), ("last", last)]));
            }
            Text::new(text).show(ui);
            // Each year's conversion and the tax it caused (§11.2), for the years that have one.
            let rows: Vec<Vec<String>> = drawn
                .years
                .iter()
                .filter(|y| y.converted != 0.0 || y.conversion_tax != 0.0)
                .map(|y| vec![y.label.clone(), amount(y.converted), amount(y.conversion_tax)])
                .collect();
            if !rows.is_empty() {
                let heading = trf("Conversions by tax year, {basis}", &[("basis", basis(drawn.real))]);
                let headers =
                    vec![tr("Tax year").to_owned(), tr("Converted").to_owned(), tr("Extra tax it caused").to_owned()];
                let options = TableOptions { widths: Widths::Amounts, ..TableOptions::full_height() };
                let data = TableData { label: heading.clone(), headers, rows };
                Panel::new(heading).show(ui, |ui| table(ui, &data, &options));
            }
        }
    }
}

/// A conversion the projection set aside, said as a warning is: `sentence`, and the codes of the warnings that set it
/// aside in the details line.
fn set_aside_said(sentence: String, codes: &[String]) -> crate::sentences::Said {
    let details = codes.iter().map(|code| trf("code {code}", &[("code", code)])).collect::<Vec<_>>().join("; ");
    crate::sentences::Said { sentence, details }
}
