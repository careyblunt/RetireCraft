//! The Income screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`IncomeModel`] and turns what the user
//! does into [`IncomeIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.
//!
//! The screen is a hub (docs/ui-style-guide.md §2, #455): the timeline, then the task tiles. "Add or change an income"
//! and "Add or change an annuity purchase" (#456) each open their task screen in the hub's place ([`TaskFrame`]); the
//! people and the entitlements keep their sections under the tiles until their own issues move them (#457, #458).

use super::common::{Names, boundary_words, warning_context, warning_text};
use super::data::{
    AnnuityItem, Birth, Boundary, EntitlementItem, EventEdge, Growth, IncomeCharacter, PersonRow, StreamKind,
    TimelineItem, Who,
};
use super::events_view::Anchors;
use super::fields::{
    Buffers, ChartNotes, Folded, Number, NumberInput, Questions, choice, day_field, field_key, form, month_field,
    number_field, pack_form, pack_form_with, questions_fold, reading_notices, removal_question, required_text_field,
    text_field, text_field_at, timeline_chart,
};
use super::income::{
    AnnuityDraft, AnnuityField, AnnuityTask, EntitlementDraft, EscalationKind, IncomeIntent, IncomeModel, IncomeTask,
    Item, NewItem, PersonDraft, PurchaseOutcome, StreamDraft, TaskField, character_words,
};
use super::needs::AddForm;
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskTile, TaskWords, TileStatus, tile_grid};
use crate::flat::{self, flat};
use crate::format::{date_text, money, month_text, rate};
use crate::i18n::{tr, trf, trn};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::behavior::IconId;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::buttons::ToggleButton;
use craft::ui::choice::{Checkbox, Radio, RadioGroup};
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::focus::{self, FocusRequest, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use retirecraft_money::Style;
use retirecraft_ops::edit::REMOVE_PERSON;
use retirecraft_ops::scenarios::{REMOVE_STREAM, SET_ANNUITY_PURCHASES};
use serde_json::Value;
use std::collections::BTreeMap;

/// The Income screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct IncomeScreen {
    /// The view model.
    pub model: IncomeModel,
    buffers: Buffers,
    /// The add form open now, whose add button the focus goes back to when it closes.
    adding: Option<Adding>,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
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
}

/// The icon of the "Add or change an income" tile: the rail's Income icon.
const INCOME_ICON: IconId = IconId::new("layers");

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

/// Which add form is open, or which collection a removal is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Adding {
    Person,
    Entitlement,
    Stream,
    Annuity,
}

impl Adding {
    /// The collection the removal `op` removes from.
    fn of_removal(op: &str) -> Adding {
        match op {
            REMOVE_PERSON => Adding::Person,
            REMOVE_STREAM => Adding::Stream,
            SET_ANNUITY_PURCHASES => Adding::Annuity,
            _ => Adding::Entitlement,
        }
    }

    /// The title of the question that asks before removing from this collection.
    fn removal_title(self) -> &'static str {
        match self {
            Adding::Person => tr("Remove the person"),
            Adding::Entitlement => tr("Remove the entitlement"),
            Adding::Stream => tr("Remove the income"),
            Adding::Annuity => tr("Remove the annuity purchase"),
        }
    }
}

/// The control the focus goes back to when a question or a form closes, or goes to when a form opens (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the item shown, or, when that item is gone, the add button of its collection.
    Remove(Adding),
    /// The add button of a form.
    Add(Adding),
    /// The first field of the add form that has just opened.
    Form,
    /// The button of the tile whose task has just closed (docs/ui-style-guide.md §4).
    Tile(Task),
}

/// A choice made that waits for its value. The Spending screen's expense fields share it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// A date switched to a month or to an age, waiting for it.
    Boundary(Pick),
    /// A rise switched to a fixed yearly rate, waiting for the rate.
    FixedRate,
}

/// What a date in a plan is, as its field offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    PlanStart,
    PlanEnd,
    Date,
    Retirement(String),
    Death(String),
    Age(String),
    /// Months before a person's death.
    BeforeDeath(String),
    /// A milestone the pack sets for a person: the person and the code.
    Milestone(String, String),
    /// When a debt is cleared.
    DebtCleared(String),
    /// Months from an event's start or end.
    Event(String, EventEdge),
    /// A kind of date this screen shows but can't set.
    Other,
}

impl Pick {
    /// What `boundary` is.
    fn of(boundary: &Boundary) -> Pick {
        match boundary {
            Boundary::PlanStart => Pick::PlanStart,
            Boundary::PlanEnd => Pick::PlanEnd,
            Boundary::Date(_) => Pick::Date,
            Boundary::AtRetirement(who) => Pick::Retirement(who.clone()),
            Boundary::AtDeath(who) => Pick::Death(who.clone()),
            Boundary::AtAge(Who::Person(who), _) => Pick::Age(who.clone()),
            Boundary::BeforeDeath { who, .. } => Pick::BeforeDeath(who.clone()),
            Boundary::Milestone { who, code } => Pick::Milestone(who.clone(), code.clone()),
            Boundary::DebtCleared(debt) => Pick::DebtCleared(debt.clone()),
            Boundary::Event { id, edge, .. } => Pick::Event(id.clone(), *edge),
            Boundary::AtAge(Who::Dependant(_), _) => Pick::Other,
        }
    }

