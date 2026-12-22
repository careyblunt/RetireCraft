//! The Income screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`IncomeModel`] and turns what the user
//! does into [`IncomeIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The screen is a hub (docs/ui-style-guide.md §2, #455, #459): its output, then the grid of its three task tiles, and
//! nothing else. The output is the timeline, or, chosen with "View" in its panel, the income by year (#539,
//! [`super::income_by_year`]); the choice is the view's own and changes nothing in the household. "Add or change an
//! income", "Add or change a pension income" (#572, [`super::pension_task_view`]) and "Add or change an annuity
//! purchase" (#456) each open their task screen in the hub's place ([`TaskFrame`]). People are changed on Households
//! and Plans (#457).

use super::cash_flow::CashFlowRun;
use super::chart_parts::{AxisRow, Overline};
use super::chart_view::plan_ranges;
use super::common::{warning_context, warning_text};
use super::data::{AnnuityAmount, AnnuityItem, Boundary, Growth, IncomeCharacter, PersonRow, StreamKind, TimelineItem};
use super::event_fields::Anchors;
use super::fields::{
    Buffers, ChartControls, ChartKind, ChartNotes, ChartParts, Ctx, Held, Number, NumberInput, Questions, SeriesChart,
    about_count, boundary_field, choice, choice_alerted, choice_at, field_key, form, number_field, questions_fold,
    reading_notices, removal_question, series_chart_headed, text_field, timeline_chart_headed,
};
use super::income::{
    AnnuityDraft, AnnuityField, AnnuityTask, EscalationKind, IncomeIntent, IncomeModel, IncomeTask, Item,
    PurchaseOutcome, StreamDraft, TaskField, character_words,
};
use super::needs::AddForm;
use super::pension_task::{PensionDraft, PensionField, PensionIntent, PensionKind, PensionTask};
use super::pension_task_view;
use super::spending_view::{RunWords, chart_run_status, said_warnings, source};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, TileStatus, WhichItem, tile_grid, which_item};
use crate::flat;
use crate::format::{basis, money, rate};
use crate::i18n::{tr, trf, trn};
use crate::outline;
use crate::panel::Panel;
use crate::pass;
use crate::projection::{PROGRESS_REPAINT, figures_and_disclaimer};
use crate::sentences::Said;
use crate::shell::{Intent, ShellModel};
use craft::behavior::IconId;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::Stack;
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_charts::Series;
use retirecraft_money::Style;
use retirecraft_ops::edit::REMOVE_ENTITLEMENT;
use retirecraft_ops::scenarios::REMOVE_STREAM;
use std::collections::BTreeMap;

/// The Income screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct IncomeScreen {
    /// The view model.
    pub model: IncomeModel,
    buffers: Buffers,
    /// Where the focus goes back to once the next pass has drawn: a question or a task closed.
    focus_back: Option<Back>,
    /// Choices that need a value, held by their field's key until it is typed: nothing is committed with a made-up
    /// value.
    held: BTreeMap<String, Held>,
    /// The view model's revision the held choices were made under.
    seen: u64,
    /// The screen's first control, as the last pass drew it: where F6 puts the focus.
    first: Option<Id>,
    /// What the projection says the annuity purchase shown did, and whether a newer run is going.
    purchase: Option<(PurchaseOutcome, bool)>,
    /// What the warnings' sentences name, read at the start of each pass.
    warning_context: crate::sentences::Context,
    /// The frame of the task screen open, if one is: its heading's focus and its question before a discard.
    frame: TaskFrame,
    /// The item chosen in the task's first question while something was typed for the one before, as the intent that
    /// chooses it: it waits for the discard question's answer.
    switching: Option<IncomeIntent>,
    /// The choice made in the task's first question takes the focus back: the discard was refused when another was
    /// chosen.
    focus_choice: bool,
    /// Which view of the hub's output is shown: the view's own, never the household's (#539).
    output: Output,
}

/// The views of the Income hub's output (#539): when each income starts and stops, or how much each pays in each tax
/// year.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Output {
    /// The timeline of when each starts and stops.
    Timeline,
    /// The income by source in each tax year, with spending and tax as a line over it: shown first, as the most useful
    /// view (the lead, 2026-12-18, #567). Until the plan's run lands, its panel says the run's progress or why it failed.
    #[default]
    ByYear,
}

/// The icon of the "Add or change an income" tile: the rail's Income icon.
const INCOME_ICON: IconId = IconId::new("layers");

/// The icon of the "Add or change a pension income" tile: an income paid at its time, year after year.
const PENSION_ICON: IconId = IconId::new("calendar");

/// The icon of the "Add or change an annuity purchase" tile: income bought once, then paid again and again.
const ANNUITY_ICON: IconId = IconId::new("refresh");

/// The key of the Income hub's tile grid.
const TILES: &str = "retirecraft.income.tiles";

/// The hub's tasks, each with its tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    /// "Add or change an income".
    Income,
    /// "Add or change an annuity purchase".
    Annuity,
    /// "Add or change a pension income" (#572).
    Pension,
}

/// The key prefix the task's fields keep what is typed under: the income's id, or the new item mark for a new one, so
/// the fields of two incomes never share what is typed.
fn task_prefix(task: &IncomeTask) -> String {
    match &task.which {
        Some(id) => format!("~{id}"),
        None => field_key(NEW, 2),
    }
}

/// The key prefix the annuity task's fields keep what is typed under: the purchase's place in the list, or the new item
/// mark for a new one.
fn annuity_prefix(task: &AnnuityTask) -> String {
    match task.which {
        Some(index) => format!("^{index}"),
        None => field_key(NEW, 3),
    }
}

/// The task whose list removal `op` removes from, with the pension task open or not (`pension`): a pension paying a
/// fixed yearly amount is an income stream, removed from the pension task.
fn task_of_removal(op: &str, pension: bool) -> Task {
    match op {
        REMOVE_ENTITLEMENT => Task::Pension,
        REMOVE_STREAM if pension => Task::Pension,
        REMOVE_STREAM => Task::Income,
        _ => Task::Annuity,
    }
}

/// The title of the question that asks before removing from `task`'s list.
fn removal_title(task: Task) -> &'static str {
    match task {
        Task::Income => tr("Remove the income"),
        Task::Annuity => tr("Remove the annuity purchase"),
        Task::Pension => tr("Remove the pension income"),
    }
}

/// The control the focus goes back to when a question or a task closes (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the item chosen, or, when that item is gone, the tile of its task.
    Remove(Task),
    /// The button of the tile whose task has just closed (docs/ui-style-guide.md §4).
    Tile(Task),
}

/// How a stream rises, as a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rise {
    Prices,
    Fixed,
    Flat,
}

impl Rise {
    fn of(growth: &Growth) -> Rise {
        match growth {
            Growth::Inflation { .. } => Rise::Prices,
            Growth::Fixed(_) => Rise::Fixed,
            Growth::None => Rise::Flat,
        }
    }
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<IncomeIntent>,
    remove_button: Option<Id>,
    /// The screen's first control.
    first: Option<Id>,
    /// The button of the "Add or change an income" tile.
    tile: Option<Id>,
    /// The button of the "Add or change an annuity purchase" tile.
    annuity_tile: Option<Id>,
    /// The button of the "Add or change a pension income" tile.
    pension_tile: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    frame: Option<FrameDrawn>,
    /// The annuity or pension task's link to Assets and debts was pressed, to add a pension pot there.
    to_pensions: bool,
    /// The view of the output chosen this pass, when another was.
    output: Option<Output>,
    /// The choice of the output's view, as this pass drew it: the screen's first control while it is offered.
    output_choice: Option<Id>,
    /// "Run again" was pressed under the income by year.
    run_again: bool,
}

impl Drawn {
    /// The button of `task`'s tile, as this pass drew it.
    fn tile_of(&self, task: Task) -> Option<Id> {
        match task {
            Task::Income => self.tile,
            Task::Annuity => self.annuity_tile,
            Task::Pension => self.pension_tile,
        }
    }
}

/// The key prefix of a new item's fields, and of the screen's own.
const NEW: &str = "+";

