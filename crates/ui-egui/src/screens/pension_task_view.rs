//! The view of Income's "Add or change a pension income" task (#572, [`super::pension_task`]): its task screen, drawn
//! in the hub's place inside the [`TaskFrame`] (docs/ui-style-guide.md §4). It reads the [`IncomeModel`] and turns what
//! the user does into [`IncomeIntent`]s; it changes nothing itself.

use super::fields::{Buffers, Ctx, ask_remove_button, choice_at, form};
use super::income::{IncomeIntent, IncomeModel, Item};
use super::income_view::{StreamUse, stream_body, task_notices};
use super::pension_income_view::{self, About};
use super::pension_task::{PensionDraft, PensionField, PensionIntent, PensionItem, PensionKind, PensionTask};
use super::task::{FrameDrawn, TaskFrame, TaskWords, which_item};
use crate::flat;
use crate::i18n::{tr, trf};
use crate::outline;
use craft::egui::{Id, Ui};
use craft::theme::variant::Tone;
use craft::ui::contract::{Entry, Props as _, Show as _};
use craft::ui::display::{Shade, Text};
use craft::ui::notices::Notice;
use std::collections::BTreeMap;

/// The key prefix the task's fields keep what is typed under: the pension income's id, with a mark of its own for each
/// kind, or the new item mark with the draft's serial for a new one, so the fields of two drafts never share what is
/// typed.
pub(super) fn prefix(task: &PensionTask) -> String {
    match &task.which {
        Some(PensionItem::Pack(id)) => format!("&{id}"),
        Some(PensionItem::Fixed(id)) => format!("*{id}"),
        None => format!("+#{}", task.serial()),
    }
}

/// What the task screen drew and was asked in one pass.
pub(super) struct Page {
    /// What the user asked.
    pub intents: Vec<IncomeIntent>,
    /// The Remove button of the pension income chosen, for the focus to go back to.
    pub remove: Option<Id>,
    /// What the frame drew and was asked.
    pub frame: FrameDrawn,
    /// The link to add a pension pot on Assets and debts was pressed (#573).
    pub to_pots: bool,
}

/// The "Add or change a pension income" task screen: first which pension income, each by its name with its kind and
/// who it is paid to, then a new one, with Remove for one chosen; then its kind, chosen for a new one and said for one
/// chosen, and its kind's fields; then the confirm button, named for what it does, and Cancel.
pub(super) fn page(
    ui: &mut Ui,
    model: &IncomeModel,
    cx: &mut Ctx<'_>,
    frame: &mut TaskFrame,
    focus_choice: bool,
    task: &PensionTask,
) -> Page {
    let words = TaskWords {
        heading: tr("Income: add or change a pension income").to_owned(),
        back: trf("Back to {hub}", &[("hub", tr("Income"))]),
        confirm: if task.which.is_some() { tr("Save the changes") } else { tr("Add the pension income") }.to_owned(),
    };
    let mut intents = Vec::new();
    let mut remove = None;
    let mut to_pots = false;
    let drawn = frame.show(ui, &words, |ui| {
        let whole = match &task.problem {
            Some((PensionField::Whole | PensionField::Decisions, why)) => Some(why.as_str()),
            _ => None,
        };
        task_notices(ui, model, whole);
        if let Some(why) = model.kinds_problem() {
            Notice::new(Tone::Warn, why.to_owned()).show(ui);
        }
        // Kept over a link with what was typed: why, at the top of the task.
        if let Some(why) = &task.kept {
            Notice::new(Tone::Info, why.clone()).show(ui);
        }
        let label = tr("Which pension income");
        if let Some(which) = which_item(ui, label, &model.pension_items(), true, &task.which, focus_choice, None) {
            intents.push(IncomeIntent::Pension(PensionIntent::Choose(which)));
        }
        if let Some(which) = &task.which {
            let (button, pressed) = ask_remove_button(ui, tr("Remove the pension income…"));
            remove = Some(button);
            if pressed {
                intents.push(IncomeIntent::AskRemove(match which {
                    PensionItem::Pack(id) => Item::Entitlement(id.clone()),
                    PensionItem::Fixed(id) => Item::Stream(id.clone()),
                }));
            }
        }
        if let Some(next) = fields(ui, model, cx, task, &mut to_pots) {
            intents.push(IncomeIntent::Pension(PensionIntent::Edit(Box::new(next))));
        }
    });
    Page { intents, remove, frame: drawn, to_pots }
}

/// The kinds the kind choice offers, each named as the pack names it, with what it does as its tooltip.
fn kind_entries(model: &IncomeModel) -> Vec<Entry<PensionKind>> {
    model.pension_kind_choices().into_iter().map(|k| Entry::new(k.key, k.name).description(k.description)).collect()
}

/// The owner choices of a pension income: each person, and `current` when it is not among them, such as none yet
/// chosen.
fn owner_entries(model: &IncomeModel, current: &str) -> Vec<Entry<String>> {
    let mut entries: Vec<Entry<String>> =
        model.people().iter().map(|p| Entry::new(p.id.clone(), p.name.clone())).collect();
    if !model.people().iter().any(|p| p.id == current) {
        let name = if current.is_empty() { tr("No one chosen").to_owned() } else { model.person_name(current) };
        entries.push(Entry::new(current.to_owned(), name));
    }
    entries
}

