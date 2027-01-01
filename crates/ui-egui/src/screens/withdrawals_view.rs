//! The Withdrawals hub's view (docs/07 §11.2 "Withdrawals", §11.7 C1, C7, C9, docs/ui-style-guide.md §2, #559): the
//! output, a chart of what each account gives each tax year, read from the shell's Cash flow run, with a line on how
//! the plan draws; then the tiles of the tasks (§3), and nothing else. A task's screen takes the hub's place while it
//! is open ([`super::withdrawals_tasks_view`]). It reads the [`WithdrawalsModel`] and the run, and turns what the user
//! does into [`WithdrawalsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.

use super::cash_flow::CashFlowRun;
use super::cash_flow_view::run_status;
use super::chart_view::plan_ranges;
use super::event_fields::EditorState;
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, SeriesChart, about_count, reading_notices,
    series_chart_headed,
};
use super::needs::{self, AddForm, Need};
use super::task::{TaskEnd, TaskFrame, TaskTile, tile_grid};
use super::withdrawals::{DrawnModel, WithdrawalsIntent, WithdrawalsModel, WithdrawalsTaskKind};
use super::withdrawals_tasks_view::{self as tasks, Removed, TaskDrawn};
use crate::chart::{TableData, TableOptions, Widths, table};
use crate::format::{basis, money};
use crate::i18n::{tr, trf};
use crate::outline::SUBSECTION_LEVEL;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::sentences::Said;
use crate::shell::{Intent, ShellModel, View};
use craft::behavior::IconId;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Gap, Pad, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;
use std::collections::BTreeSet;

/// The key the chart's readout is kept under.
const CHART: &str = "withdrawals";
/// The key the tile grid keeps its row heights under.
const TILES: &str = "retirecraft.withdrawals.tiles";

/// The Withdrawals screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct WithdrawalsScreen {
    /// The view model.
    pub model: WithdrawalsModel,
    state: EditorState,
    /// The chart's readout, kept apart from the editor's fields, which are cleared on each change.
    chart: Buffers,
    /// The frame of the task screen, while a task is open: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// Where the focus goes once the next pass has drawn.
    focus_back: Option<Back>,
    /// The task last seen open: once it closes, the focus goes back to the tile that opens it.
    tile_of_task: Option<WithdrawalsTaskKind>,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    first: Option<Id>,
}

/// The control the focus goes to when the task closes or something in it is removed (C9).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Back {
    /// The task's tile: the task has just closed (docs/ui-style-guide.md §4).
    Tile,
    /// The choice that adds to the order of the phase with this id, once an entry of its order is gone.
    Stack(String),
    /// The phase chosen's name, once a phase is gone.
    Phase,
    /// Once a conversion is gone: the form for another, else the first conversion's remove button.
    Conversions,
}

/// What one pass drew: what the user asked, and the controls the focus goes to.
#[derive(Default)]
struct Drawn {
    intents: Vec<WithdrawalsIntent>,
    run_again: bool,
    /// The button of each tile, by the task it opens.
    tiles: Vec<(WithdrawalsTaskKind, Option<Id>)>,
    /// What the task screen drew, while a task is open.
    task: TaskDrawn,
    /// The form a button of what the plan still needs asked for.
    go: Option<AddForm>,
}

impl WithdrawalsScreen {
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    pub fn first_control(&self) -> Option<Id> {
        self.first
    }