/// How a stream rises, labelled "Rises": with prices, by a fixed yearly rate, or not at all. A switch to a fixed rate
/// is held until the rate is typed. The new growth when one is complete.
pub(super) fn growth_field(ui: &mut Ui, cx: &mut Ctx<'_>, key: &str, current: &Growth) -> Option<Growth> {
    let set = Rise::of(current);
    let shown = if cx.held.get(key) == Some(&Held::FixedRate) { Rise::Fixed } else { set };
    let entries = vec![
        Entry::new(Rise::Prices, tr("With inflation")),
        Entry::new(Rise::Fixed, tr("By a fixed yearly rate")),
        Entry::new(Rise::Flat, tr("Not at all")),
    ];
    let mut out = None;
    if let Some(picked) = choice(ui, tr("Rises"), shown, &entries)
        && picked != shown
    {
        cx.held.remove(key);
        match picked {
            Rise::Prices => out = Some(Growth::Inflation { floor: None, cap: None }),
            Rise::Flat => out = Some(Growth::None),
            Rise::Fixed if set != Rise::Fixed => {
                cx.held.insert(key.to_owned(), Held::FixedRate);
            }
            Rise::Fixed => {}
        }
    }
    let rate_now = match current {
        Growth::Fixed(rate) if cx.held.get(key) != Some(&Held::FixedRate) => Some(Some(*rate)),
        _ if cx.held.get(key) == Some(&Held::FixedRate) => Some(None),
        _ => None,
    };
    if let Some(now) = rate_now {
        if now.is_none() {
            Text::new(tr("Type the yearly rate: how it rises changes once it is typed.")).shade(Shade::Muted).show(ui);
        }
        let rate_key = field_key(key, 3);
        let input = NumberInput::new(tr("Yearly rise"), &rate_key, now, Number::Percent)
            .range(Some(-1.0), Some(1.0))
            .required();
        if let Some(Some(rate)) = number_field(ui, cx.buffers, input) {
            cx.held.remove(key);
            out = Some(Growth::Fixed(rate));
        }
    }
    out
}

fn escalation_entries() -> Vec<Entry<EscalationKind>> {
    vec![
        Entry::new(EscalationKind::Level, tr("Level")),
        Entry::new(EscalationKind::Inflation, tr("With inflation")),
        Entry::new(EscalationKind::Fixed, tr("By a fixed yearly rate")),
    ]
}

fn share_entries() -> Vec<Entry<bool>> {
    vec![Entry::new(true, tr("A share of the pot")), Entry::new(false, tr("A fixed amount"))]
}

/// What a stream's amount stands for, as a choice.
fn kind_entries() -> Vec<Entry<StreamKind>> {
    vec![
        Entry::new(StreamKind::General, tr("A yearly amount in the money of the plan's start")),
        Entry::new(StreamKind::DefinedBenefit, tr("A pension's first yearly payment, in the money of when it is paid")),
    ]
}

/// The share of a stream that continues after its owner's death, labelled "Share that continues after the owner's
/// death", with none when it is empty. A stream that belongs to the household has no one owner, so the field is not
/// offered and a line says why. `Some` with the new share when one is committed.
fn stream_survivor_field(
    ui: &mut Ui,
    buffers: &mut Buffers,
    key: &str,
    owner: Option<&str>,
    current: Option<f64>,
) -> Option<Option<f64>> {
    if owner.is_none() {
        Text::new(tr("A share that continues after a death needs an income that belongs to one person."))
            .shade(Shade::Muted)
            .show(ui);
        return None;
    }
    let input = NumberInput::new(tr("Share that continues after the owner's death"), key, current, Number::Percent)
        .range(Some(0.0), Some(1.0))
        .help(tr(
            "Leave it empty for none. It is paid to whoever outlives the owner, and only if the income is being paid in the month the owner dies.",
        ));
    number_field(ui, buffers, input)
}

/// Who an annuity's income can continue to after its owner's death: no one, or another person of the household; and
/// `current` when it is not among them.
fn heir_entries(model: &IncomeModel, owner: Option<&str>, current: Option<&str>) -> Vec<Entry<Option<String>>> {
    let mut entries = vec![Entry::new(None, tr("No one"))];
    for person in model.people().iter().filter(|p| Some(p.id.as_str()) != owner) {
        entries.push(Entry::new(Some(person.id.clone()), person.name.clone()));
    }
    if let Some(id) = current
        && !entries.iter().any(|e| e.value() == Some(&Some(id.to_owned())))
    {
        entries.push(Entry::new(Some(id.to_owned()), model.person_name(id)));
    }
    entries
}

/// What the pension income tile does: it names, in the pack's words (P2), the kinds of pension income the pack has,
/// such as its state benefit, so that none reads as something else; with none, a plain line.
fn pension_tile_description(model: &IncomeModel) -> String {
    let names: Vec<String> = model
        .pension_kind_choices()
        .into_iter()
        .filter(|k| matches!(k.key, PensionKind::Pack(_)))
        .map(|k| k.name)
        .collect();
    if names.is_empty() {
        return tr("Adds or changes a pension income that pays a yearly amount.").to_owned();
    }
    trf("Adds or changes a pension income that pays a yearly amount: {kinds}.", &[("kinds", &list_of(&names))])
}

/// `names` as one phrase, such as "A, B or C", written through patterns the catalogue can translate.
fn list_of(names: &[String]) -> String {
    let Some((last, rest)) = names.split_last() else { return String::new() };
    let Some((first, middle)) = rest.split_first() else { return last.clone() };
    let head =
        middle.iter().fold(first.clone(), |list, next| trf("{list}, {next}", &[("list", &list), ("next", next)]));
    trf("{list} or {last}", &[("list", &head), ("last", last)])
}

/// Whether an annuity takes any tax-free share first, which is advanced (#429 row 42, #432): in a fold titled `title`
/// and keyed `key`, open when it is not the "yes" a purchase starts with. `Some` with the new answer when one is committed.
fn tax_free_fold(ui: &mut Ui, buffers: &mut Buffers, (key, title): (&str, &str), current: bool) -> Option<bool> {
    let mut out = None;
    let mut body = |ui: &mut Ui, _: &mut Buffers| {
        let mut first = current;
        let checked = Checkbox::new(Bind::bound(&mut first)).label(tr("Take any tax-free share first")).show(ui);
        let value = *checked.events.committed()?;
        out = Some(value);
        Some(!value)
    };
    let questions = Questions { valued: !current, alerts: Vec::new(), body: &mut body };
    questions_fold(ui, key, title, questions, buffers);
    out
}

/// The years an annuity's income is paid even if its owner dies first, labelled "Guaranteed period", with none when it
/// is empty. `Some` with the new period when one is committed.
fn guarantee_field(ui: &mut Ui, buffers: &mut Buffers, key: &str, current: Option<u8>) -> Option<Option<u8>> {
    let input =
        NumberInput::new(tr("Guaranteed period"), key, current.map(f64::from), Number::Whole(Some(tr("years"))))
            .range(Some(0.0), Some(50.0))
            .help(tr("The years the income is paid even if the owner dies first. Leave it empty for none."));
    number_field(ui, buffers, input).map(|years| years.map(|y| y.round().clamp(0.0, 50.0) as u8))
}

/// What a date can be anchored to on this screen: the household's people and debts, the events on in the current
/// scenario and the pack's milestones, each with its name.
fn anchors_of(model: &IncomeModel) -> Anchors {
    let mut anchors =
        model.reading().map(|r| Anchors::of_household(&r.household, model.milestones())).unwrap_or_default();
    anchors.events = model.events().to_vec();
    anchors.names = model.point_names();
    // An event with no end gives no month to date from its end; where the timeline is read, nor does a debt it never
    // clears.
    anchors.open_events = model.open_events();
    if let Some(Ok(timeline)) = model.timeline() {
        let cleared =
            |id: &str| timeline.entries.iter().any(|e| matches!(&e.item, TimelineItem::DebtCleared(d) if d == id));
        anchors.debts.retain(|(id, _)| cleared(id));
    }
    anchors
}