/// The task's fields, under a group named for the pension income, or "New pension income": first its kind, then its
/// kind's own fields. A pension income of the pack's kind asks what [`pension_income_view::fields`] asks; one paying a
/// fixed yearly amount asks its name, who it is paid to, its yearly amount, when it starts and ends and how it rises,
/// as an income does ([`stream_body`]). Each is keyed under the task's prefix. The new draft when a field committed;
/// `to_pots` is set when the kind's link to Assets and debts was pressed.
fn fields(
    ui: &mut Ui,
    model: &IncomeModel,
    cx: &mut Ctx<'_>,
    task: &PensionTask,
    to_pots: &mut bool,
) -> Option<PensionDraft> {
    let draft = &task.draft;
    let prefix = prefix(task);
    let title = match &task.which {
        Some(which) => model.pension_name(which),
        None => tr("New pension income").to_owned(),
    };
    let owner_alert = match &task.problem {
        Some((PensionField::Owner, why)) => Some(why.as_str()),
        _ => None,
    };
    let next = form(ui, outline::SUBSECTION_LEVEL, &title, |ui| {
        // The kind comes first: what else is asked depends on it.
        if let Some(kind) = kind_field(ui, model, task, to_pots) {
            return Some(model.pension_with_kind(draft, &kind));
        }
        match draft {
            PensionDraft::Pack(income) => {
                let mut next = income.clone();
                pack_fields(ui, model, cx.buffers, task, (&prefix, owner_alert), &mut next);
                Some(PensionDraft::Pack(next))
            }
            PensionDraft::Fixed(stream) => {
                let currency = model.currency().to_owned();
                let paid_to = stream.owner.as_deref().map(|o| model.person_name(o)).unwrap_or_default();
                let use_ = StreamUse::Pension { alert: owner_alert, paid_to: &paid_to };
                let next = stream_body(ui, cx, &prefix, stream, &currency, use_);
                Some(PensionDraft::Fixed(next))
            }
        }
    });
    next.filter(|next| next != draft)
}

/// The task's kind: for a new pension income, chosen among the pack's kinds and a pension paying a fixed yearly amount,
/// with what the kind chosen does said under it; for one chosen, said as text, since its fields belong to its kind.
/// Either way, where a pension pot goes instead follows, with its link. The kind picked, when another was; `to_pots` is
/// set when the link was pressed.
fn kind_field(ui: &mut Ui, model: &IncomeModel, task: &PensionTask, to_pots: &mut bool) -> Option<PensionKind> {
    let picked = kind_choice(ui, model, task);
    // Whatever has a balance is entered on Assets and debts (the lead's ruling, #570): said where a user looks for it.
    Text::new(tr("A pension pot or retirement account, with a balance you draw from, is added on Assets and debts."))
        .shade(Shade::Muted)
        .show(ui);
    let link = flat::icon_button(tr("Add a pension pot or retirement account on Assets and debts"), flat::ADD)
        .description(tr("Opens Assets and debts with a new account's form."))
        .show(ui);
    *to_pots |= link.clicks > 0;
    picked
}

/// The kind choice of a new pension income, with what the kind chosen does under it, or the kind of one chosen, as
/// text. The kind picked, when another was.
fn kind_choice(ui: &mut Ui, model: &IncomeModel, task: &PensionTask) -> Option<PensionKind> {
    let kind = task.draft.kind();
    let choices = model.pension_kind_choices();
    let description = choices.iter().find(|c| c.key == kind).map(|c| c.description.clone());
    if task.which.is_some() {
        Text::new(trf("Kind: {kind}", &[("kind", &model.pension_kind_name(&kind))])).show(ui);
        // A pension income of the pack's kind says so with who it is paid to, which is fixed too.
        if kind == PensionKind::Fixed {
            Text::new(tr("To change the kind, remove the pension income and add it again."))
                .shade(Shade::Muted)
                .show(ui);
        }
        return None;
    }
    let (picked, _) = choice_at(ui, tr("Kind"), kind.clone(), &kind_entries(model));
    if let Some(description) = description {
        Text::new(description).shade(Shade::Muted).show(ui);
    }
    picked.filter(|picked| *picked != kind)
}

/// A pension income of the pack's kind's fields, as [`pension_income_view::fields`] shows them, keyed under the task's
/// prefix, with `owner_alert` said beside who it is paid to. Each committed edit is put into `next`.
fn pack_fields(
    ui: &mut Ui,
    model: &IncomeModel,
    buffers: &mut Buffers,
    task: &PensionTask,
    (prefix, owner_alert): (&str, Option<&str>),
    next: &mut super::pension_income::PensionIncomeDraft,
) {
    let PensionDraft::Pack(draft) = &task.draft else { return };
    let owners = owner_entries(model, &draft.owner);
    let paid_to = model.person_name(&draft.owner);
    let decisions = model.pension_decisions(task);
    let alerts = if decisions.is_some() { model.pension_alerts() } else { BTreeMap::new() };
    let plan = (model.scenario_id(), model.scenario_name());
    let about = About {
        prefix,
        existing: task.which.is_some(),
        kind: super::pension_income::kind(model.pension_kinds(), &draft.kind),
        owners: &owners,
        paid_to: &paid_to,
        owner_alert,
        decisions,
        alerts,
        plan: (&plan.0, &plan.1),
        currency: model.currency(),
    };
    pension_income_view::fields(ui, buffers, &about, draft, next);
}
