//! The view of the Accounts hub's "Add or change contributions" task (docs/ui-style-guide.md §4, #476): it draws the
//! task in the hub's place, inside the shared [`TaskFrame`], and turns what the user does into
//! [`ContributionsIntent`]s, which the Accounts screen hands to its model once the pass has drawn. It changes nothing
//! itself: the draft is saved only on confirm, through one `set_policy`.
//!
//! Every field is named for its item and its place, "Contribution 2: name", so no two controls share a name (#464),
//! and each name starts with the visible label (rule 21).

use super::accounts::{AccountsIntent, AccountsModel, RuleKind};
use super::common::people_names;
use super::contributions_task::{
    ContributionField, ContributionKind, ContributionsDraft, ContributionsIntent, ContributionsTask, DraftPart,
    EmployerDraft, OneTimeDraft, RecurringDraft, TierDraft,
};
use super::data::{Boundary, PersonRow};
use super::fields::{
    Buffers, Ctx, Held, Number, NumberInput, Pick, Questions, boundary_field, choice, field_key, form, number_field_at,
    questions_fold, reading_notices, text_field_at,
};
use super::task::{FrameDrawn, TaskEnd, TaskFrame, TaskWords, which_item};
use crate::flat;
use crate::i18n::{tr, trf};
use crate::outline;
use crate::pass;
use crate::shell::ShellModel;
use craft::egui::{Context, Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::runtime::overlay::{self, OpenFilter};
use craft::ui::sections::Section;
use std::collections::BTreeMap;

/// What the task's view keeps between passes: what is typed, the dates waiting for a value, the frame, and where the
/// focus goes next.
#[derive(Default)]
pub struct ContributionsView {
    buffers: Buffers,
    /// The dates switched to a month or an age, held until it is typed, by field key.
    held: BTreeMap<String, Held>,
    frame: TaskFrame,
    /// The account chosen in the first question while something was typed for the one before: it waits for the
    /// discard question's answer.
    switching: Option<String>,
    /// The account chosen takes the focus back: the discard was refused when another was chosen.
    focus_choice: bool,
    /// Where the focus goes once the next pass has drawn: an item added, or the add button of one removed.
    focus: Option<Focus>,
}

/// Where the focus goes once an item is added to the draft or removed from it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Focus {
    /// The field under this key: the first field of an item just added.
    Field(String),
    /// The button that adds an item of this kind: an item of it was just removed.
    Add(ContributionKind),
}

/// What one run of the task page drew and was asked.
#[derive(Default)]
pub(super) struct Page {
    /// What the user asked, in the order the model is to carry it out: the draft's edits before an item is added or
    /// removed, so the edit never brings back an item removed.
    pub(super) intents: Vec<AccountsIntent>,
    /// What the frame drew and was asked.
    pub(super) frame: Option<FrameDrawn>,
    /// The fields drawn, by key, for the focus to go to.
    fields: BTreeMap<String, Id>,
    /// The add buttons drawn, by what they add.
    adds: Vec<(ContributionKind, Id)>,
    /// The link to Plans was pressed: with no plan, that is where one is made.
    pub(super) to_plans: bool,
}

/// The mark of the task's key prefix, before the draft's serial: none of the Accounts screen's other prefixes starts so.
const TASK: &str = "%";
/// The mark of a recurring contribution's fields, before its key.
const RECURRING: &str = "*";
/// The mark of a one-time contribution's fields, before its key.
const ONE_TIME: &str = "!";
/// The mark of a matching tier's fields, before its key.
const TIER: &str = "^";
/// The mark of the employer's fields.
const EMPLOYER: &str = "&";

/// The key prefix of the task's fields: a draft's own, which moves on when another account is chosen.
fn task_prefix(task: &ContributionsTask) -> String {
    format!("{TASK}{}", task.serial())
}

/// The key prefix of a recurring contribution's fields.
fn recurring_prefix(prefix: &str, key: u64) -> String {
    format!("{prefix}/{RECURRING}{key}")
}

/// The key prefix of a one-time contribution's fields.
fn one_time_prefix(prefix: &str, key: u64) -> String {
    format!("{prefix}/{ONE_TIME}{key}")
}

/// The key prefix of a matching tier's fields.
fn tier_prefix(prefix: &str, key: u64) -> String {
    format!("{prefix}/{TIER}{key}")
}