    /// Whether this is a date anchored to a death before it, a milestone, a debt or an event: one a field offers only
    /// with the names of what it can be anchored to.
    fn anchored(&self) -> bool {
        matches!(self, Pick::BeforeDeath(_) | Pick::Milestone(..) | Pick::DebtCleared(_) | Pick::Event(..))
    }

    /// The boundary a pick that needs no value is.
    fn whole(&self) -> Option<Boundary> {
        match self {
            Pick::PlanStart => Some(Boundary::PlanStart),
            Pick::PlanEnd => Some(Boundary::PlanEnd),
            Pick::Retirement(who) => Some(Boundary::AtRetirement(who.clone())),
            Pick::Death(who) => Some(Boundary::AtDeath(who.clone())),
            Pick::Milestone(who, code) => Some(Boundary::Milestone { who: who.clone(), code: code.clone() }),
            Pick::DebtCleared(debt) => Some(Boundary::DebtCleared(debt.clone())),
            Pick::Date | Pick::Age(_) | Pick::BeforeDeath(_) | Pick::Event(..) | Pick::Other => None,
        }
    }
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
    add_person: Option<Id>,
    add_entitlement: Option<Id>,
    remove_button: Option<Id>,
    /// The list button of the person shown.
    person_shown: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
    /// The screen's first control.
    first: Option<Id>,
    /// The button of the "Add or change an income" tile.
    tile: Option<Id>,
    /// The button of the "Add or change an annuity purchase" tile.
    annuity_tile: Option<Id>,
    /// What the task screen's frame drew and was asked, while the task is open.
    frame: Option<FrameDrawn>,
}

impl Drawn {
    /// The add button of `collection`, as this pass drew it.
    fn add_button(&self, collection: Adding) -> Option<Id> {
        match collection {
            Adding::Person => self.add_person,
            Adding::Entitlement => self.add_entitlement,
            // An income and an annuity purchase are added in their tasks, which their tiles open.
            Adding::Stream => self.tile,
            Adding::Annuity => self.annuity_tile,
        }
    }

    /// The button of `task`'s tile, as this pass drew it.
    fn tile_of(&self, task: Task) -> Option<Id> {
        match task {
            Task::Income => self.tile,
            Task::Annuity => self.annuity_tile,
        }
    }
}

/// The key prefix of the new item forms' fields.
const NEW: &str = "+";

/// What the fields of a form need besides the item: the household's people and their names, the buffers and the
/// choices held.
pub(super) struct Ctx<'a> {
    pub(super) people: &'a [PersonRow],
    pub(super) names: &'a BTreeMap<String, String>,
    pub(super) buffers: &'a mut Buffers,
    pub(super) held: &'a mut BTreeMap<String, Held>,
    /// What a date can be anchored to besides the plan and the people: months before a death, the pack's milestones,
    /// debts cleared and events. `None` where the screen doesn't offer them: such a date is then shown in words.
    pub(super) anchors: Option<&'a Anchors>,
}