/// The characters "Taxed as" offers: [`IncomeCharacter::ALL`], and `current` when it is not among them. A
/// defined-benefit pension is not among them: it is a pension income, entered in its own task (#572).
fn character_entries(current: &str) -> Vec<Entry<String>> {
    let mut entries: Vec<Entry<String>> =
        IncomeCharacter::ALL.into_iter().map(|c| Entry::new(c.code(), character_words(c))).collect();
    if !IncomeCharacter::ALL.into_iter().any(|c| c.code() == current) {
        entries.push(Entry::new(current.to_owned(), IncomeModel::character_name(current)));
    }
    entries
}

/// The owner choices of a stream: each person, and the household.
pub(super) fn owner_entries(people: &[PersonRow]) -> Vec<Entry<Option<String>>> {
    let mut entries: Vec<Entry<Option<String>>> =
        people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect();
    entries.push(Entry::new(None, tr("The household, shared")));
    entries
}

/// The pensions of `owner` an annuity can be bought from, and `current` when it is not among them.
fn pension_entries(model: &IncomeModel, owner: Option<&str>, current: Option<&str>) -> Vec<Entry<Option<String>>> {
    let theirs: Vec<_> = model.pension_accounts().into_iter().filter(|a| Some(a.owner.as_str()) == owner).collect();
    let mut entries: Vec<Entry<Option<String>>> =
        theirs.iter().map(|a| Entry::new(Some(a.id.clone()), a.name.clone())).collect();
    if let Some(id) = current
        && !theirs.iter().any(|a| a.id == id)
    {
        entries.push(Entry::new(Some(id.to_owned()), model.account_name(id)));
    }
    if entries.is_empty() {
        entries.push(Entry::new(None, tr("No pension to buy from")));
    }
    entries
}