/// The key prefix of the employer's share.
fn employer_prefix(prefix: &str) -> String {
    format!("{prefix}/{EMPLOYER}")
}

/// The key of the field a date's value is typed in, under the date field `key`: its age when an age is held, else its
/// month.
fn date_value_key(held: &BTreeMap<String, Held>, key: &str) -> String {
    match held.get(key) {
        Some(Held::Boundary(Pick::Age(_))) => field_key(key, 2),
        _ => field_key(key, 1),
    }
}

/// How a recurring contribution's amount is worked out, as the choice offers it.
fn rule_entries() -> Vec<Entry<RuleKind>> {
    vec![
        Entry::new(RuleKind::Share, tr("A share of earnings")),
        Entry::new(RuleKind::Amount, tr("A yearly amount, in today's money")),
        Entry::new(RuleKind::Most, tr("The most the rules allow each year")),
    ]
}

impl ContributionsView {
    /// The task open, by the key prefix its fields keep what is typed under.
    pub(super) fn open_task(model: &AccountsModel) -> Option<String> {
        model.contributions_task().map(task_prefix)
    }

    /// The task screen (docs/ui-style-guide.md §4): which account in the plan, then the plan's contributions to it, each
    /// recurring and one-time contribution and the employer's with its matching tiers; then the confirm and Cancel.
    pub(super) fn page(&mut self, ui: &mut Ui, model: &AccountsModel, shell: &ShellModel) -> Page {
        let mut page = Page::default();
        let Some(task) = model.contributions_task().cloned() else { return page };
        self.buffers.sync(model.revision());
        let words = TaskWords {
            heading: tr("Accounts: add or change contributions").to_owned(),
            back: trf("Back to {hub}", &[("hub", tr("Accounts"))]),
            confirm: tr("Save the contributions").to_owned(),
        };
        let people: Vec<PersonRow> = model.people().to_vec();
        let names = model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        let currency = model.currency().to_owned();
        let plan = model.plan_name(shell);
        let ContributionsView { buffers, held, frame, focus_choice, .. } = self;
        let mut edits = Vec::new();
        let mut ops = Vec::new();
        let mut fields = BTreeMap::new();
        let mut adds = Vec::new();
        let mut to_plans = false;
        let drawn = frame.show(ui, &words, |ui| {
            if let Some(reading) = model.reading() {
                reading_notices(ui, reading);
            }
            if let Some(problem) = model.problem() {
                Notice::new(Tone::Warn, problem.to_owned()).show(ui);
            }
            if let Some(why) = task.problem(ContributionField::Whole) {
                Notice::new(Tone::Warn, why.to_owned()).show(ui);
            }
            if let Some(why) = &task.kept {
                Notice::new(Tone::Info, why.clone()).show(ui);
            }
            // With no account, nothing can be contributed to yet: the task says so, and where to add one (rule 15).
            if model.accounts().is_empty() {
                let why = tr("The household has no account to contribute to. Add an account first.");
                Notice::new(Tone::Warn, why.to_owned()).show(ui);
                let link = flat::icon_button(tr("Add an account"), flat::ADD)
                    .description(tr("Opens the task that adds an account."))
                    .show(ui);
                if link.clicks > 0 {
                    ops.push(AccountsIntent::Contributions(ContributionsIntent::Close));
                    ops.push(AccountsIntent::OpenAccountTask);
                }
                return;
            }
            // With no plan, there are no contributions to change: the task says so, and where a plan is made.
            if !model.has_scenarios() {
                let why = tr("The household has no plan, and contributions belong to a plan. Make a plan on Plans first.");
                Notice::new(Tone::Warn, why.to_owned()).show(ui);
                let link = flat::icon_button(tr("Go to Plans"), flat::ROW_CLOSED)
                    .description(tr("Opens Plans, where a plan is made."))
                    .show(ui);
                to_plans = link.clicks > 0;
                return;
            }
            let label = trf("Which account in {plan}", &[("plan", &plan)]);
            let items = model.contribution_items(shell);
            if let Some(Some(id)) = which_item(ui, &label, &items, false, &task.which, *focus_choice, None) {
                edits.push(AccountsIntent::Contributions(ContributionsIntent::Choose(id)));
            }
            if !task.has_policy() {
                Text::new(tr("This plan holds no contributions for this account, so they can't be changed here."))
                    .shade(Shade::Muted)
                    .show(ui);
                return;
            }
            Text::new(trf("A change applies to {plan} only, once it is saved.", &[("plan", &plan)]))
                .shade(Shade::Muted)
                .show(ui);
            if task.rises_otherwise() {
                Text::new(tr("A contribution here changes each year in a way this task keeps but does not show: see About contributions, at the end."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
            let mut cx = Ctx { people: &people, names: &names, buffers, held, anchors: None };
            let mut drawn = Drawn { fields: &mut fields, adds: &mut adds, ops: &mut ops };
            let next = draft_fields(ui, &mut cx, &task, &currency, &mut drawn);
            about_contributions(ui);
            if next != task.draft {
                edits.push(AccountsIntent::Contributions(ContributionsIntent::Edit(next)));
            }
        });
        page.intents = edits;
        page.intents.extend(ops);
        page.frame = Some(drawn);
        page.fields = fields;
        page.adds = adds;
        page.to_plans = to_plans;
        if to_plans {
            page.intents.push(AccountsIntent::Contributions(ContributionsIntent::Close));
        }
        page
    }

    /// Acts on what the frame was asked in the pass, and on Escape that no control took: a confirm saves the draft, a
    /// leave closes the task, asking first when something was typed (docs/ui-style-guide.md §4). `others` is whether
    /// a question or panel over the task takes Escape.
    pub(super) fn settle(&mut self, ctx: &Context, rtl: bool, model: &AccountsModel, page: &mut Page, others: bool) {
        let Some(frame_drawn) = page.frame.take() else { return };
        let Some(task) = model.contributions_task() else { return };
        // A draft edited in this pass counts, as well as the task's; so does an item added or removed.
        let edited = page.intents.iter().rev().find_map(|intent| match intent {
            AccountsIntent::Contributions(ContributionsIntent::Edit(draft)) => Some(task.differs(draft)),
            _ => None,
        });
        let reshaped = page.intents.iter().any(|i| {
            matches!(i, AccountsIntent::Contributions(ContributionsIntent::Add(_) | ContributionsIntent::Remove(_)))
        });
        let typed = edited.unwrap_or_else(|| task.changed()) || reshaped;
        // Another account chosen while something is typed for this one asks first.
        let chosen = page
            .intents
            .iter()
            .position(|i| matches!(i, AccountsIntent::Contributions(ContributionsIntent::Choose(_))));
        if typed && let Some(at) = chosen {
            if let AccountsIntent::Contributions(ContributionsIntent::Choose(id)) = page.intents.remove(at) {
                self.switching = Some(id);
            }
            self.frame.ask_switch(ctx);
        }
        if pass::real(ctx) && !overlay::any_open(ctx, OpenFilter::Modal) {
            self.focus_choice = false;
        }
        let escaped = !others && self.frame.escape(ctx, rtl);
        let say = |intent| AccountsIntent::Contributions(intent);
        match self.frame.settle(ctx, &frame_drawn, escaped, typed) {
            Some(TaskEnd::Confirm) => page.intents.push(say(ContributionsIntent::Confirm)),
            Some(TaskEnd::Leave) => page.intents.push(say(ContributionsIntent::Close)),
            Some(TaskEnd::Switch) => {
                if let Some(id) = self.switching.take() {
                    page.intents.push(say(ContributionsIntent::Choose(id)));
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

    /// What the pass's intents left for the view, once the model has carried them out: an opened task's heading takes
    /// the focus and its fields show its draft; an item added takes the focus, or the add button of one removed; a
    /// refused confirm says each problem beside its field. Whether the task closed, for its tile to take the focus.
    pub(super) fn after(&mut self, model: &AccountsModel, before: Option<String>, asked: &[AccountsIntent]) -> bool {
        let now = Self::open_task(model);
        let opened = asked.iter().any(|i| matches!(i, AccountsIntent::Contributions(ContributionsIntent::Open)));
        if opened && now.is_some() {
            self.frame.open();
        }
        match (&before, &now) {
            (Some(was), None) => {
                self.forget(was);
                self.switching = None;
                return true;
            }
            // Asked for again with something typed: the task is kept as it was, what was typed with it.
            (Some(was), Some(prefix)) if opened && was == prefix => {}
            // Opened, or another account chosen: the fields show the draft, not what was typed before.
            (was, Some(prefix)) if was.as_ref() != Some(prefix) => {
                if let Some(was) = was {
                    self.forget(was);
                }
                self.forget(prefix);
            }
            _ => {}
        }
        let Some(task) = model.contributions_task() else { return false };
        let prefix = task_prefix(task);
        for intent in asked {
            match intent {
                AccountsIntent::Contributions(ContributionsIntent::Add(kind)) => {
                    self.focus = first_field(&prefix, &task.draft, *kind).map(Focus::Field);
                }
                AccountsIntent::Contributions(ContributionsIntent::Remove(part)) => {
                    self.focus = Some(Focus::Add(match part {
                        DraftPart::Recurring(_) => ContributionKind::Recurring,
                        DraftPart::OneTime(_) => ContributionKind::OneTime,
                        DraftPart::Employer => ContributionKind::Employer,
                        DraftPart::Tier(_) => ContributionKind::Tier,
                    }));
                }
                AccountsIntent::Contributions(ContributionsIntent::Confirm) => {
                    for (field, why) in &task.problems {
                        if let Some(key) = self.problem_key(&prefix, &task.draft, *field) {
                            self.buffers.alert(&key, why.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// A link elsewhere asked for the account task while this one holds something typed: this one is kept, and its
    /// heading takes the focus and is said, as an open task asked for again does (docs/ui-style-guide.md §4).
    pub(super) fn kept(&mut self) {
        self.frame.open();
    }

    /// Whether the focus is to go somewhere on the next pass: the window draws again for it.
    pub(super) fn wants_focus(&self) -> bool {
        self.focus.is_some()
    }

    /// Forgets where the focus was to go: the screen was left, so nothing of it is to take the focus on return.
    pub(super) fn drop_focus(&mut self) {
        self.focus = None;
        self.focus_choice = false;
    }

    /// Puts the focus where an item added or removed sends it, once the pass has drawn it.
    pub(super) fn focus(&mut self, ctx: &Context, page: &Page) {
        let Some(focus) = pass::take(ctx, &mut self.focus) else { return };
        let target = match &focus {
            Focus::Field(key) => page.fields.get(key).copied(),
            Focus::Add(kind) => page.adds.iter().find(|(k, _)| k == kind).map(|(_, id)| *id),
        };
        if let Some(id) = target {
            focus::request(ctx, FocusTarget::Id(id));
        }
    }

    /// Drops what is typed under `prefix`, and the dates held there.
    fn forget(&mut self, prefix: &str) {
        self.buffers.forget(prefix);
        self.held.retain(|key, _| !key.starts_with(&format!("{prefix}/")));
    }

    /// The key of the field `field` is said beside.
    fn problem_key(&self, prefix: &str, draft: &ContributionsDraft, field: ContributionField) -> Option<String> {
        let rule = |key: u64| draft.recurring.iter().find(|c| c.key() == key).map(|c| c.rule);
        Some(match field {
            ContributionField::RecurringName(key) => field_key(&recurring_prefix(prefix, key), 1),
            ContributionField::RecurringValue(key) => {
                let n = if rule(key)? == RuleKind::Share { 3 } else { 4 };
                field_key(&recurring_prefix(prefix, key), n)
            }
            ContributionField::RecurringStart(key) => {
                date_value_key(&self.held, &field_key(&recurring_prefix(prefix, key), 5))
            }
            ContributionField::RecurringEnd(key) => {
                date_value_key(&self.held, &field_key(&recurring_prefix(prefix, key), 6))
            }
            ContributionField::OneTimeName(key) => field_key(&one_time_prefix(prefix, key), 1),
            ContributionField::OneTimeAmount(key) => field_key(&one_time_prefix(prefix, key), 2),
            ContributionField::OneTimeDate(key) => {
                date_value_key(&self.held, &field_key(&one_time_prefix(prefix, key), 3))
            }
            ContributionField::EmployerShare => field_key(&employer_prefix(prefix), 1),
            ContributionField::TierEmployee(key) => field_key(&tier_prefix(prefix, key), 1),
            ContributionField::TierMatch(key) => field_key(&tier_prefix(prefix, key), 2),
            ContributionField::Whole => return None,
        })
    }
}

/// The key of the first field of the last item of `kind` in `draft`: the one just added.
fn first_field(prefix: &str, draft: &ContributionsDraft, kind: ContributionKind) -> Option<String> {
    Some(match kind {
        ContributionKind::Recurring => field_key(&recurring_prefix(prefix, draft.recurring.last()?.key()), 1),
        ContributionKind::OneTime => field_key(&one_time_prefix(prefix, draft.one_time.last()?.key()), 1),
        ContributionKind::Employer => field_key(&employer_prefix(prefix), 1),
        ContributionKind::Tier => field_key(&tier_prefix(prefix, draft.employer.as_ref()?.tiers.last()?.key()), 1),
    })
}

/// Where the fields' draw puts what it drew.
struct Drawn<'a> {
    fields: &'a mut BTreeMap<String, Id>,
    adds: &'a mut Vec<(ContributionKind, Id)>,
    /// Items added or removed, carried out after the draft's edit.
    ops: &'a mut Vec<AccountsIntent>,
}

impl Drawn<'_> {
    /// The button that adds an item of `kind`, labelled `label`.
    fn add_button(&mut self, ui: &mut Ui, kind: ContributionKind, label: &str) {
        let shown = flat::icon_button(label.to_owned(), flat::ADD).show(ui);
        self.adds.push((kind, shown.response.id));
        if shown.clicks > 0 {
            self.ops.push(AccountsIntent::Contributions(ContributionsIntent::Add(kind)));
        }
    }

    /// The button that takes `part` out of the draft, labelled `label`.
    fn remove_button(&mut self, ui: &mut Ui, part: DraftPart, label: &str) {
        let shown = flat::icon_button(label.to_owned(), flat::REMOVE)
            .description(tr("Takes it out of the draft: nothing changes until the contributions are saved."))
            .show(ui);
        if shown.clicks > 0 {
            self.ops.push(AccountsIntent::Contributions(ContributionsIntent::Remove(part)));
        }
    }

    /// Notes the field under `key`, for the focus to go to.
    fn field(&mut self, key: &str, id: Option<Id>) {
        if let Some(id) = id {
            self.fields.insert(key.to_owned(), id);
        }
    }
}

/// A date of an item, labelled `label`, under `key`: `None` in the draft while a kind of date that needs a value waits
/// for it, which the field then shows waiting. A date not yet given starts as a month waiting to be typed: none is made
/// up. The draft's new value, when it changed.
fn date_in(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    label: &str,
    key: &str,
    current: &Option<Boundary>,
) -> Option<Option<Boundary>> {
    if current.is_none() && !cx.held.contains_key(key) {
        cx.held.insert(key.to_owned(), Held::Boundary(Pick::Date));
    }
    // The field shows the kind held, so the date it is given while one waits is never shown.
    let shown = current.clone().unwrap_or(Boundary::PlanStart);
    match boundary_field(ui, cx, label, key, &shown) {
        Some(boundary) => Some(Some(boundary)),
        None if current.is_some() && cx.held.contains_key(key) => Some(None),
        None => None,
    }
}

/// The task's fields, each keyed under the task's prefix and named for its item: the recurring contributions, the
/// one-time contributions, then the employer's with its matching tiers, each kind with its add button and each item
/// with its remove button. The draft as the committed edits make it.
fn draft_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    task: &ContributionsTask,
    currency: &str,
    drawn: &mut Drawn<'_>,
) -> ContributionsDraft {
    let prefix = task_prefix(task);
    let mut next = task.draft.clone();
    let level = outline::SUBSECTION_LEVEL;
    form(ui, level, tr("Contributions"), |ui| {
        if task.draft.recurring.is_empty() {
            Text::new(tr("No recurring contributions.")).shade(Shade::Muted).show(ui);
        }
        for (at, item) in task.draft.recurring.iter().enumerate() {
            let n = (at + 1).to_string();
            let title = trf("Contribution {n}", &[("n", &n)]);
            let edited =
                form(ui, level + 1, &title, |ui| Some(recurring_fields(ui, cx, &prefix, &n, item, currency, drawn)));
            if let (Some(edited), Some(slot)) = (edited, next.recurring.get_mut(at)) {
                *slot = edited;
            }
            let label = trf("Remove contribution {n}", &[("n", &n)]);
            drawn.remove_button(ui, DraftPart::Recurring(item.key()), &label);
        }
        drawn.add_button(ui, ContributionKind::Recurring, tr("Add a contribution"));
    });
    form(ui, level, tr("One-time contributions"), |ui| {
        if task.draft.one_time.is_empty() {
            Text::new(tr("No one-time contributions.")).shade(Shade::Muted).show(ui);
        }
        for (at, item) in task.draft.one_time.iter().enumerate() {
            let n = (at + 1).to_string();
            let title = trf("One-time contribution {n}", &[("n", &n)]);
            let edited =
                form(ui, level + 1, &title, |ui| Some(one_time_fields(ui, cx, &prefix, &n, item, currency, drawn)));
            if let (Some(edited), Some(slot)) = (edited, next.one_time.get_mut(at)) {
                *slot = edited;
            }
            let label = trf("Remove one-time contribution {n}", &[("n", &n)]);
            drawn.remove_button(ui, DraftPart::OneTime(item.key()), &label);
        }
        drawn.add_button(ui, ContributionKind::OneTime, tr("Add a one-time contribution"));
    });
    form(ui, level, tr("Employer contributions"), |ui| match &task.draft.employer {
        None => {
            Text::new(tr("No employer contributions.")).shade(Shade::Muted).show(ui);
            drawn.add_button(ui, ContributionKind::Employer, tr("Add employer contributions"));
        }
        Some(employer) => {
            if let Some(edited) = employer_fields(ui, cx.buffers, &prefix, employer, drawn) {
                next.employer = Some(edited);
            }
            drawn.remove_button(ui, DraftPart::Employer, tr("Remove the employer's contributions"));
        }
    });
    next
}

/// A recurring contribution's fields: its name, how its amount is worked out and that amount, and when it starts and
/// ends. A new kind of amount starts empty: none is made up.
fn recurring_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    n: &str,
    item: &RecurringDraft,
    currency: &str,
    drawn: &mut Drawn<'_>,
) -> RecurringDraft {
    let p = recurring_prefix(prefix, item.key());
    let mut next = item.clone();
    let label = trf("Contribution {n}: name", &[("n", n)]);
    let key = field_key(&p, 1);
    let (typed, id) = text_field_at(ui, &label, cx.buffers, &key, &item.name);
    drawn.field(&key, id);
    if let Some(name) = typed {
        next.name = name;
    }
    let label = trf("Contribution {n}: amount", &[("n", n)]);
    if let Some(picked) = choice(ui, &label, item.rule, &rule_entries())
        && picked != item.rule
    {
        next.rule = picked;
        next.value = None;
    }
    // The value field's key moves with the kind, so a share is never shown as an amount.
    let (label, key, kind) = match next.rule {
        RuleKind::Share => (trf("Contribution {n}: share of earnings", &[("n", n)]), field_key(&p, 3), Number::Percent),
        RuleKind::Amount => (
            trf("Contribution {n}: yearly amount, in today's money", &[("n", n)]),
            field_key(&p, 4),
            Number::Money(currency),
        ),
        RuleKind::Most => (String::new(), String::new(), Number::Plain),
    };
    if next.rule != RuleKind::Most {
        let max = (next.rule == RuleKind::Share).then_some(1.0);
        let input = NumberInput::new(&label, &key, next.value, kind).range(Some(0.0), max);
        let (typed, id) = number_field_at(ui, cx.buffers, input);
        drawn.field(&key, id);
        if let Some(value) = typed {
            next.value = value;
        }
    }
    let label = trf("Contribution {n}: starts", &[("n", n)]);
    if let Some(start) = date_in(ui, cx, &label, &field_key(&p, 5), &item.start) {
        next.start = start;
    }
    let label = trf("Contribution {n}: ends", &[("n", n)]);
    if let Some(end) = date_in(ui, cx, &label, &field_key(&p, 6), &item.end) {
        next.end = end;
    }
    next
}

/// A one-time contribution's fields: its name, amount and when it is paid.
fn one_time_fields(
    ui: &mut Ui,
    cx: &mut Ctx<'_>,
    prefix: &str,
    n: &str,
    item: &OneTimeDraft,
    currency: &str,
    drawn: &mut Drawn<'_>,
) -> OneTimeDraft {
    let p = one_time_prefix(prefix, item.key());
    let mut next = item.clone();
    let label = trf("One-time contribution {n}: name", &[("n", n)]);
    let key = field_key(&p, 1);
    let (typed, id) = text_field_at(ui, &label, cx.buffers, &key, &item.name);
    drawn.field(&key, id);
    if let Some(name) = typed {
        next.name = name;
    }
    let label = trf("One-time contribution {n}: amount, in today's money", &[("n", n)]);
    let key = field_key(&p, 2);
    let input = NumberInput::new(&label, &key, item.amount, Number::Money(currency)).range(Some(0.0), None);
    let (typed, id) = number_field_at(ui, cx.buffers, input);
    drawn.field(&key, id);
    if let Some(amount) = typed {
        next.amount = amount;
    }
    let label = trf("One-time contribution {n}: paid", &[("n", n)]);
    if let Some(date) = date_in(ui, cx, &label, &field_key(&p, 3), &item.date) {
        next.date = date;
    }
    next
}

/// The employer's share and its matching tiers, each tier with its remove button and then the button that adds one. The
/// tiers are advanced (#429 row 56): folded away, open when there is one or a problem with one. The employer as the
/// committed edits make it, if they changed it.
fn employer_fields(
    ui: &mut Ui,
    buffers: &mut Buffers,
    prefix: &str,
    employer: &EmployerDraft,
    drawn: &mut Drawn<'_>,
) -> Option<EmployerDraft> {
    let mut next = employer.clone();
    let key = field_key(&employer_prefix(prefix), 1);
    let input = NumberInput::new(tr("Employer's share of earnings"), &key, employer.share, Number::Percent)
        .range(Some(0.0), Some(1.0))
        .help(tr("Paid whatever the employee pays."));
    let (typed, id) = number_field_at(ui, buffers, input);
    drawn.field(&key, id);
    if let Some(share) = typed {
        next.share = share;
    }
    let tier_keys: Vec<String> = employer
        .tiers
        .iter()
        .flat_map(|t| [field_key(&tier_prefix(prefix, t.key()), 1), field_key(&tier_prefix(prefix, t.key()), 2)])
        .collect();
    let mut tiers: Vec<TierDraft> = employer.tiers.clone();
    let mut body = |ui: &mut Ui, buffers: &mut Buffers| {
        for (at, tier) in employer.tiers.iter().enumerate() {
            let n = (at + 1).to_string();
            let p = tier_prefix(prefix, tier.key());
            let label = trf("Matching tier {n}: share of earnings the employee pays", &[("n", &n)]);
            let key = field_key(&p, 1);
            let input = NumberInput::new(&label, &key, tier.employee, Number::Percent).range(Some(0.0), Some(1.0));
            let (typed, id) = number_field_at(ui, buffers, input);
            drawn.field(&key, id);
            if let (Some(value), Some(slot)) = (typed, tiers.get_mut(at)) {
                slot.employee = value;
            }
            let label = trf("Matching tier {n}: share of that the employer matches", &[("n", &n)]);
            let key = field_key(&p, 2);
            let input = NumberInput::new(&label, &key, tier.matched, Number::Percent).range(Some(0.0), None);
            let (typed, id) = number_field_at(ui, buffers, input);
            drawn.field(&key, id);
            if let (Some(value), Some(slot)) = (typed, tiers.get_mut(at)) {
                slot.matched = value;
            }
            let label = trf("Remove matching tier {n}", &[("n", &n)]);
            drawn.remove_button(ui, DraftPart::Tier(tier.key()), &label);
        }
        drawn.add_button(ui, ContributionKind::Tier, tr("Add a matching tier"));
        // An edit changes a tier, never whether there is one.
        None
    };
    let questions = Questions { valued: !employer.tiers.is_empty(), alerts: tier_keys, body: &mut body };
    questions_fold(ui, &field_key(&employer_prefix(prefix), 9), tr("Advanced: matching tiers"), questions, buffers);
    next.tiers = tiers;
    (next != *employer).then_some(next)
}

/// The fold "About contributions" (docs/ui-style-guide.md §5), after the task's sections, under which it nests: how the
/// rules' yearly limits and a contribution's yearly rise are treated, which the task does not ask (#480). Closed at
/// first. When a contribution of the account chosen changes each year in a way the task keeps but does not show, a line
/// at the task's top says so and points here, so that is not hidden (rule 15).
fn about_contributions(ui: &mut Ui) {
    let title = tr("About contributions");
    Section::new(title.to_owned()).id_salt("about_contributions").initially_open(false).show(ui, |ui, _| {
        Text::new(tr("The rules' yearly limits apply when the plan is projected.")).shade(Shade::Muted).show(ui);
        Text::new(tr("How a contribution rises each year is kept as it is: it can be changed from retirecraft-cli and over MCP with set_policy. A new contribution, or one whose amount is changed to another kind, grows with prices and has no yearly step-up."))
            .shade(Shade::Muted)
            .show(ui);
    });
}