/// A date in a plan, labelled `label`: the start or the end of the plan, a month, or a person's retirement, age or
/// death. Where the screen gives `cx.anchors`, also months before a person's death, a milestone the pack sets, a debt
/// cleared, or months from an event's start or end. A switch to a date that needs a value is held until it is typed. A
/// kind of date the field can't set is shown in words. The new date when one is complete.
pub(super) fn boundary_field(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    label: &str,
    key: &str,
    current: &Boundary,
) -> Option<Boundary> {
    let set = Pick::of(current);
    let held = |held: &BTreeMap<String, Held>| match held.get(key) {
        Some(Held::Boundary(pick)) => pick.clone(),
        _ => set.clone(),
    };
    let shown = held(cx.held);
    let mut entries =
        vec![Entry::new(Pick::PlanStart, tr("The start of the plan")), Entry::new(Pick::Date, tr("A month"))];
    for person in cx.people {
        let name = person.name.as_str();
        let retires = trf("{person}'s retirement", &[("person", name)]);
        entries.push(Entry::new(Pick::Retirement(person.id.clone()), retires));
        entries.push(Entry::new(Pick::Age(person.id.clone()), trf("{person} at an age", &[("person", name)])));
        entries.push(Entry::new(Pick::Death(person.id.clone()), trf("{person}'s death", &[("person", name)])));
        if cx.anchors.is_some() {
            let before = trf("Months before {person}'s death", &[("person", name)]);
            entries.push(Entry::new(Pick::BeforeDeath(person.id.clone()), before));
        }
    }
    if let Some(anchors) = cx.anchors {
        for ((who, code), words) in &anchors.milestones {
            entries.push(Entry::new(Pick::Milestone(who.clone(), code.clone()), words.clone()));
        }
        for (id, name) in &anchors.debts {
            entries.push(Entry::new(Pick::DebtCleared(id.clone()), trf("When {debt} is cleared", &[("debt", name)])));
        }
        for (id, name) in &anchors.events {
            let from_start = trf("Months from the start of {event}", &[("event", name)]);
            entries.push(Entry::new(Pick::Event(id.clone(), EventEdge::Start), from_start));
            if anchors.open_events.contains(id) {
                continue;
            }
            let from_end = trf("Months from the end of {event}", &[("event", name)]);
            entries.push(Entry::new(Pick::Event(id.clone(), EventEdge::End), from_end));
        }
    }
    entries.push(Entry::new(Pick::PlanEnd, tr("The end of the plan")));
    // A date set to what the household no longer offers, or that this field can't set, is still shown, in words.
    if !entries.iter().any(|e| e.value() == Some(&set)) {
        let names = match cx.anchors {
            Some(anchors) => anchors.names.clone(),
            None => Names::with_people(cx.names.clone()),
        };
        entries.push(Entry::new(set.clone(), boundary_words(current, &names)));
    }
    // Without the anchors the field can show such a date but not set one.
    let settable = |pick: &Pick| *pick != Pick::Other && (cx.anchors.is_some() || !pick.anchored());
    let mut out = None;
    if let Some(picked) = choice(ui, label, shown.clone(), &entries)
        && picked != shown
    {
        cx.held.remove(key);
        match picked.whole() {
            Some(boundary) => out = Some(boundary),
            None if picked != set && settable(&picked) => {
                cx.held.insert(key.to_owned(), Held::Boundary(picked));
            }
            None => {}
        }
    }
    let now = held(cx.held);
    match now {
        Pick::Date => {
            let now = match current {
                Boundary::Date(month) => Some(*month),
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the month: {field} changes once it is typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: month", &[("field", label)]);
            if let Some(month) = month_field(ui, &field, cx.buffers, &field_key(key, 1), now) {
                cx.held.remove(key);
                out = Some(Boundary::Date(month));
            }
        }
        Pick::Age(who) => {
            let now = match current {
                Boundary::AtAge(Who::Person(was), age) if *was == who => Some(f64::from(*age)),
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the age: {field} changes once it is typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: age", &[("field", label)]);
            let age_key = field_key(key, 2);
            let input = NumberInput::new(&field, &age_key, now, Number::Whole(Some(tr("years"))))
                .range(Some(0.0), Some(120.0))
                .required();
            if let Some(Some(age)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                out = Some(Boundary::AtAge(Who::Person(who), age.round().clamp(0.0, 120.0) as u8));
            }
        }
        Pick::BeforeDeath(who) if settable(&Pick::BeforeDeath(who.clone())) => {
            let now = match current {
                Boundary::BeforeDeath { who: was, months } if *was == who => Some(f64::from(*months)),
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the months: {field} changes once they are typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: months before the death", &[("field", label)]);
            let months_key = field_key(key, 6);
            let input = NumberInput::new(&field, &months_key, now, Number::Whole(Some(tr("months"))))
                .range(Some(1.0), Some(1200.0))
                .required();
            if let Some(Some(months)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                out = Some(Boundary::BeforeDeath { who, months: months.round().clamp(1.0, 1200.0) as u32 });
            }
        }
        Pick::Event(id, edge) if settable(&Pick::Event(id.clone(), edge)) => {
            let now = match current {
                Boundary::Event { id: was, edge: was_edge, offset_months } if *was == id && *was_edge == edge => {
                    Some(f64::from(*offset_months))
                }
                _ => None,
            };
            if now.is_none() {
                Text::new(trf("Type the months: {field} changes once they are typed.", &[("field", label)]))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let field = trf("{field}: months from the event", &[("field", label)]);
            let offset_key = field_key(key, 7);
            let input = NumberInput::new(&field, &offset_key, now, Number::Whole(Some(tr("months"))))
                .range(Some(-1200.0), Some(1200.0))
                .help(tr("A negative number is months before."))
                .required();
            if let Some(Some(offset)) = number_field(ui, cx.buffers, input) {
                cx.held.remove(key);
                let offset_months = offset.round().clamp(-1200.0, 1200.0) as i32;
                out = Some(Boundary::Event { id, edge, offset_months });
            }
        }
        pick if !settable(&pick) => {
            Text::new(tr("This kind of date can't be changed on this screen yet.")).shade(Shade::Muted).show(ui);
        }
        _ => {}
    }
    out
}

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

/// `pack` with a pack form's `edits` made: an emptied field taken out.
fn merged(pack: &Value, edits: Vec<(String, Value)>) -> Value {
    let mut map = pack.as_object().cloned().unwrap_or_default();
    for (name, value) in edits {
        if value.is_null() {
            map.remove(&name);
        } else {
            map.insert(name, value);
        }
    }
    Value::Object(map)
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
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out, annuity_attention.as_deref());
            out
        });
        let mut drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A button elsewhere asked for the form: the task opens on a new income, as its tile opens it (#392).
        if pass::real(&ctx) && shell.take_form(AddForm::Income) {
            drawn.intents.push(IncomeIntent::OpenIncomeTask);
        }
        self.first = drawn.first;
        // The choice asked to take the focus has been drawn with its request, once the question over it has gone.
        if pass::real(&ctx) && !overlay::any_open(&ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let rtl = Env::of(ui).view().direction().is_rtl();
        self.settle_task(&ctx, rtl, shell, &mut drawn);
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to its collection's add button when the item it was on is gone. A form opened last pass: the focus
        // goes to its first field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it
        // for the real run, which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove(collection) => drawn.remove_button.or(drawn.add_button(collection)),
            // The second person fills the household, so "Add a person" is gone: the focus goes to the person added.
            Back::Add(collection) => drawn.add_button(collection).or(match collection {
                Adding::Person => drawn.person_shown,
                _ => None,
            }),
            Back::Form => drawn.first_field,
            Back::Tile(task) => drawn.tile_of(task),
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let mut opens_form = false;
        for intent in &drawn.intents {
            match intent {
                IncomeIntent::OpenAddPerson => self.adding = Some(Adding::Person),
                IncomeIntent::OpenAddEntitlement => self.adding = Some(Adding::Entitlement),
                IncomeIntent::Select(_) => self.held.clear(),
                _ => {}
            }
            opens_form |= matches!(intent, IncomeIntent::OpenAddPerson | IncomeIntent::OpenAddEntitlement);
        }
        let task_before = self.open_task();
        let opens_task =
            drawn.intents.iter().any(|i| matches!(i, IncomeIntent::OpenIncomeTask | IncomeIntent::OpenAnnuityTask));
        let confirms_task =
            drawn.intents.iter().any(|i| matches!(i, IncomeIntent::ConfirmIncome | IncomeIntent::ConfirmAnnuity));
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, IncomeIntent::CancelRemove | IncomeIntent::ConfirmRemove));
        let removed_from = self.model.removal().map(|r| Adding::of_removal(r.op));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, IncomeIntent::CloseAdd | IncomeIntent::Add));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        let task_closed = task_before.is_some() && self.open_task().is_none();
        self.after_task(task_before, opens_task, confirms_task);
        // A removal answered goes back to its remove button. One that closed its task, the item gone, leaves the focus
        // to the task's tile, as `after_task` set it: the hub may show another item's remove button.
        if closes_dialog && !task_closed {
            self.focus_back = Some(Back::Remove(removed_from.unwrap_or(Adding::Entitlement)));
        }
        if opens_form && self.model.new_item().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form
            && self.model.new_item().is_none()
            && let Some(adding) = self.adding.take()
        {
            self.held.retain(|key, _| !key.starts_with(NEW));
            self.focus_back = Some(Back::Add(adding));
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
        match (self.model.income_task(), self.model.annuity_task()) {
            (Some(task), _) => Some((Task::Income, task_prefix(task))),
            (None, Some(task)) => Some((Task::Annuity, annuity_prefix(task))),
            (None, None) => None,
        }
    }

    /// Whether the task open has something typed.
    fn task_changed(&self) -> bool {
        self.model.income_task().is_some_and(IncomeTask::changed)
            || self.model.annuity_task().is_some_and(AnnuityTask::changed)
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn, annuity_attention: Option<&str>) {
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
        reading_notices(ui, reading);
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            crate::sentences::notice(warning).show(ui);
        }
        // The hub: the timeline, then the tiles (docs/ui-style-guide.md §2). The sections under the tiles stay until
        // their own issues move them (#457, #458).
        out.first = self.timeline(ui);
        self.tiles(ui, out, annuity_attention);
        self.people_list(ui, out);
        self.entitlement_list(ui, out);
        // An add form takes the place of the chosen item's details while it is open, so that no two fields on the
        // screen share a name (a new income's "Name" beside the shown one's).
        let adding = self.model.new_item().cloned();
        match adding {
            Some(NewItem::Person(draft)) => self.add_person(ui, &draft, out),
            Some(NewItem::Entitlement(draft)) => self.add_entitlement(ui, &draft, out),
            None => {}
        }
        if self.model.new_item().is_some() {
            if self.model.selected().is_some() {
                Text::new(tr("The details of the item chosen show again once this form is closed."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        } else if let Some(person) = self.model.selected_person().cloned() {
            self.person_detail(ui, &person, out);
        } else if let Some(entitlement) = self.model.selected_entitlement().cloned() {
            self.entitlement_detail(ui, &entitlement, out);
        }
        self.removal_question(ui, out);
    }

    /// The question before a removal, while one is asked (C5).
    fn removal_question(&self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(removal) = self.model.removal().cloned() {
            let title = Adding::of_removal(removal.op).removal_title();
            match removal_question(ui, &removal, title) {
                Some(true) => out.intents.push(IncomeIntent::ConfirmRemove),
                Some(false) => out.intents.push(IncomeIntent::CancelRemove),
                None => {}
            }
        }
    }

    /// The hub's task tiles (docs/ui-style-guide.md §3), offered while the household has a scenario to hold what they
    /// add; without one the timeline says why. "Add or change an income", then "Add or change an annuity purchase",
    /// offered while there is a pension to buy one from or a purchase to change. `annuity_attention` is what needs
    /// attention among the purchases, from the projection.
    fn tiles(&self, ui: &mut Ui, out: &mut Drawn, annuity_attention: Option<&str>) {
        if self.model.scenario().is_none() {
            return;
        }
        let count = self.model.streams().len();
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
        let purchases = self.model.annuities().len();
        if purchases > 0 || !self.model.pension_accounts().is_empty() {
            let status = match (annuity_attention, purchases) {
                (Some(why), _) => TileStatus::Attention(why.to_owned()),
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
                    description: tr("Buys an income with part of a pension pot, or changes or removes a purchase.")
                        .to_owned(),
                    status,
                },
            ));
        }
        let shown_tiles: Vec<TaskTile> = tiles.iter().map(|(_, tile)| tile.clone()).collect();
        let shown = tile_grid(ui, TILES, &shown_tiles, None);
        for (at, (task, _)) in tiles.iter().enumerate() {
            let button = shown.buttons.get(at).copied().flatten();
            match task {
                Task::Income => out.tile = button,
                Task::Annuity => out.annuity_tile = button,
            }
            if shown.pressed == Some(at) {
                out.intents.push(match task {
                    Task::Income => IncomeIntent::OpenIncomeTask,
                    Task::Annuity => IncomeIntent::OpenAnnuityTask,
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
        let stored = task.which.and_then(|index| model.annuities().get(index).cloned());
        let mut intents = Vec::new();
        let mut remove = None;
        let drawn = frame.show(ui, &words, |ui| {
            let whole = match &task.problem {
                Some((AnnuityField::Whole, why)) => Some(why.as_str()),
                _ => None,
            };
            task_notices(ui, model, whole);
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
                stored.as_ref().map_or_else(|| tr("New annuity purchase").to_owned(), |a| model.annuity_name(a));
            let prefix = annuity_prefix(task);
            if let Some(next) = annuity_fields(ui, &mut cx, model, (&prefix, &title), &task.draft, &currency) {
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
        out.first = drawn.first;
        out.frame = Some(drawn);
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
        let edited = drawn.intents.iter().rev().find_map(|intent| match intent {
            IncomeIntent::EditIncome(draft) => income.map(|t| t.differs(draft)),
            IncomeIntent::EditAnnuity(draft) => annuity.map(|t| t.differs(draft)),
            _ => None,
        });
        let typed = edited.unwrap_or_else(|| self.task_changed());
        // Another item chosen while something is typed for this one asks first (docs/ui-style-guide.md §4).
        let chosen = drawn
            .intents
            .iter()
            .position(|i| matches!(i, IncomeIntent::ChooseIncome(_) | IncomeIntent::ChooseAnnuity(_)));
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
            }),
            Some(TaskEnd::Leave) => drawn.intents.push(match task {
                Task::Income => IncomeIntent::CloseIncomeTask,
                Task::Annuity => IncomeIntent::CloseAnnuityTask,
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
    }

    /// The timeline, and its first control.
    fn timeline(&mut self, ui: &mut Ui) -> Option<Id> {
        let heading = trf("When each starts and stops, in {scenario}", &[("scenario", &self.model.scenario_name())]);
        match self.model.timeline() {
            None => {
                Text::new(tr("The household has no scenario, so no timeline can be worked out.")).show(ui);
                None
            }
            Some(Err(why)) => {
                outline::heading(ui, heading);
                Notice::new(Tone::Warn, why.clone()).show(ui);
                None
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
                timeline_chart(ui, &field_key(NEW, 0), &heading, &rows, &mut self.buffers, notes, |ui| {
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
                })
            }
        }
    }

    fn people_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        outline::heading(ui, tr("People"));
        for person in model.people() {
            let born = birth_text(person);
            let retires = match model.person_policy(&person.id) {
                Some(policy) => trf(
                    "retires {month}, life expectancy {age}",
                    &[("month", &month_text(policy.retirement)), ("age", &policy.life_expectancy_age.to_string())],
                ),
                None => tr("no retirement set in this scenario").to_owned(),
            };
            let label = trf(
                "{name}: born {born}, {retires}",
                &[("name", &person.name), ("born", &born), ("retires", &retires)],
            );
            let item = Item::Person(person.id.clone());
            let on = model.selected() == Some(&item);
            let toggle = flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this person's dates and their retirement in the scenario."))
                    .show(ui)
            });
            out.first = out.first.or(Some(toggle.edit.response.id));
            if on {
                out.person_shown = Some(toggle.edit.response.id);
            }
            if toggle.clicks > 0 {
                out.intents.push(IncomeIntent::Select(item));
            }
        }
        if model.new_item().is_some() {
            return;
        }
        if model.can_add_person() {
            let add = flat::icon_button(tr("Add a person"), flat::ADD).show(ui);
            out.add_person = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(IncomeIntent::OpenAddPerson);
            }
        } else {
            Text::new(tr("A household has one or two people, so no one else can be added."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }

    fn entitlement_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        outline::heading(ui, tr("Entitlements"));
        if model.entitlements().is_empty() {
            Text::new(tr("No entitlements yet.")).shade(Shade::Muted).show(ui);
        }
        for entitlement in model.entitlements() {
            let label = trf(
                "{name}: {kind}, paid to {owner}",
                &[
                    ("name", &entitlement.name),
                    ("kind", &model.kind_name(&entitlement.kind)),
                    ("owner", &model.person_name(&entitlement.owner)),
                ],
            );
            let item = Item::Entitlement(entitlement.id.clone());
            let on = model.selected() == Some(&item);
            if flat(ui, |ui| {
                ToggleButton::new(label, Bind::given(on))
                    .icon(flat::ROW_CLOSED)
                    .on_icon(flat::ROW_OPEN)
                    .description(tr("Shows this entitlement's facts and the scenario's decisions about it."))
                    .show(ui)
            })
            .clicks
                > 0
            {
                out.intents.push(IncomeIntent::Select(item));
            }
        }
        if model.new_item().is_none() && !model.kinds().is_empty() {
            let add = flat::icon_button(tr("Add an entitlement"), flat::ADD).show(ui);
            out.add_entitlement = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(IncomeIntent::OpenAddEntitlement);
            }
        }
    }

    /// The buttons that close an add form: add it, or cancel.
    fn form_buttons(ui: &mut Ui, add: &str, intents: &mut Vec<IncomeIntent>) {
        Row::new().gap(Gap::Tight).show(ui, |ui, _| {
            if flat::icon_button(add.to_owned(), flat::CONFIRM).show(ui).clicks > 0 {
                intents.push(IncomeIntent::Add);
            }
            if flat::icon_button(tr("Cancel"), flat::CLOSE).show(ui).clicks > 0 {
                intents.push(IncomeIntent::CloseAdd);
            }
        });
    }

    fn add_person(&mut self, ui: &mut Ui, draft: &PersonDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let fields = self.model.person_fields().clone();
        let scenarios = self.model.has_scenarios();
        let buffers = &mut self.buffers;
        let prefix = field_key(NEW, 4);
        let (intents, first) = form(ui, 3, tr("New person"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            let born = draft.birth.map(|b| (b.year, b.month, b.day));
            if let Some((year, month, day)) = day_field(ui, tr("Date of birth"), buffers, &field_key(&prefix, 2), born)
            {
                next.birth = Some(Birth { year, month, day });
            }
            if scenarios {
                Text::new(tr("Each scenario is given this retirement and life expectancy; change them for one scenario once the person is added."))
                    .shade(Shade::Muted)
                    .show(ui);
                if let Some(month) =
                    month_field(ui, tr("Retirement month"), buffers, &field_key(&prefix, 3), draft.retirement)
                {
                    next.retirement = Some(month);
                }
                let key = field_key(&prefix, 4);
                let age = draft.life_expectancy.map(f64::from);
                let input = NumberInput::new(tr("Life expectancy"), &key, age, Number::Whole(Some(tr("years"))))
                    .range(Some(1.0), Some(120.0))
                    .help(tr("The age the plan assumes they live to."));
                if let Some(age) = number_field(ui, buffers, input) {
                    next.life_expectancy = age.map(|a| a.round().clamp(1.0, 120.0) as u8);
                }
            }
            // The pack's facts about them, from its person fields (§11.3).
            let pack = Value::Object(draft.pack.clone());
            if let Value::Object(pack) = merged(&pack, {
                let folded = Folded::plain(tr("Advanced: new person"));
                pack_form_with(ui, &field_key(&prefix, 5), &fields, &pack, buffers, &currency, folded)
            }) {
                next.pack = pack;
            }
            if next != *draft {
                intents.push(IncomeIntent::EditNew(NewItem::Person(next)));
            }
            Self::form_buttons(ui, tr("Add the person"), &mut intents);
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn add_entitlement(&mut self, ui: &mut Ui, draft: &EntitlementDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers) = (&self.model, &mut self.buffers);
        let prefix = field_key(NEW, 1);
        let (intents, first) = form(ui, 3, tr("New entitlement"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(&prefix, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            let people: Vec<Entry<String>> =
                model.people().iter().map(|p| Entry::new(p.id.clone(), p.name.clone())).collect();
            if let Some(owner) = choice(ui, tr("Paid to"), draft.owner.clone(), &people) {
                next.owner = owner;
            }
            let kinds: Vec<Entry<String>> =
                model.kinds().iter().map(|k| Entry::new(k.id.clone(), model.kind_name(&k.id))).collect();
            if let Some(kind) = choice(ui, tr("Kind"), draft.kind.clone(), &kinds) {
                next.kind = kind;
            }
            let fields = model.kind(&draft.kind).map(|k| k.fields.clone()).unwrap_or_default();
            let pack = Value::Object(draft.pack.clone());
            let key = field_key(&format!("{prefix}/{}", draft.kind), 2);
            let folded = Folded::plain(tr("Advanced: new entitlement"));
            for (name, value) in pack_form_with(ui, &key, &fields, &pack, buffers, &currency, folded) {
                if value.is_null() {
                    next.pack.remove(&name);
                } else {
                    next.pack.insert(name, value);
                }
            }
            // The kind's decisions, given to every scenario. A required choice starts unmade: the add waits for it.
            let decisions = model.kind(&draft.kind).map(|k| k.policy_fields.clone()).unwrap_or_default();
            if model.has_scenarios() && !decisions.fields.is_empty() {
                let policy = Value::Object(draft.policy.clone());
                let key = field_key(&format!("{prefix}/{}", draft.kind), 3);
                let edits = form(ui, 4, tr("Decisions in every scenario"), |ui| {
                    Text::new(tr("Each scenario is given these; change them for one scenario once it is added."))
                        .shade(Shade::Muted)
                        .show(ui);
                    let folded = Folded::plain(tr("Advanced: decisions in every scenario"));
                    pack_form_with(ui, &key, &decisions, &policy, buffers, &currency, folded)
                });
                if let Value::Object(policy) = merged(&policy, edits) {
                    next.policy = policy;
                }
            }
            if next != *draft {
                intents.push(IncomeIntent::EditNew(NewItem::Entitlement(next)));
            }
            Self::form_buttons(ui, tr("Add the entitlement"), &mut intents);
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    /// The remove button of the item shown, which asks first.
    fn remove_button(ui: &mut Ui, label: &str, item: Item, out: &mut Drawn) {
        let remove = flat::icon_button(label.to_owned(), flat::REMOVE)
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(IncomeIntent::AskRemove(item));
        }
    }

    fn person_detail(&mut self, ui: &mut Ui, person: &PersonRow, out: &mut Drawn) {
        // Keyed apart from the other items' fields, so a person, an entitlement and a stream of the same id never share
        // what is typed.
        let prefix = format!("@{}", person.id);
        let currency = self.model.currency().to_owned();
        let fields = self.model.person_fields().clone();
        let buffers = &mut self.buffers;
        let changed = form(ui, 2, &person.name, |ui| {
            let mut next = person.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &person.name) {
                next.name = name;
            }
            let born = Some((person.birth.year, person.birth.month, person.birth.day));
            if let Some((year, month, day)) = day_field(ui, tr("Date of birth"), buffers, &field_key(&prefix, 2), born)
            {
                next.birth.year = year;
                next.birth.month = month;
                next.birth.day = day;
            }
            // The pack's facts about them, from its person fields (§11.3).
            let edits = pack_form(ui, &field_key(&prefix, 5), &fields, &person.pack, buffers, &currency);
            if !edits.is_empty() {
                next.pack = merged(&next.pack, edits);
            }
            (next != *person).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(IncomeIntent::UpdatePerson(next));
        }
        let scenario = self.model.scenario_name();
        let heading = trf("{name} in {scenario}", &[("name", &person.name), ("scenario", &scenario)]);
        let Some(policy) = self.model.person_policy(&person.id) else {
            Text::new(trf("No retirement month or life expectancy is set in {scenario}.", &[("scenario", &scenario)]))
                .show(ui);
            self.person_remove(ui, person, out);
            return;
        };
        let buffers = &mut self.buffers;
        let changed = form(ui, 3, &heading, |ui| {
            let mut next = policy;
            if let Some(month) =
                month_field(ui, tr("Retirement month"), buffers, &field_key(&prefix, 3), Some(policy.retirement))
            {
                next.retirement = month;
            }
            let key = field_key(&prefix, 4);
            let age = Some(f64::from(policy.life_expectancy_age));
            let input = NumberInput::new(tr("Life expectancy"), &key, age, Number::Whole(Some(tr("years"))))
                .range(Some(1.0), Some(120.0))
                .help(tr("The age the plan assumes they live to."))
                .required();
            if let Some(Some(age)) = number_field(ui, buffers, input) {
                next.life_expectancy_age = age.round().clamp(1.0, 120.0) as u8;
            }
            (next != policy).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(IncomeIntent::SetPersonPolicy(person.id.clone(), next));
        }
        self.person_remove(ui, person, out);
    }

    /// The remove button of the person shown, or why they can't be removed.
    fn person_remove(&self, ui: &mut Ui, person: &PersonRow, out: &mut Drawn) {
        if self.model.can_remove_person() {
            Self::remove_button(ui, tr("Remove the person…"), Item::Person(person.id.clone()), out);
        } else {
            Text::new(tr("The household's only person can't be removed: a household has one or two people."))
                .shade(Shade::Muted)
                .show(ui);
        }
    }

    fn entitlement_detail(&mut self, ui: &mut Ui, entitlement: &EntitlementItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let prefix = format!("%{}", entitlement.id);
        let spec = self.model.kind(&entitlement.kind).cloned();
        let buffers = &mut self.buffers;
        let changed = form(ui, 2, &entitlement.name, |ui| {
            let mut next = entitlement.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &entitlement.name)
            {
                next.name = name;
            }
            if let Some(spec) = &spec {
                let folded = Folded::plain(tr("Advanced: about this entitlement"));
                let edits = pack_form_with(
                    ui,
                    &field_key(&prefix, 2),
                    &spec.fields,
                    &entitlement.pack,
                    buffers,
                    &currency,
                    folded,
                );
                if !edits.is_empty() {
                    next.pack = merged(&next.pack, edits);
                }
            }
            (next != *entitlement).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(IncomeIntent::UpdateEntitlement(next));
        }
        Text::new(trf(
            "Paid to {owner}. Kind: {kind}.",
            &[
                ("owner", &self.model.person_name(&entitlement.owner)),
                ("kind", &self.model.kind_name(&entitlement.kind)),
            ],
        ))
        .show(ui);
        Text::new(tr("To change who is paid or the kind, remove the entitlement and add it again."))
            .shade(Shade::Muted)
            .show(ui);
        if spec.is_none() {
            Notice::new(
                Tone::Warn,
                tr("The pack has no such entitlement kind, so its facts can't be shown.").to_owned(),
            )
            .show(ui);
        }
        if let Some(spec) = spec.filter(|s| !s.policy_fields.fields.is_empty())
            && self.model.scenario().is_some()
        {
            let heading =
                trf("{name} in {scenario}", &[("name", &entitlement.name), ("scenario", &self.model.scenario_name())]);
            let policy = self.model.entitlement_policy(&entitlement.id);
            // The decisions are the scenario's, so their fold is kept by it: one closed in a scenario is not carried
            // to another.
            let scenario = self.model.scenario().map(|s| s.id.clone()).unwrap_or_default();
            let buffers = &mut self.buffers;
            let changed = form(ui, 3, &heading, |ui| {
                let folded = Folded::plain(tr("Advanced: decisions in this scenario")).in_scope(&scenario);
                let edits = pack_form_with(
                    ui,
                    &field_key(&prefix, 3),
                    &spec.policy_fields,
                    &policy,
                    buffers,
                    &currency,
                    folded,
                );
                (!edits.is_empty()).then(|| merged(&policy, edits))
            });
            if let Some(pack) = changed {
                out.intents.push(IncomeIntent::SetEntitlementPolicy(entitlement.id.clone(), pack));
            }
        }
        Self::remove_button(ui, tr("Remove the entitlement…"), Item::Entitlement(entitlement.id.clone()), out);
    }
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
fn task_notices(ui: &mut Ui, model: &IncomeModel, whole: Option<&str>) {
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
    let names = Names::with_people(model.names());
    let mut which = task.which;
    let take = |radio: Radio<Option<usize>>, chosen: bool| {
        if focus && chosen { radio.request_focus(FocusRequest::Take) } else { radio }
    };
    let shown = super::fields::labelled(&label, None, None).show(ui, |ui, _| {
        RadioGroup::new(label.clone(), Bind::bound(&mut which)).show(ui, |ui, _| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for (index, annuity) in model.annuities().iter().enumerate() {
                    let detail = trf(
                        "{amount}, bought at {when}",
                        &[
                            ("amount", &model.annuity_amount_text(annuity.amount)),
                            ("when", &boundary_words(&annuity.when, &names)),
                        ],
                    );
                    let radio = Radio::new(Some(index)).label(model.annuity_name(annuity)).detail(detail);
                    take(radio, task.which == Some(index)).show(ui);
                }
                take(Radio::new(None::<usize>).label(tr("A new one")), task.which.is_none()).show(ui);
            });
        })
    });
    let picked = shown.inner.and_then(|group| group.output.events.committed().copied())?;
    (picked != task.which).then_some(picked)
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
/// Each is keyed under `prefix`. The new draft when a field committed.
fn annuity_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    model: &IncomeModel,
    (prefix, title): (&str, &str),
    draft: &AnnuityDraft,
    currency: &str,
) -> Option<AnnuityDraft> {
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
        if let Some(when) = boundary_field(ui, cx, tr("Bought"), &field_key(prefix, 1), &draft.when) {
            next.when = when;
        }
        if let Some(share) = choice(ui, tr("Uses"), draft.share, &share_entries()) {
            next.share = share;
            next.amount = None;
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
        if let Some(first) =
            tax_free_fold(ui, cx.buffers, (&field_key(prefix, 8), tr("Advanced: tax-free share")), draft.tax_free_first)
        {
            next.tax_free_first = first;
        }
        Some(next)
    });
    next.filter(|next| next != draft)
}

/// The task's first question (docs/ui-style-guide.md §4): which of the current plan's incomes it changes, each by its
/// name with its yearly amount, or a new one. One Tab stop, whose arrows move between the choices. The income chosen,
/// when the choice changed.
fn which_income(ui: &mut Ui, model: &IncomeModel, task: &IncomeTask, focus: bool) -> Option<Option<String>> {
    let label = trf("Which income in {scenario}", &[("scenario", &model.scenario_name())]);
    let currency = model.currency().to_owned();
    let mut which = task.which.clone();
    // The choice made takes the focus when asked to.
    let take = |radio: Radio<Option<String>>, chosen: bool| {
        if focus && chosen { radio.request_focus(FocusRequest::Take) } else { radio }
    };
    let shown = super::fields::labelled(&label, None, None).show(ui, |ui, _| {
        RadioGroup::new(label.clone(), Bind::bound(&mut which)).show(ui, |ui, _| {
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for stream in model.streams() {
                    let amount =
                        trf("{amount} a year", &[("amount", &money(&currency, stream.annual_amount, Style::NoMinor))]);
                    let radio = Radio::new(Some(stream.id.clone())).label(stream.name.clone()).detail(amount);
                    take(radio, task.which.as_ref() == Some(&stream.id)).show(ui);
                }
                take(Radio::new(None::<String>).label(tr("A new one")), task.which.is_none()).show(ui);
            });
        })
    });
    let picked = shown.inner.and_then(|group| group.output.events.committed().cloned())?;
    (picked != task.which).then_some(picked)
}

/// An income's fields, as its task holds them (docs/ui-style-guide.md §4), under a group named `title`: its name, whose
/// it is, its yearly amount, when it starts and ends, how it rises and how it is taxed; then, folded, what the amount
/// stands for and the share that continues after the owner's death (#429 rows 39 and 40, #432). Each is keyed under
/// `prefix`. The new draft when a field committed.
fn stream_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    title: &str,
    draft: &StreamDraft,
    currency: &str,
) -> Option<StreamDraft> {
    let next = form(ui, outline::SUBSECTION_LEVEL, title, |ui| {
        let mut next = draft.clone();
        if let Some(name) = text_field(ui, tr("Name"), cx.buffers, &field_key(prefix, 1), &draft.name) {
            next.name = name;
        }
        if let Some(owner) = choice(ui, tr("Belongs to"), draft.owner.clone(), &owner_entries(cx.people)) {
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
        if let Some(character) =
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
        questions_fold(ui, &field_key(prefix, 7), tr("Advanced: about this income"), questions, cx.buffers);
        Some(next)
    });
    next.filter(|next| next != draft)
}

/// What a stream's yearly amount is in, as its field's help says, by what the amount stands for.
fn amount_help(kind: StreamKind) -> &'static str {
    match kind {
        StreamKind::General => tr("In the money of the plan's start."),
        StreamKind::DefinedBenefit => tr("The first payment, in the money of the month it is paid."),
    }
}

/// A date of birth in the region's short form: day first in en-GB, month first in en-US.
fn birth_text(person: &PersonRow) -> String {
    date_text(person.birth.year, person.birth.month, person.birth.day)
}