impl IncomeScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        let task_was = self.open_task();
        self.model.refresh(shell);
        // The plan or the household changed under an open task, which closed it: its tile takes the focus.
        if let Some((task, was)) = task_was
            && self.open_task().is_none()
        {
            self.buffers.forget(&was);
            self.held.retain(|key, _| !key.starts_with(&was));
            self.switching = None;
            self.focus_back = Some(Back::Tile(task));
        }
        self.buffers.sync(self.model.revision());
        if self.seen != self.model.revision() {
            // The fields show the values in force again: nothing waits for a value.
            self.held.clear();
            self.seen = self.model.revision();
        }
        self.warning_context = warning_context(shell, self.model.reading());
        let ctx = ui.ctx().clone();
        // What each annuity purchase did needs the projection, a long run on the worker thread (C3). It is asked for
        // only when the scenario has a purchase, and only in a real run (C9): a measuring run changes nothing.
        if pass::real(&ctx) && !self.model.annuities().is_empty() {
            shell.purchases();
        }
        let run = shell.purchases_run();
        self.purchase = self
            .model
            .annuity_task()
            .and_then(|task| task.which)
            .map(|index| (self.model.purchase_outcome(index, run), run.is_some_and(|r| r.working())));
        let annuity_attention = self.model.annuity_attention(run);
        // The income by year reads the shell's Cash flow run, as Expenses does: only while it is the view shown, so the
        // timeline asks for no run.
        let by_year = self.offers_views() && self.output == Output::ByYear;
        let cash_flow = if by_year { shell.cash_flow().map(|r| &*r) } else { None };
        if cash_flow.is_some_and(CashFlowRun::running) {
            ctx.request_repaint_after(PROGRESS_REPAINT);
        }
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out, (annuity_attention.as_deref(), cash_flow));
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: the task opens on a new income, as its tile opens it (#392).
        // The link to add a pension: Assets and debts opens with a new account's form, as a user goes there to add one.
        if pass::real(&ctx) && drawn.to_pensions {
            shell.ask_form(AddForm::Account);
        }
        if pass::real(&ctx) && shell.take_form(AddForm::Income) {
            drawn.intents.push(IncomeIntent::OpenIncomeTask);
        }
        // Assets and debts' link to add a pension income: the pension task opens on a new one, or a task with something
        // typed is kept and says why (#573).
        if pass::real(&ctx) && shell.take_form(AddForm::PensionIncome) {
            drawn.intents.push(IncomeIntent::Pension(PensionIntent::Open));
        }
        self.first = drawn.first;
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        // A question or a task closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to its task's tile when the item it was on is gone (C9). A measuring run leaves it for the real run,
        // which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            // craft-ui's prompt already gives the focus back to Remove; this request makes the C9 contract explicit.
            Back::Remove(task) => drawn.remove_button.or(drawn.tile_of(task)),
            Back::Tile(task) => drawn.tile_of(task),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        // The output's view changed: what it shows now is said; the choice, drawn in the new view's panel under the
        // same id, keeps the focus.
        if let Some(output) = drawn.output.filter(|o| *o != self.output) {
            self.output = output;
            pass::announce(&ctx, || {
                [match output {
                    Output::Timeline => tr("Showing when each starts and stops"),
                    Output::ByYear => tr("Showing income by year"),
                }]
            });
            ctx.request_repaint();
        }
        if drawn.run_again {
            shell.apply(Intent::RerunCashFlow);
        }
        let task_before = self.open_task();
        let opens_task = drawn.intents.iter().any(|i| {
            matches!(
                i,
                IncomeIntent::OpenIncomeTask
                    | IncomeIntent::OpenAnnuityTask
                    | IncomeIntent::Pension(PensionIntent::Open)
            )
        });
        let confirms_task = drawn.intents.iter().any(|i| {
            matches!(
                i,
                IncomeIntent::ConfirmIncome
                    | IncomeIntent::ConfirmAnnuity
                    | IncomeIntent::Pension(PensionIntent::Confirm)
            )
        });
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, IncomeIntent::CancelRemove | IncomeIntent::ConfirmRemove));
        let pension_open = self.model.pension_task().is_some();
        let removed_from = self.model.removal().map(|r| task_of_removal(r.op, pension_open));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        let task_closed = task_before.is_some() && self.open_task().is_none();
        self.after_task(task_before, opens_task, confirms_task);
        // A removal answered goes back to its remove button. One that closed its task, the item gone, leaves the focus
        // to the task's tile, as `after_task` set it: the hub may show another item's remove button.
        if closes_dialog && !task_closed {
            self.focus_back = Some(Back::Remove(removed_from.unwrap_or(Task::Annuity)));
        }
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

    /// The task open, and the key prefix its fields keep what is typed under.
    fn open_task(&self) -> Option<(Task, String)> {
        match (self.model.income_task(), self.model.annuity_task(), self.model.pension_task()) {
            (Some(task), _, _) => Some((Task::Income, task_prefix(task))),
            (None, Some(task), _) => Some((Task::Annuity, annuity_prefix(task))),
            (None, None, Some(task)) => Some((Task::Pension, pension_task_view::prefix(task))),
            (None, None, None) => None,
        }
    }

    /// Whether the task open has something typed.
    fn task_changed(&self) -> bool {
        self.model.income_task().is_some_and(IncomeTask::changed)
            || self.model.annuity_task().is_some_and(AnnuityTask::changed)
            || self.model.pension_task().is_some_and(PensionTask::changed)
    }

    /// Whether the hub offers the views of its output (#539): while the plan has something that pays income. Without,
    /// the hub shows the timeline alone, as before.
    fn offers_views(&self) -> bool {
        self.model.scenario().is_some()
            && !(self.model.streams().is_empty()
                && self.model.entitlements().is_empty()
                && self.model.annuities().is_empty())
    }

    /// The view of the output shown: the one chosen, while the hub offers a choice; else the timeline.
    pub fn output(&self) -> Output {
        if self.offers_views() { self.output } else { Output::Timeline }
    }

    fn page(
        &mut self,
        ui: &mut Ui,
        out: &mut Drawn,
        (annuity_attention, cash_flow): (Option<&str>, Option<&CashFlowRun>),
    ) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        // The task screen, while it is open, takes the hub's place (docs/ui-style-guide.md §4).
        if let Some(task) = self.model.income_task().cloned() {
            self.task_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.annuity_task().cloned() {
            self.annuity_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        if let Some(task) = self.model.pension_task().cloned() {
            self.pension_page(ui, &task, out);
            self.removal_question(ui, out);
            return;
        }
        reading_notices(ui, reading);
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        // The hub: its output, the timeline or the income by year, then the tiles (docs/ui-style-guide.md §2). People
        // are changed on Households (#457).
        out.first = match self.output() {
            Output::Timeline => self.timeline(ui, out),
            Output::ByYear => self.by_year(ui, cash_flow, out),
        };
        self.tiles(ui, out, annuity_attention);
        self.removal_question(ui, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title = removal_title(task_of_removal(removal.op, self.model.pension_task().is_some()));
            match removal_question(ui, &removal, title) {
                Some(true) => out.intents.push(IncomeIntent::ConfirmRemove),
                Some(false) => out.intents.push(IncomeIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The hub's task tiles (docs/ui-style-guide.md §3), offered while the household has a scenario to hold what they
    /// add; without one the timeline says why. "Add or change an income", then "Add or change a pension income" beside
    /// it (#572), then "Add or change an annuity purchase", which says what it needs first while there is no pension to
    /// buy from and no purchase. `annuity_attention` is what needs attention among the purchases, from the projection.
    fn tiles(&self, ui: &mut Ui, out: &mut Drawn, annuity_attention: Option<&str>) {
        if self.model.scenario().is_none() {
            return;
        }
        let count = self.model.income_streams().len();
        let status = match (self.model.income_attention(), count) {
            (Some(why), _) => TileStatus::Attention(why),
            (None, 0) => TileStatus::Nothing,
            (None, n) => TileStatus::Count(trn(u64::try_from(n).unwrap_or(u64::MAX), "{n} income", "{n} incomes")),
        };
        let mut tiles = vec![(
            Task::Income,
            TaskTile {
                icon: INCOME_ICON,
                title: tr("Add or change an income").to_owned(),
                description: tr("Adds an income to the plan, or changes or removes one.").to_owned(),
                status,
            },
        )];
        tiles.push((
            Task::Pension,
            TaskTile {
                icon: PENSION_ICON,
                title: tr("Add or change a pension income").to_owned(),
                description: pension_tile_description(&self.model),
                status: self.model.pension_tile_status(),
            },
        ));
        // The annuity tile is always offered: with no pension and no purchase it says what it needs, and its task
        // says where to add a pension (#466 review).
        let purchases = self.model.annuities().len();
        let no_pension = self.model.pension_accounts().is_empty();
        let status = match (annuity_attention, purchases) {
            (Some(why), _) => TileStatus::Attention(why.to_owned()),
            (None, 0) if no_pension => {
                TileStatus::Needs(tr("Needs a pension pot or retirement account first").to_owned())
            }
            (None, 0) => TileStatus::Nothing,
            (None, n) => TileStatus::Count(trn(
                u64::try_from(n).unwrap_or(u64::MAX),
                "{n} annuity purchase",
                "{n} annuity purchases",
            )),
        };
        tiles.push((
            Task::Annuity,
            TaskTile {
                icon: ANNUITY_ICON,
                title: tr("Add or change an annuity purchase").to_owned(),
                description: tr("Buys an income with part of a pension pot or retirement account, or changes or removes a purchase.")
                    .to_owned(),
                status,
            },
        ));
        let shown_tiles: Vec<TaskTile> = tiles.iter().map(|(_, tile)| tile.clone()).collect();
        let shown = tile_grid(ui, TILES, &shown_tiles, None);
        for (at, (task, _)) in tiles.iter().enumerate() {
            let button = shown.buttons.get(at).copied().flatten();
            match task {
                Task::Income => out.tile = button,
                Task::Annuity => out.annuity_tile = button,
                Task::Pension => out.pension_tile = button,
            }
            if shown.pressed == Some(at) {
                out.intents.push(match task {
                    Task::Income => IncomeIntent::OpenIncomeTask,
                    Task::Annuity => IncomeIntent::OpenAnnuityTask,
                    Task::Pension => IncomeIntent::Pension(PensionIntent::Open),
                });
            }
        }
    }

    /// The "Add or change an income" task screen (docs/ui-style-guide.md §4): first which income, each of the current
    /// plan's by its name and then a new one, with Remove for one chosen; then its fields, the owner among them; then
    /// the confirm button, named for what it does, and Cancel.
    fn task_page(&mut self, ui: &mut Ui, task: &IncomeTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Income: add or change an income").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Income"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the income") }.to_owned(),
        };
        let currency = self.model.currency().to_owned();
        let names = self.model.names();
        let people = self.model.people().to_vec();
        let anchors = anchors_of(&self.model);
        let IncomeScreen { model, buffers, held, frame, focus_choice, .. } = self;
        let model: &IncomeModel = model;
        let mut intents = Vec::new();
        let mut remove = None;
        let drawn = frame.show(ui, &words, |ui| {
            let whole = match &task.problem {
                Some((TaskField::Whole, why)) => Some(why.as_str()),
                _ => None,
            };
            task_notices(ui, model, whole);
            // Kept over a link to the pension task with what was typed: why, at the top of the task (#573).
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            if let Some(which) = which_income(ui, model, task, *focus_choice) {
                intents.push(IncomeIntent::ChooseIncome(which));
            }
            if let Some(id) = &task.which {
                let button = flat::icon_button(tr("Remove the income…"), flat::REMOVE)
                    .description(tr("Shows what removing it would change, and asks before anything is removed."))
                    .show(ui);
                remove = Some(button.response.id);
                if button.clicks > 0 {
                    intents.push(IncomeIntent::AskRemove(Item::Stream(id.clone())));
                }
            }
            let mut cx = Ctx { people: &people, names: &names, buffers, held, anchors: Some(&anchors) };
            let title = match &task.which {
                Some(_) => {
                    model.streams().into_iter().find(|s| Some(&s.id) == task.which.as_ref()).map(|s| s.name.clone())
                }
                None => None,
            };
            let title = title.unwrap_or_else(|| tr("New income").to_owned());
            if let Some(next) = stream_fields(ui, &mut cx, &task_prefix(task), &title, &task.draft, &currency) {
                intents.push(IncomeIntent::EditIncome(next));
            }
            // What becomes of an income chosen at its owner's death, as the timeline places the dates.
            if let Some(stream) = model.streams().into_iter().find(|s| Some(&s.id) == task.which.as_ref()) {
                let kind = match stream.kind {
                    StreamKind::General => tr("an amount in the money of the plan's start"),
                    StreamKind::DefinedBenefit => tr("a pension whose amount is its first payment"),
                };
                let survivor = model.survivor_words(stream);
                Text::new(trf("It is {kind}; {survivor}.", &[("kind", kind), ("survivor", &survivor)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        });
        out.intents.extend(intents);
        out.remove_button = remove;
        out.first = drawn.first;
        out.frame = Some(drawn);
    }

    /// The "Add or change an annuity purchase" task screen (#456): first which purchase, each of the current plan's
    /// by the pot it is bought from and then a new one, with Remove for one chosen; then its fields, whose pot it is and
    /// the pot among them; for one chosen, what its income is and what the projection says it did; then the confirm
    /// button, named for what it does, and Cancel.
    fn annuity_page(&mut self, ui: &mut Ui, task: &AnnuityTask, out: &mut Drawn) {
        let words = TaskWords {
            heading: tr("Income: add or change an annuity purchase").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Income"))]),
            confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the annuity purchase") }
                .to_owned(),
        };
        let currency = self.model.currency().to_owned();
        let names = self.model.names();
        let people = self.model.people().to_vec();
        let anchors = anchors_of(&self.model);
        let IncomeScreen { model, buffers, held, frame, focus_choice, purchase, .. } = self;
        let model: &IncomeModel = model;
        let purchase = purchase.as_ref();
        // The purchase as it was chosen: the task closes once its place holds another (#466 review).
        let stored = task.stored().cloned();
        let mut intents = Vec::new();
        let mut remove = None;
        let mut to_pensions = false;
        let drawn = frame.show(ui, &words, |ui| {
            let whole = match &task.problem {
                Some((AnnuityField::Whole, why)) => Some(why.as_str()),
                _ => None,
            };
            task_notices(ui, model, whole);
            // Kept over a link to the pension task with what was typed: why, at the top of the task (#573).
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            // With no pension, nothing can be bought yet: the task says so, and where to add one (rule 15).
            if model.pension_accounts().is_empty() {
                Notice::new(
                    Tone::Warn,
                    tr("The household has no pension pot or retirement account to buy an annuity from. Add one on Assets and debts first.")
                        .to_owned(),
                )
                .show(ui);
                let link = flat::icon_button(tr("Add a pension pot or retirement account on Assets and debts"), flat::ADD)
                    .description(tr("Opens Assets and debts with a new account's form."))
                    .show(ui);
                to_pensions = link.clicks > 0;
            }
            if let Some(which) = which_annuity(ui, model, task, *focus_choice) {
                intents.push(IncomeIntent::ChooseAnnuity(which));
            }
            if let Some(index) = task.which {
                let button = flat::icon_button(tr("Remove the annuity purchase…"), flat::REMOVE)
                    .description(tr("Shows what removing it would change, and asks before anything is removed."))
                    .show(ui);
                remove = Some(button.response.id);
                if button.clicks > 0 {
                    intents.push(IncomeIntent::AskRemove(Item::Annuity(index)));
                }
            }
            let mut cx = Ctx { people: &people, names: &names, buffers, held, anchors: Some(&anchors) };
            let title =
                task.which.map_or_else(|| tr("New annuity purchase").to_owned(), |index| model.purchase_name(index));
            let prefix = annuity_prefix(task);
            let fields = AnnuityFields { prefix: &prefix, title: &title, stored: stored.as_ref(), currency: &currency };
            if let Some(next) = annuity_fields(ui, &mut cx, model, &fields, &task.draft) {
                intents.push(IncomeIntent::EditAnnuity(next));
            }
            // What the purchase chosen is, and what the projection says it did.
            if let Some(annuity) = &stored {
                annuity_summary(ui, model, annuity);
                purchase_outcome(ui, model, purchase);
            }
        });
        out.intents.extend(intents);
        out.remove_button = remove;
        out.to_pensions = to_pensions;
        out.first = drawn.first;
        out.frame = Some(drawn);
    }

    /// The "Add or change a pension income" task screen (#572), drawn by [`pension_task_view::page`].
    fn pension_page(&mut self, ui: &mut Ui, task: &PensionTask, out: &mut Drawn) {
        let names = self.model.names();
        let people = self.model.people().to_vec();
        let anchors = anchors_of(&self.model);
        let IncomeScreen { model, buffers, held, frame, focus_choice, .. } = self;
        let mut cx = Ctx { people: &people, names: &names, buffers, held, anchors: Some(&anchors) };
        let page = pension_task_view::page(ui, model, &mut cx, frame, *focus_choice, task);
        out.intents.extend(page.intents);
        out.remove_button = page.remove;
        out.first = page.frame.first;
        out.frame = Some(page.frame);
        out.to_pensions |= page.to_pots;
    }

    /// Acts on what the task screen's frame was asked in the pass, and on Escape that no control took: a confirm runs
    /// the task's command, a leave closes it, asking first when something was typed (docs/ui-style-guide.md §4).
    fn settle_task(&mut self, ctx: &craft::egui::Context, rtl: bool, shell: &ShellModel, drawn: &mut Drawn) {
        let Some(frame_drawn) = drawn.frame.take() else { return };
        let Some((task, _)) = self.open_task() else { return };
        // A draft edited in this pass counts, as well as the task's: Cancel pressed straight after typing commits the
        // field in the same pass.
        let income = self.model.income_task();
        let annuity = self.model.annuity_task();
        let pension = self.model.pension_task();
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            IncomeIntent::EditIncome(draft) => income.map(|t| t.differs(draft)),
            IncomeIntent::EditAnnuity(draft) => annuity.map(|t| t.differs(draft)),
            IncomeIntent::Pension(PensionIntent::Edit(draft)) => pension.map(|t| t.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| self.task_changed());
        // Another item chosen while something is typed for this one asks first (docs/ui-style-guide.md §4).
        let chosen = drawn.intents.iter().position(|i| {
            matches!(
                i,
                IncomeIntent::ChooseIncome(_)
                    | IncomeIntent::ChooseAnnuity(_)
                    | IncomeIntent::Pension(PensionIntent::Choose(_))
            )
        });
        if typed && let Some(at) = chosen {
            self.switching = Some(drawn.intents.remove(at));
            self.frame.ask_switch(ctx);
        }
        // Escape belongs to a question open over the task, or to the warnings panel while it is open.
        let others = self.model.removal().is_some() || shell.panel();
        let escaped = !others && self.frame.escape(ctx, rtl);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => drawn.intents.push(match task {
                Task::Income => IncomeIntent::ConfirmIncome,
                Task::Annuity => IncomeIntent::ConfirmAnnuity,
                Task::Pension => IncomeIntent::Pension(PensionIntent::Confirm),
            }),
            Some(TaskEnd::Leave) => drawn.intents.push(match task {
                Task::Income => IncomeIntent::CloseIncomeTask,
                Task::Annuity => IncomeIntent::CloseAnnuityTask,
                Task::Pension => IncomeIntent::Pension(PensionIntent::Close),
            }),
            Some(TaskEnd::Switch) => {
                if let Some(choose) = self.switching.take() {
                    drawn.intents.push(choose);
                }
            }
            // The choice is put back: it was never changed, and it takes the focus again.
            Some(TaskEnd::Stay) => {
                self.switching = None;
                self.focus_choice = true;
            }
            None => {}
        }
    }

    /// What opening, confirming or closing a task leaves for the view: an opened task's heading takes the focus and its
    /// fields show its draft; a closed one gives the focus back to its tile; a refused confirm says each problem beside
    /// its field.
    fn after_task(&mut self, before: Option<(Task, String)>, opened: bool, confirmed: bool) {
        let now = self.open_task();
        let forget = |screen: &mut IncomeScreen, prefix: &str| {
            screen.buffers.forget(prefix);
            screen.held.retain(|key, _| !key.starts_with(prefix));
        };
        if opened && now.is_some() {
            self.frame.open();
        }
        match (&before, &now) {
            // Closed: confirmed, removed or left. Its tile takes the focus back.
            (Some((task, was)), None) => {
                forget(self, was);
                self.focus_back = Some(Back::Tile(*task));
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some((_, was)), Some((_, prefix))) if opened && was == prefix && self.task_changed() => {}
            // Opened, or another item chosen: the fields show the draft, not what was typed for the one before.
            (was, Some((_, prefix))) if was.as_ref().map(|(_, w)| w) != Some(prefix) || opened => {
                if let Some((_, was)) = was {
                    forget(self, was);
                }
                forget(self, prefix);
            }
            _ => {}
        }
        if !confirmed {
            return;
        }
        if let Some(task) = self.model.income_task().cloned()
            && let Some((field, why)) = &task.problem
        {
            let prefix = task_prefix(&task);
            match field {
                TaskField::Name => self.buffers.alert(&field_key(&prefix, 1), why.clone()),
                TaskField::Amount => self.buffers.alert(&field_key(&prefix, 2), why.clone()),
                TaskField::Whole => {}
            }
        }
        if let Some(task) = self.model.annuity_task().cloned()
            && let Some((field, why)) = &task.problem
        {
            let prefix = annuity_prefix(&task);
            let key = match field {
                AnnuityField::Amount => Some(field_key(&prefix, if task.draft.share { 2 } else { 3 })),
                AnnuityField::Rate => Some(field_key(&prefix, 4)),
                AnnuityField::Rise => Some(field_key(&prefix, 5)),
                AnnuityField::Share => Some(field_key(&prefix, 6)),
                AnnuityField::Whole => None,
            };
            if let Some(key) = key {
                self.buffers.alert(&key, why.clone());
            }
        }
        // The pension task's name, and a fixed yearly amount's amount, each beside its field; who it is paid to is said
        // beside its choice as the task is drawn, and each unanswered decision beside it.
        if let Some(task) = self.model.pension_task().cloned()
            && let Some((field, why)) = &task.problem
        {
            let prefix = pension_task_view::prefix(&task);
            let key = match (field, &task.draft) {
                (PensionField::Name, _) => Some(field_key(&prefix, 1)),
                (PensionField::Amount, PensionDraft::Fixed(_)) => Some(field_key(&prefix, 2)),
                _ => None,
            };
            if let Some(key) = key {
                self.buffers.alert(&key, why.clone());
            }
        }
    }

    /// The timeline, and its first control: the choice of view, when the hub offers it.
    fn timeline(&mut self, ui: &mut Ui, out: &mut Drawn) -> Option<Id> {
        let heading = trf("When each starts and stops, in {scenario}", &[("scenario", &self.model.scenario_name())]);
        match self.model.timeline() {
            None => {
                Text::new(tr("The household has no scenario, so no timeline can be worked out.")).show(ui);
                None
            }
            Some(Err(why)) => {
                outline::heading(ui, heading);
                output_choice(ui, self.offers_views().then_some(self.output()), out);
                Notice::new(Tone::Warn, why.clone()).show(ui);
                out.output_choice
            }
            Some(Ok(timeline)) => {
                // What working out the dates warned of: shown here, where the dates are (C8, rule 15).
                let warnings: Vec<_> =
                    timeline.warnings.iter().map(|w| warning_text(w, &self.warning_context)).collect();
                let rows = self.model.timeline_rows();
                let model = &self.model;
                let said: Vec<String> = warnings.iter().map(|w| w.line()).collect();
                // The warnings, the undated items and what the chart leaves out are the chart's own: in its panel, in
                // the fold under it, so the tiles are seen without scrolling (ui-style-guide §2).
                let undated = model.undated();
                let notes = ChartNotes::Folded { warnings: &said, undated: &undated };
                let shown = self.offers_views().then_some(self.output());
                let head = |ui: &mut Ui| output_choice(ui, shown, out);
                let key = field_key(NEW, 0);
                let first = timeline_chart_headed(ui, &key, (&heading, &rows), &mut self.buffers, notes, head, |ui| {
                    if !warnings.is_empty() {
                        let count = u64::try_from(warnings.len()).unwrap_or(u64::MAX);
                        // A plain line: the fold's own heading is the outline's level here.
                        Text::new(trn(count, "{n} warning about these dates", "{n} warnings about these dates"))
                            .show(ui);
                        for warning in &warnings {
                            crate::sentences::notice(warning).show(ui);
                        }
                    }
                    for line in &undated {
                        Text::new(line.clone()).shade(Shade::Muted).show(ui);
                    }
                    Text::new(tr(
                        "What is paid to a person stops at their death on this chart; a survivor's share, where one is paid, is not shown.",
                    ))
                    .shade(Shade::Muted)
                    .show(ui);
                });
                out.output_choice.or(first)
            }
        }
    }

    /// The income by year (#539, epic #533 I1, R8): each source's income in each tax year piled a bar a tax year, the
    /// year's spending and tax as a line over the bars, from the shell's Cash flow run `run`, as Expenses reads it. The
    /// layer switches, the years shown and each person's age under the axis (#535, #536). How far the run has gone, or
    /// a cancelled or failed run with the way to run again, in its panel. Its first control: the choice of view.
    fn by_year(&mut self, ui: &mut Ui, run: Option<&CashFlowRun>, out: &mut Drawn) -> Option<Id> {
        let landed = run.and_then(CashFlowRun::landed);
        let what_if = match landed {
            Some(landed) => landed.what_if.is_some(),
            None => self.model.reading().is_some_and(|r| r.what_if.is_some()),
        };
        let plan = trf("{plan} ({source})", &[("plan", &self.model.scenario_name()), ("source", source(what_if))]);
        let heading = match landed {
            Some(landed) => {
                trf("Income by tax year in {plan}, {basis}", &[("plan", &plan), ("basis", basis(landed.output.real))])
            }
            None => trf("Income by tax year in {plan}", &[("plan", &plan)]),
        };
        let shown = Some(Output::ByYear);
        let failed = |message: &str, code: &str| {
            trf(
                "The plan's income could not be worked out: {message} ({code})",
                &[("message", message), ("code", code)],
            )
        };
        let words = RunWords {
            progress: tr("Income chart progress"),
            cancelled: tr("The run was cancelled, so there is no income to chart."),
            failed: &failed,
        };
        let Some(landed) = landed else {
            Panel::new(heading).show(ui, |ui| {
                output_choice(ui, shown, out);
                if let Some(run) = run {
                    out.run_again = chart_run_status(ui, run, &words);
                }
            });
            return out.output_choice;
        };
        let yearly = self.model.income_by_year(landed);
        let warnings: Vec<Said> =
            run.map(|run| said_warnings(run.warnings(), &self.warning_context)).unwrap_or_default();
        // An income merged with an event's is a warning of the chart's own: counted outside the fold with the run's.
        let said: Vec<String> = warnings.iter().map(Said::line).chain(yearly.merged.iter().cloned()).collect();
        let count = about_count(&said, &[]);
        let ranges = {
            let starts: Vec<&str> = landed.years.iter().map(|y| y.start.as_str()).collect();
            let household = self.model.reading().map(|r| &r.household);
            plan_ranges(household, &landed.output.scenario.id, &starts)
        };
        let ages: Vec<AxisRow<'_>> =
            yearly.ages.iter().map(|(person, ages)| AxisRow { label: person, values: ages }).collect();
        let line_name = tr("Spending and tax");
        let chart = SeriesChart {
            heading: &heading,
            labels: &yearly.labels,
            series: &yearly.series,
            kind: ChartKind::Stacked,
            currency: self.model.currency(),
            shares: false,
            point: tr("Tax year on the income chart"),
            parts: ChartParts {
                line: Some(Overline::Series(Series { label: line_name, values: &yearly.outgoings })),
                ages: &ages,
                controls: Some(ChartControls { ranges: &ranges, kept: None, lead: None }),
                ..ChartParts::default()
            },
        };
        let notes = ChartNotes::Headlined { warnings: &said, undated: &[], says_empty: false };
        let mut run_again = false;
        let head = |ui: &mut Ui| {
            output_choice(ui, shown, out);
            if let Some(run) = run {
                run_again = chart_run_status(ui, run, &words);
            }
            if let Some(count) = &count {
                Notice::new(Tone::Warn, count.clone()).show(ui);
            }
        };
        series_chart_headed(ui, BY_YEAR, &chart, &mut self.buffers, notes, head, |ui, _| {
            if !warnings.is_empty() {
                let count = u64::try_from(warnings.len()).unwrap_or(u64::MAX);
                // A plain line: the fold's own heading is the outline's level here.
                Text::new(trn(count, "{n} warning from the projection", "{n} warnings from the projection")).show(ui);
                for warning in &warnings {
                    crate::sentences::notice(warning).show(ui);
                }
            }
            Text::new(tr(
                "These are the projection's own figures, on its single path at the scenario's own assumptions: each income, entitlement and annuity as it is paid, a survivor's share after a death, and income an event brings in. Money taken out of accounts is not income here: Cash flow shows it. The line is the year's spending and its tax. The gap between the bars and the line is not all saving or drawing down: it also holds your own pension contributions and any charges for taking money from a pension early, which the line leaves out. Cash flow shows each year in full.",
            ))
            .shade(Shade::Muted)
            .show(ui);
            for line in &yearly.merged {
                Notice::new(Tone::Warn, line.clone()).show(ui);
            }
            figures_and_disclaimer(ui, &landed.output.figures, &landed.output.disclaimer);
        });
        out.run_again |= run_again;
        out.output_choice
    }
}

/// The key the income by year's view (its slider, its table, its layers and range) is kept under.
const BY_YEAR: &str = "retirecraft.income.by_year";

/// The choice of the output's view, `shown`, while the hub offers one, in the output's panel under its title: what was
/// chosen and the choice's id go into `out`. `None` draws nothing: the hub offers no choice.
fn output_choice(ui: &mut Ui, shown: Option<Output>, out: &mut Drawn) {
    let Some(shown) = shown else { return };
    let entries = vec![
        Entry::new(Output::Timeline, tr("When each starts and stops")),
        Entry::new(Output::ByYear, tr("Income by year")),
    ];
    let (picked, id) = choice_at(ui, tr("View"), shown, &entries);
    out.output = picked.or(out.output);
    out.output_choice = id.or(out.output_choice);
}

/// What a purchase's income is, in a sentence: how it rises, what continues after the owner's death, and any
/// guaranteed period.
fn annuity_summary(ui: &mut Ui, model: &IncomeModel, annuity: &AnnuityItem) {
    let survivor = match &annuity.survivor {
        Some((who, share)) => trf(
            "{share} continues to {person} after the owner's death",
            &[("share", &rate(*share)), ("person", &model.person_name(who))],
        ),
        None => tr("nothing continues after the owner's death").to_owned(),
    };
    let guarantee = match annuity.guarantee_years {
        Some(years) => trn(u64::from(years), "paid for at least {n} year", "paid for at least {n} years"),
        None => tr("no guaranteed period").to_owned(),
    };
    Text::new(trf(
        "Its income is {escalation}; {survivor}; {guarantee}.",
        &[
            ("escalation", &IncomeModel::escalation_text(annuity.escalation)),
            ("survivor", &survivor),
            ("guarantee", &guarantee),
        ],
    ))
    .shade(Shade::Muted)
    .show(ui);
}

/// What the projection says the purchase chosen did (#203): the pot before, what it used, the pot after and the income
/// it buys, in nominal money. While a newer run goes, the last result stays, muted, under "Updating…" (C3).
fn purchase_outcome(ui: &mut Ui, model: &IncomeModel, purchase: Option<&(PurchaseOutcome, bool)>) {
    outline::inner_heading(ui, tr("In the projection"));
    let Some((outcome, updating)) = purchase else { return };
    if *updating {
        Text::new(tr("Updating…")).shade(Shade::Muted).show(ui);
    }
    match outcome {
        PurchaseOutcome::Waiting => {
            Text::new(tr("Working out what the purchase does…")).shade(Shade::Muted).show(ui);
        }
        PurchaseOutcome::Failed(why) => {
            Notice::new(Tone::Warn, why.clone()).show(ui);
        }
        PurchaseOutcome::NotMade => {
            Notice::new(
                Tone::Warn,
                tr("The projection makes no purchase here. A refused purchase is named in the warnings; one whose amount comes to nothing is not.")
                    .to_owned(),
            )
            .show(ui);
        }
        PurchaseOutcome::Made(row) => {
            for line in model.purchase_lines(row) {
                let text = Text::new(line);
                if *updating {
                    text.shade(Shade::Muted).show(ui)
                } else {
                    text.show(ui)
                };
            }
        }
    }
}

/// The notices at the top of a task: what was read of the household, a refusal of the command, and `whole`, a problem
/// with the task as a whole. A problem with a field is said beside it.
pub(super) fn task_notices(ui: &mut Ui, model: &IncomeModel, whole: Option<&str>) {
    if let Some(reading) = model.reading() {
        reading_notices(ui, reading);
    }
    if let Some(problem) = model.problem() {
        Notice::new(Tone::Warn, problem.to_owned()).show(ui);
    }
    if let Some(why) = whole {
        Notice::new(Tone::Warn, why.to_owned()).show(ui);
    }
}

/// The annuity task's first question: which of the current plan's purchases it changes, each by the pot it is bought
/// from, with how much it uses and when, or a new one. One Tab stop. The purchase chosen, when the choice changed.
fn which_annuity(ui: &mut Ui, model: &IncomeModel, task: &AnnuityTask, focus: bool) -> Option<Option<usize>> {
    let label = trf("Which annuity purchase in {scenario}", &[("scenario", &model.scenario_name())]);
    // The name says the pot and when, with its place among any of the same name, so no two radios share a name (#466
    // review); the detail says what it uses.
    let items: Vec<WhichItem<usize>> = model
        .annuities()
        .iter()
        .enumerate()
        .map(|(index, annuity)| WhichItem {
            key: index,
            name: model.purchase_name(index),
            detail: model.annuity_amount_text(annuity.amount),
        })
        .collect();
    which_item(ui, &label, &items, true, &task.which, focus, None)
}

/// What the annuity task's fields are drawn with besides the draft: the key prefix, the group's title, the purchase as
/// it was chosen (`None` for a new one) and the household's currency.
#[derive(Clone, Copy)]
struct AnnuityFields<'a> {
    prefix: &'a str,
    title: &'a str,
    stored: Option<&'a AnnuityItem>,
    currency: &'a str,
}

/// The owner choices of an annuity purchase: each person, and `current` when it is not among them.
fn annuity_owner_entries(model: &IncomeModel, current: Option<&str>) -> Vec<Entry<Option<String>>> {
    let mut entries: Vec<Entry<Option<String>>> =
        model.people().iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect();
    if !entries.iter().any(|e| e.value().is_some_and(|v| v.as_deref() == current)) {
        let name = current.map_or_else(|| tr("No one chosen").to_owned(), |id| model.person_name(id));
        entries.push(Entry::new(current.map(str::to_owned), name));
    }
    entries
}

/// An annuity purchase's fields, as its task holds them, under a group named `title`: whose pot it is, the pot, when it
/// is bought, how much of the pot it uses, its rate, how its income rises, who it continues to after the owner's death
/// and the share, and its guaranteed period; then, folded, whether any tax-free share is taken first (#429 row 42).
/// Each is keyed under `fields.prefix`. The new draft when a field committed.
fn annuity_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    model: &IncomeModel,
    fields: &AnnuityFields<'_>,
    draft: &AnnuityDraft,
) -> Option<AnnuityDraft> {
    let AnnuityFields { prefix, title, stored, currency } = *fields;
    let owners = annuity_owner_entries(model, draft.owner.as_deref());
    let pensions = pension_entries(model, draft.owner.as_deref(), draft.from.as_deref());
    let heirs = heir_entries(model, draft.owner.as_deref(), draft.survivor.as_deref());
    let next = form(ui, outline::SUBSECTION_LEVEL, title, |ui| {
        let mut next = draft.clone();
        if let Some(owner) = choice(ui, tr("Belongs to"), draft.owner.clone(), &owners) {
            // The pots offered are the new owner's: the first of theirs is chosen. A purchase bought at the old owner's
            // retirement is bought at the new owner's, and their income doesn't continue to themselves.
            next.from =
                model.pension_accounts().into_iter().find(|a| Some(&a.owner) == owner.as_ref()).map(|a| a.id.clone());
            if let (Boundary::AtRetirement(was), Some(now)) = (&draft.when, &owner)
                && Some(was) == draft.owner.as_ref()
            {
                next.when = Boundary::AtRetirement(now.clone());
            }
            if next.survivor.is_some() && next.survivor == owner {
                next.survivor = None;
                next.survivor_share = None;
            }
            next.owner = owner;
        }
        if let Some(from) = choice(ui, tr("Bought from"), next.from.clone(), &pensions) {
            next.from = from;
        }
        if let Some(when) = boundary_field(ui, cx, tr("When bought"), &field_key(prefix, 1), &draft.when) {
            next.when = when;
        }
        if let Some(share) = choice(ui, tr("Uses"), draft.share, &share_entries()) {
            next.share = share;
            // Switched back to what the purchase chosen uses, its value comes back; otherwise it is typed afresh.
            next.amount = match stored.map(|a| a.amount) {
                Some(AnnuityAmount::Share(v)) if share => Some(v),
                Some(AnnuityAmount::Fixed(v)) if !share => Some(v),
                _ => None,
            };
        }
        let amount_key = field_key(prefix, if draft.share { 2 } else { 3 });
        let input = if draft.share {
            NumberInput::new(tr("Share of the pot"), &amount_key, draft.amount, Number::Percent)
                .range(Some(0.0), Some(1.0))
        } else {
            NumberInput::new(tr("Amount used"), &amount_key, draft.amount, Number::Money(currency))
                .range(Some(0.0), None)
        };
        if let Some(amount) = number_field(ui, cx.buffers, input) {
            next.amount = amount;
        }
        let rate_key = field_key(prefix, 4);
        let input = NumberInput::new(tr("Annuity rate"), &rate_key, draft.rate, Number::Percent)
            .range(Some(0.0), Some(1.0))
            .help(tr("The yearly income each unit of money used buys, from a quote."));
        if let Some(rate) = number_field(ui, cx.buffers, input) {
            next.rate = rate;
        }
        if let Some(kind) = choice(ui, tr("Income rises"), draft.escalation, &escalation_entries()) {
            next.escalation = kind;
        }
        if draft.escalation == EscalationKind::Fixed {
            let key = field_key(prefix, 5);
            let input = NumberInput::new(tr("Yearly rise of the income"), &key, draft.escalation_rate, Number::Percent)
                .range(Some(-1.0), Some(1.0));
            if let Some(rate) = number_field(ui, cx.buffers, input) {
                next.escalation_rate = rate;
            }
        }
        if let Some(survivor) = choice(ui, tr("Continues after the owner's death to"), draft.survivor.clone(), &heirs) {
            next.survivor = survivor;
        }
        if draft.survivor.is_some() {
            let key = field_key(prefix, 6);
            let input = NumberInput::new(tr("Share that continues"), &key, draft.survivor_share, Number::Percent)
                .range(Some(0.0), Some(1.0));
            if let Some(share) = number_field(ui, cx.buffers, input) {
                next.survivor_share = share;
            }
        }
        if let Some(years) = guarantee_field(ui, cx.buffers, &field_key(prefix, 7), draft.guarantee_years) {
            next.guarantee_years = years;
        }
        // Only where the pack has a tax-free share to take; a stored purchase keeps its own value (#626).
        if model.annuity_tax_free_share()
            && let Some(first) = tax_free_fold(
                ui,
                cx.buffers,
                (&field_key(prefix, 8), tr("Advanced: tax-free share")),
                draft.tax_free_first,
            )
        {
            next.tax_free_first = first;
        }
        Some(next)
    });
    next.filter(|next| next != draft)
}

/// The task's first question (docs/ui-style-guide.md §4): which of the current plan's incomes it changes, each by its
/// name with its yearly amount, or a new one. One Tab stop, whose arrows move between the choices. A pension paying a
/// fixed yearly amount is not among them: it is changed in its own task (#572). The income chosen, when the choice
/// changed.
fn which_income(ui: &mut Ui, model: &IncomeModel, task: &IncomeTask, focus: bool) -> Option<Option<String>> {
    let label = trf("Which income in {scenario}", &[("scenario", &model.scenario_name())]);
    let currency = model.currency();
    let items: Vec<WhichItem<String>> = model
        .income_streams()
        .iter()
        .map(|stream| WhichItem {
            key: stream.id.clone(),
            name: stream.name.clone(),
            detail: trf("{amount} a year", &[("amount", &money(currency, stream.annual_amount, Style::NoMinor))]),
        })
        .collect();
    which_item(ui, &label, &items, true, &task.which, focus, None)
}

/// An income's fields, as its task holds them (docs/ui-style-guide.md §4), under a group named `title`: those of
/// [`stream_body`], for an income. The new draft when a field committed.
fn stream_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    title: &str,
    draft: &StreamDraft,
    currency: &str,
) -> Option<StreamDraft> {
    let next = form(ui, outline::SUBSECTION_LEVEL, title, |ui| {
        Some(stream_body(ui, cx, prefix, draft, currency, StreamUse::Income))
    });
    next.filter(|next| next != draft)
}

/// What a stream's fields are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StreamUse<'a> {
    /// An income of "Add or change an income": whose it is, the household's among the choices, and how it is taxed.
    Income,
    /// A pension paying a fixed yearly amount, of "Add or change a pension income" (#572): who it is paid to, one of the
    /// household's people, with `alert` said beside it. It is taxed as a defined-benefit pension, so that is not asked.
    Pension {
        /// A problem with who it is paid to.
        alert: Option<&'a str>,
        /// The name of who it is paid to now ([`IncomeModel::person_name`]), for one who is not among the people.
        paid_to: &'a str,
    },
}

/// Who a pension paying a fixed yearly amount can be paid to: each person, and "No one chosen" while no one is. One
/// paid to someone who is not among the people is named by `current_name`, the model's name for them, as the pack's
/// kind's choice of who it is paid to names them.
fn paid_to_entries(people: &[PersonRow], current: Option<&str>, current_name: &str) -> Vec<Entry<Option<String>>> {
    let mut entries: Vec<Entry<Option<String>>> =
        people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect();
    if !people.iter().any(|p| Some(p.id.as_str()) == current) {
        let name = if current.is_some() { current_name.to_owned() } else { tr("No one chosen").to_owned() };
        entries.push(Entry::new(current.map(str::to_owned), name));
    }
    entries
}

/// A stream's fields, keyed under `prefix`: its name, whose it is (for a pension, who it is paid to), its yearly
/// amount, when it starts and ends, how it rises and, for an income, how it is taxed; then, folded, what the amount
/// stands for and the share that continues after the owner's death (#429 rows 39 and 40, #432). The draft with what
/// was committed.
pub(super) fn stream_body(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    draft: &StreamDraft,
    currency: &str,
    use_: StreamUse<'_>,
) -> StreamDraft {
    {
        let mut next = draft.clone();
        if let Some(name) = text_field(ui, tr("Name"), cx.buffers, &field_key(prefix, 1), &draft.name) {
            next.name = name;
        }
        let owner = match use_ {
            StreamUse::Income => choice(ui, tr("Belongs to"), draft.owner.clone(), &owner_entries(cx.people)),
            StreamUse::Pension { alert, paid_to } => {
                let entries = paid_to_entries(cx.people, draft.owner.as_deref(), paid_to);
                let alert = alert.map(str::to_owned);
                choice_alerted(ui, tr("Paid to"), draft.owner.clone(), &entries, alert.as_ref()).0
            }
        };
        if let Some(owner) = owner {
            // A share continues only after the death of the one person the income belongs to.
            if owner.is_none() {
                next.survivor = None;
            }
            next.owner = owner;
        }
        let amount_key = field_key(prefix, 2);
        let input = NumberInput::new(tr("Yearly amount"), &amount_key, draft.amount, Number::Money(currency))
            .range(Some(0.0), None)
            .help(amount_help(draft.kind));
        if let Some(amount) = number_field(ui, cx.buffers, input) {
            next.amount = amount;
        }
        if let Some(start) = boundary_field(ui, cx, tr("Starts"), &field_key(prefix, 3), &draft.start) {
            next.start = start;
        }
        if let Some(end) = boundary_field(ui, cx, tr("Ends"), &field_key(prefix, 4), &draft.end) {
            next.end = end;
        }
        if let Some(growth) = growth_field(ui, cx, &field_key(prefix, 5), &draft.growth) {
            next.growth = growth;
        }
        if use_ == StreamUse::Income
            && let Some(character) =
                choice(ui, tr("Taxed as"), draft.character.clone(), &character_entries(&draft.character))
        {
            next.character = character;
        }
        let share_key = field_key(prefix, 6);
        let owner = next.owner.clone();
        let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
            let mut edited = false;
            if let Some(kind) = choice(ui, tr("Amount is"), draft.kind, &kind_entries()) {
                next.kind = kind;
                edited = true;
            }
            if let Some(share) = stream_survivor_field(ui, buffers, &share_key, owner.as_deref(), draft.survivor) {
                next.survivor = share;
                edited = true;
            }
            edited.then(|| next.kind != StreamKind::General || next.survivor.is_some())
        };
        let questions = Questions {
            valued: draft.kind != StreamKind::General || draft.survivor.is_some(),
            alerts: vec![share_key.clone()],
            body: &mut body,
        };
        let fold = match use_ {
            StreamUse::Income => tr("Advanced: about this income"),
            StreamUse::Pension { .. } => tr("Advanced: about this pension income"),
        };
        questions_fold(ui, &field_key(prefix, 7), fold, questions, cx.buffers);
        next
    }
}

/// What a stream's yearly amount is in, as its field's help says, by what the amount stands for.
fn amount_help(kind: StreamKind) -> &'static str {
    match kind {
        StreamKind::General => tr("In the money of the plan's start."),
        StreamKind::DefinedBenefit => tr("The first payment, in the money of the month it is paid."),
    }
}