    /// Shows the Withdrawals screen over the shell's household and its Cash flow run, and carries out what the user asked
    /// in it. What the user asked the shell for: another run.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) -> Option<Intent> {
        let open_was = self.model.task().map(tasks::prefix);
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
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        let first_tile = drawn.tiles.first().and_then(|(_, id)| *id);
        self.first = drawn.task.frame.as_ref().and_then(|f| f.first).or(first_tile);
        // A measuring run leaves the focus to give and what to announce for the real run, which makes them (#211, #212).
        let task_open = self.model.task().is_some();
        let tile =
            self.tile_of_task.and_then(|kind| drawn.tiles.iter().find(|(k, _)| *k == kind)).and_then(|(_, id)| *id);
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Tile => tile,
            Back::Stack(phase) => {
                drawn.task.stack_adds.iter().find(|(p, _)| *p == phase).map(|(_, id)| *id).or(drawn.task.phase_name)
            }
            Back::Phase => drawn.task.phase_name,
            Back::Conversions => drawn
                .task
                .conversion_field
                .or(drawn.task.conversion_removes.first().copied())
                .or(drawn.task.frame.as_ref().and_then(|f| f.first)),
        });
        // The discard question asked over the task keeps the focus: moved out of it, the question would close.
        if let Some(id) = back
            && !(task_open && self.frame.asking())
        {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let removed = drawn.task.removed.take();
        for intent in std::mem::take(&mut drawn.intents) {
            let wanted = match (&intent, &removed) {
                (WithdrawalsIntent::EditTask(_), Some(Removed::Stack(phase))) => Some(Back::Stack(phase.clone())),
                (WithdrawalsIntent::EditTask(_), Some(Removed::Phase)) => Some(Back::Phase),
                (WithdrawalsIntent::EditTask(_), Some(Removed::Conversion)) => Some(Back::Conversions),
                _ => None,
            };
            self.model.apply(shell, intent);
            if wanted.is_some() {
                self.focus_back = wanted;
            }
        }
        // The task opened or closed in this pass: its fields start afresh, its heading takes the focus, and the focus
        // goes back to its tile once it has closed.
        let open_now = self.model.task().map(tasks::prefix);
        if let (Some(was), None) = (&open_was, &open_now) {
            self.state.forget(was);
            self.focus_back = Some(Back::Tile);
        }
        if open_was != open_now
            && let Some(now) = &open_now
        {
            self.state.forget(now);
            self.frame.open();
            self.tile_of_task = self.model.task().map(|t| t.kind);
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

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(task) = self.model.task() else { return };
        let Some(frame_drawn) = drawn.task.frame.as_ref() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            WithdrawalsIntent::EditTask(draft) => Some(task.differs(draft)),
            _ => None,
        });
        let waiting = self.state.waiting_under(&tasks::prefix(task));
        let typed = edited.unwrap_or_else(|| task.changed()) || waiting;
        // Escape belongs to the warnings panel while it is open.
        let escaped = !shell.panel() && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(WithdrawalsIntent::ConfirmTask),
            Some(TaskEnd::Leave) => drawn.intents.push(WithdrawalsIntent::CloseTask),
            Some(TaskEnd::Switch | TaskEnd::Stay) | None => {}
        }
    }

    /// The page. `current`: whether the run's result is of the household as it is now; `needs`: what the plan still
    /// needs, said in place of the run's result.
    fn page(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, current: bool, needs: &[Need], out: &mut Drawn) {
        let task = self.model.task().cloned();
        // The run's header says the sample and the what-if copy itself: said twice, it pushes the tiles out of view.
        let header = run.is_some_and(|r| r.landed().is_some());
        if let Some(reading) = self.model.reading()
            && task.is_none()
            && !header
        {
            reading_notices(ui, reading);
        }
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        if self.model.reading().is_none() {
            return;
        }
        // A task screen, while it is open, takes the screen's place (docs/ui-style-guide.md §4).
        if let Some(task) = task {
            let set_aside = if current { run.and_then(set_aside_of) } else { None };
            let WithdrawalsScreen { model, state, frame, .. } = self;
            out.task = tasks::page(ui, model, state, frame, &task, set_aside.as_ref(), &mut out.intents);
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
        if self.model.current().is_none() {
            Text::new(tr("The household has no plan, so there is no drawdown policy to show.")).show(ui);
            return;
        }
        self.output(ui, run, current, needs, out);
        self.tiles(ui, run.filter(|_| current), out);
        // The figures and the disclaimer are never folded away (R18): below the tiles, as on Cash flow at the page's end.
        if !needs::blocks(needs)
            && let Some(landed) = run.and_then(|r| r.landed())
        {
            figures_and_disclaimer(ui, &landed.output.figures, &landed.output.disclaimer);
        }
    }

    /// The hub's output (docs/ui-style-guide.md §2): a line on how the plan draws, and the chart of what each account
    /// gives each tax year, with what the plan still needs said in its place when nothing can be projected.
    fn output(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, current: bool, needs: &[Need], out: &mut Drawn) {
        let summary = self.model.policy_summary();
        let summarise = |ui: &mut Ui| {
            if let Some(summary) = &summary {
                Text::new(summary.clone()).shade(Shade::Muted).show(ui);
            }
        };
        if needs::blocks(needs) {
            Panel::new(tr("What the plan draws")).show(ui, |ui| {
                summarise(ui);
                out.go = needs::show(ui, needs, View::Withdrawals);
            });
            return;
        }
        let Some(run) = run else {
            summarise(ui);
            return;
        };
        out.run_again = run_status(ui, run);
        if !needs.is_empty() {
            out.go = needs::show(ui, needs, View::Withdrawals);
        }
        if run.failure().is_some() && run.landed().is_some() {
            Text::new(tr("The withdrawals below are from an earlier run, so they may not show the latest changes."))
                .show(ui);
        }
        let Some(landed) = run.landed() else {
            summarise(ui);
            return;
        };
        let drawn = DrawnModel::of(landed, run);
        // The run names a conversion it sets aside by its place in the list it read, so that is matched against the
        // list shown only when the run is of the household as it is now (R15).
        let notes: Vec<Said> = if current { set_aside_notes(&drawn) } else { Vec::new() };
        let lines: Vec<String> = notes.iter().map(Said::line).collect();
        let count = about_count(&lines, &[]);
        let labels: Vec<String> = drawn.years.iter().map(|y| y.label.clone()).collect();
        let series = drawn.series();
        let ranges = {
            let starts: Vec<&str> = landed.years.iter().map(|y| y.start.as_str()).collect();
            let household = self.model.reading().map(|r| &r.household);
            plan_ranges(household, &landed.output.scenario.id, &starts)
        };
        let heading = trf("Withdrawals by account and tax year, {basis}", &[("basis", basis(drawn.real))]);
        let chart = SeriesChart {
            heading: &heading,
            labels: &labels,
            series: &series,
            kind: ChartKind::Stacked,
            currency: &drawn.currency,
            shares: false,
            point: tr("Year on the withdrawals chart"),
            parts: ChartParts {
                controls: Some(ChartControls { ranges: &ranges, kept: None, lead: None }),
                skip_zero: true,
                ..ChartParts::default()
            },
        };
        let notes_kind = ChartNotes::Headlined { warnings: &lines, undated: &[], says_empty: false };
        let amount = |v: f64| money(&drawn.currency, v, Style::NoMinor);
        let converted = self.converted_lines(&drawn);
        let head = |ui: &mut Ui| {
            summarise(ui);
            if let Some(count) = &count {
                Notice::new(Tone::Warn, count.clone()).show(ui);
            }
        };
        series_chart_headed(ui, CHART, &chart, &mut self.chart, notes_kind, head, |ui, _| {
            for note in &notes {
                crate::sentences::notice(note).show(ui);
            }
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
            Text::new(taken).show(ui);
            if let Some((text, rows)) = &converted {
                Text::new(text.clone()).show(ui);
                if !rows.is_empty() {
                    let heading = trf("Conversions by tax year, {basis}", &[("basis", basis(drawn.real))]);
                    let headers = vec![
                        tr("Tax year").to_owned(),
                        tr("Converted").to_owned(),
                        tr("Extra tax it caused").to_owned(),
                    ];
                    let options = TableOptions { widths: Widths::Amounts, ..TableOptions::full_height() };
                    let data = TableData { label: heading.clone(), headers, rows: rows.clone() };
                    Panel::at(heading, SUBSECTION_LEVEL).show(ui, |ui| table(ui, &data, &options));
                }
            }
        });
    }

    /// What was converted over the plan, in words, and each year's conversion and the tax it caused (§11.2), for the
    /// years that have one; `None` when nothing was converted and nothing is set up to be.
    fn converted_lines(&self, drawn: &DrawnModel) -> Option<(String, Vec<Vec<String>>)> {
        let converted = drawn.converted_total();
        let set_up = self.model.current().is_some_and(|s| !s.conversions.is_empty());
        if converted == 0.0 && drawn.set_aside.is_empty() && !set_up {
            return None;
        }
        let amount = |v: f64| money(&drawn.currency, v, Style::NoMinor);
        let years: Vec<&str> = drawn.years.iter().filter(|y| y.converted != 0.0).map(|y| y.label.as_str()).collect();
        let mut text = trf(
            "Converted over the plan: {converted}. Extra tax the conversions caused: {tax}.",
            &[("converted", &amount(converted)), ("tax", &amount(drawn.conversion_tax_total()))],
        );
        if let (Some(first), Some(last)) = (years.first(), years.last()) {
            text.push(' ');
            text.push_str(&trf("Converted in tax years {first} to {last}.", &[("first", first), ("last", last)]));
        }
        let rows = drawn
            .years
            .iter()
            .filter(|y| y.converted != 0.0 || y.conversion_tax != 0.0)
            .map(|y| vec![y.label.clone(), amount(y.converted), amount(y.conversion_tax)])
            .collect();
        Some((text, rows))
    }

    /// The tiles of the tasks the plan offers, in the order of docs/ui-style-guide.md §3; a task that can't be done in
    /// it has no tile. `run` is the run, when it is of the household as it is now: the conversions' tile says whether
    /// the projection set one aside.
    fn tiles(&self, ui: &mut Ui, run: Option<&CashFlowRun>, out: &mut Drawn) {
        let set_aside = run.and_then(set_aside_of).is_some_and(|set| !set.is_empty());
        let shown: Vec<(WithdrawalsTaskKind, TaskTile)> = WithdrawalsTaskKind::ALL
            .into_iter()
            .filter(|kind| *kind != WithdrawalsTaskKind::Conversions || self.model.offers_conversions())
            .map(|kind| {
                let status = match kind {
                    WithdrawalsTaskKind::Policy => self.model.policy_status(),
                    WithdrawalsTaskKind::Phases => self.model.phases_status(),
                    WithdrawalsTaskKind::Conversions => self.model.conversions_status(set_aside),
                };
                let tile = TaskTile {
                    icon: icon_of(kind),
                    title: kind.title().to_owned(),
                    description: kind.description().to_owned(),
                    status,
                };
                (kind, tile)
            })
            .collect();
        let tiles: Vec<TaskTile> = shown.iter().map(|(_, tile)| tile.clone()).collect();
        let drawn = tile_grid(ui, TILES, &tiles, None);
        out.tiles = shown.iter().zip(&drawn.buttons).map(|((kind, _), id)| (*kind, *id)).collect();
        if let Some(at) = drawn.pressed
            && let Some((kind, _)) = shown.get(at)
        {
            out.intents.push(WithdrawalsIntent::OpenTask(*kind));
        }
    }
}

/// The icon of a task's tile, from the project's icon set.
fn icon_of(kind: WithdrawalsTaskKind) -> IconId {
    IconId::new(match kind {
        WithdrawalsTaskKind::Policy => "adjustments",
        WithdrawalsTaskKind::Phases => "layers",
        WithdrawalsTaskKind::Conversions => "swap_horizontal",
    })
}

/// The conversions `run` set aside, each by its number counted from 1 (0 for a warning that names none); `None` with no
/// result.
fn set_aside_of(run: &CashFlowRun) -> Option<BTreeSet<usize>> {
    run.landed().map(|landed| DrawnModel::of(landed, run).set_aside)
}

/// What the run says of the conversions it set aside, as warnings are said, with no code shown (R15).
fn set_aside_notes(drawn: &DrawnModel) -> Vec<Said> {
    drawn
        .set_aside
        .iter()
        .map(|n| {
            let sentence = if *n == 0 {
                tr("The projection set a conversion aside: what it would have moved is not in the conversion amounts.")
                    .to_owned()
            } else {
                trf(
                    "The projection set conversion {n} aside in some or all years: what it would have moved is not in the conversion amounts.",
                    &[("n", &n.to_string())],
                )
            };
            Said { sentence, details: String::new() }
        })
        .collect()
}
