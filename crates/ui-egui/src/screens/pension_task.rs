//! The Income hub's "Add or change a pension income" task (docs/ui-style-guide.md §4, #572): which pension income, or a
//! new one, and its fields. Whatever pays a yearly amount is entered on Income, and whatever has a balance on Assets and
//! debts (the lead's ruling on #570), so the pension incomes that were in "Add or change an account" (#461) are here.
//! Plain Rust: no egui; the view is [`super::pension_task_view`].
//!
//! A pension income is one of two kinds, and the task's kind choice offers both, the pack's first:
//! - one of the pack's pension-income kinds (its entitlement kinds, named as the pack names them, P2), which follows
//!   its scheme's rules. Its draft, fields and commands are [`super::pension_income`]'s, whose [`Host`] this task is;
//! - "A pension paying a fixed yearly amount": an income stream of the plan whose character is `defined_benefit`,
//!   added and changed through `add_stream` and `update_stream`, the commands "Add or change an income" uses. It pays the
//!   amount given and nothing more.
//!
//! The kind is fixed once the item exists. Nothing reaches the household until the task is confirmed, through the
//! commands the CLI and MCP use (AGENTS.md rule 14).

use super::common::{Outcome, commit, new_id};
use super::data::{
    Boundary, EntitlementItem, EntitlementSpec, FieldSet, Growth, HouseholdData, IncomeCharacter, PutStream,
    SpendingClass, StreamDirection, StreamItem, StreamKind, args,
};
use super::fields::{missing_fields, pack_defaults};
use super::income::{IncomeModel, StreamDraft};
use super::pension_income::{self, Host, PensionIncomeDraft, PensionIncomeField};
use super::task::{TaskPlace, TileStatus, WhichItem};
use crate::i18n::{tr, tr_text, trf, trn};
use crate::shell::ShellModel;
use retirecraft_ops::scenarios::{ADD_STREAM, UPDATE_STREAM};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A pension income the task's first question chooses among.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PensionItem {
    /// One of the household's entitlements, of a pension-income kind of the pack, by its id.
    Pack(String),
    /// One of the plan's pensions paying a fixed yearly amount, an income stream, by its id.
    Fixed(String),
}

/// A kind the task offers a new pension income.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PensionKind {
    /// A pension-income kind of the pack, by its id.
    Pack(String),
    /// A pension paying a fixed yearly amount.
    Fixed,
}

/// One kind the task offers, with its name and what it does, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PensionKindChoice {
    /// The kind.
    pub key: PensionKind,
    /// Its name: the pack's, through the catalogue, for a kind of the pack.
    pub name: String,
    /// How it differs from the other kinds, said under the choice and as its entry's tooltip.
    pub description: String,
}

/// What a pension income of the pack's kind does, in plain words: it follows its scheme's rules.
fn pack_description() -> &'static str {
    tr("Follows the rules of its scheme: when it can start, how it rises each year, and what continues to a survivor.")
}

/// What a pension paying a fixed yearly amount does, in plain words: what it is given, and nothing more.
fn fixed_description() -> &'static str {
    tr(
        "Pays the yearly amount you give, from when it starts until it ends, rising as you choose. No other rules apply.",
    )
}

/// The name of the kind of a pension paying a fixed yearly amount.
pub fn fixed_name() -> &'static str {
    tr("A pension paying a fixed yearly amount")
}

/// The kinds the task offers a new pension income (#572): the pack's pension-income kinds `kinds` first, in the pack's
/// order and named as the pack names them (P2), then a pension paying a fixed yearly amount.
pub fn kind_choices(kinds: &[EntitlementSpec]) -> Vec<PensionKindChoice> {
    let pack = kinds.iter().map(|k| PensionKindChoice {
        key: PensionKind::Pack(k.id.clone()),
        name: tr_text(&k.label_key),
        description: pack_description().to_owned(),
    });
    let fixed = PensionKindChoice {
        key: PensionKind::Fixed,
        name: fixed_name().to_owned(),
        description: fixed_description().to_owned(),
    };
    pack.chain([fixed]).collect()
}

/// A pension income as the task's draft holds it: of the pack's kind, or paying a fixed yearly amount.
#[derive(Clone, Debug, PartialEq)]
pub enum PensionDraft {
    /// Of a pension-income kind of the pack.
    Pack(PensionIncomeDraft),
    /// Paying a fixed yearly amount: an income stream whose character is `defined_benefit`.
    Fixed(StreamDraft),
}

impl PensionDraft {
    /// Its kind.
    pub fn kind(&self) -> PensionKind {
        match self {
            PensionDraft::Pack(draft) => PensionKind::Pack(draft.kind.clone()),
            PensionDraft::Fixed(_) => PensionKind::Fixed,
        }
    }

    /// Its name, as typed.
    pub fn name(&self) -> &str {
        match self {
            PensionDraft::Pack(draft) => &draft.name,
            PensionDraft::Fixed(draft) => &draft.name,
        }
    }

    /// Who it is paid to, by id; `None` while no one is chosen.
    pub fn owner(&self) -> Option<&str> {
        match self {
            PensionDraft::Pack(draft) => Some(draft.owner.as_str()).filter(|o| !o.is_empty()),
            PensionDraft::Fixed(draft) => draft.owner.as_deref(),
        }
    }
}

/// Which field of the task a problem is about, so it is said beside that field (docs/ui-style-guide.md §4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PensionField {
    /// The name.
    Name,
    /// Who it is paid to.
    Owner,
    /// The yearly amount of a pension paying a fixed yearly amount.
    Amount,
    /// The decisions of a pension income of the pack's kind: each unanswered one says so beside it.
    Decisions,
    /// The task as a whole: the pension income chosen, the plan or the household.
    Whole,
}

/// The pension income the task's change was made over, as it was when it was chosen: once the household holds it
/// otherwise, the task closes, and its confirm refuses.
#[derive(Clone, Debug, PartialEq)]
enum Stored {
    /// Of the pack's kind, with the plan's decisions about it.
    Pack(EntitlementItem, Value),
    /// Paying a fixed yearly amount.
    Fixed(StreamItem),
}

/// The "Add or change a pension income" task: which pension income it changes, or a new one, and the draft of its
/// fields. Nothing reaches the household until it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub struct PensionTask {
    /// The pension income it changes; `None` for a new one.
    pub which: Option<PensionItem>,
    /// The fields as the task holds them.
    pub draft: PensionDraft,
    /// The fields as they were when the pension income was chosen, or where a new one starts.
    start: PensionDraft,
    /// Why the last confirm was refused, and the field it is about.
    pub problem: Option<(PensionField, String)>,
    /// Why a link to another task found this one holding something typed and kept it, said at its top.
    pub kept: Option<String>,
    /// The pension income as it was when it was chosen.
    stored: Option<Stored>,
    /// The household, the plan and the what-if mode it was opened in, which it belongs to.
    place: TaskPlace,
    /// Whether the confirm was refused for a decision left unanswered: each one still unanswered says so beside it.
    decisions_asked: bool,
    /// Moves on each time the draft starts afresh: an item chosen, or a new kind.
    serial: u64,
}

impl PensionTask {
    /// Whether the draft differs from the pension income chosen, or from where a new one starts.
    pub fn changed(&self) -> bool {
        self.draft != self.start
    }

    /// Whether `draft` differs from the pension income chosen, or from where a new one starts: for a draft edited in
    /// the pass that is not yet the task's.
    pub fn differs(&self, draft: &PensionDraft) -> bool {
        *draft != self.start
    }

    /// Moves on each time the draft starts afresh.
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The household, the plan and the what-if mode the task belongs to.
    pub(super) fn place(&self) -> &TaskPlace {
        &self.place
    }
}

/// Something the user asked of the "Add or change a pension income" task.
#[derive(Clone, Debug, PartialEq)]
pub enum PensionIntent {
    /// Open the task, on a new pension income.
    Open,
    /// Choose the pension income to change, or `None` for a new one: its fields show its values.
    Choose(Option<PensionItem>),
    /// The draft changed (boxed, as a draft is far larger than the other intents).
    Edit(Box<PensionDraft>),
    /// Confirm: add the new pension income, or save the changes to the one chosen.
    Confirm,
    /// Close the task, dropping its draft.
    Close,
}

/// The names of the task's items, in the order its first question lists them: the pack's pension incomes, then the
/// pensions paying a fixed yearly amount.
fn pension_names(entitlements: &[EntitlementItem], fixed: &[&StreamItem]) -> Vec<(PensionItem, String)> {
    let pack = entitlements.iter().map(|e| (PensionItem::Pack(e.id.clone()), e.name.clone()));
    let fixed = fixed.iter().map(|s| (PensionItem::Fixed(s.id.clone()), s.name.clone()));
    pack.chain(fixed).collect()
}

/// The name of item `which` among `names` ([`pension_names`]): its own, or, when another pension income has the same
/// name, that name with its place among them, "Pension (2)", so no two choices share a name.
fn named_apart(names: &[(PensionItem, String)], which: &PensionItem) -> String {
    let Some((_, name)) = names.iter().find(|(held, _)| held == which) else { return String::new() };
    let alike: Vec<&PensionItem> = names.iter().filter(|(_, n)| n == name).map(|(held, _)| held).collect();
    if alike.len() < 2 {
        return name.clone();
    }
    let n = alike.iter().position(|held| *held == which).map_or(1, |at| at + 1);
    trf("{name} ({n})", &[("name", name), ("n", &n.to_string())])
}

/// Whether `stream` is a pension paying a fixed yearly amount: an income of the defined-benefit character.
pub fn is_fixed_pension(stream: &StreamItem) -> bool {
    stream.direction == StreamDirection::Income && stream.character == IncomeCharacter::DefinedBenefit.code()
}

impl IncomeModel {
    /// The "Add or change a pension income" task, while it is open.
    pub fn pension_task(&self) -> Option<&PensionTask> {
        self.pension.as_ref()
    }

    /// The pack's pension-income kinds: its entitlement kinds.
    pub fn pension_kinds(&self) -> &[EntitlementSpec] {
        &self.pension_kinds
    }

    /// Why the pack's pension-income kinds could not be read, while it stands: the task then offers only a pension
    /// paying a fixed yearly amount, and says why.
    pub fn kinds_problem(&self) -> Option<&str> {
        self.kinds_problem.as_deref()
    }

    /// The kinds the task offers a new pension income: the pack's first, then a pension paying a fixed yearly amount.
    pub fn pension_kind_choices(&self) -> Vec<PensionKindChoice> {
        kind_choices(&self.pension_kinds)
    }

    /// The name of pension-income kind `kind`: the pack's, through the catalogue; its id for a kind the pack does not
    /// list.
    pub fn pension_kind_name(&self, kind: &PensionKind) -> String {
        match kind {
            PensionKind::Pack(id) => pension_income::kind_name(&self.pension_kinds, id),
            PensionKind::Fixed => fixed_name().to_owned(),
        }
    }

    /// The current plan's pensions paying a fixed yearly amount: its incomes of the defined-benefit character, which the
    /// pension task holds (#572).
    pub fn fixed_pensions(&self) -> Vec<&StreamItem> {
        self.streams().into_iter().filter(|s| is_fixed_pension(s)).collect()
    }

    /// The names of the task's items, as the household holds them now.
    fn pension_item_names(&self) -> Vec<(PensionItem, String)> {
        pension_names(self.entitlements(), &self.fixed_pensions())
    }

    /// The name the task's first question gives pension income `which`: the removal question, what is announced, the
    /// heading and the tile use it too. One no longer held is named by a word, never its id.
    pub fn pension_name(&self, which: &PensionItem) -> String {
        let names = self.pension_item_names();
        if names.iter().any(|(held, _)| held == which) {
            named_apart(&names, which)
        } else {
            tr("this pension income").to_owned()
        }
    }

    /// The items the task's first question offers, each by its name with its kind and who it is paid to as the detail:
    /// the pack's pension incomes, then the plan's pensions paying a fixed yearly amount.
    pub fn pension_items(&self) -> Vec<WhichItem<PensionItem>> {
        let names = self.pension_item_names();
        let detail = |kind: &str, owner: Option<&str>| match owner {
            Some(owner) => trf("{kind}, paid to {owner}", &[("kind", kind), ("owner", &self.person_name(owner))]),
            None => trf("{kind}, paid to no one chosen", &[("kind", kind)]),
        };
        let pack = self.entitlements().iter().map(|e| {
            let key = PensionItem::Pack(e.id.clone());
            let kind = pension_income::kind_name(&self.pension_kinds, &e.kind);
            WhichItem { name: named_apart(&names, &key), detail: detail(&kind, Some(&e.owner)), key }
        });
        let fixed = self.fixed_pensions().into_iter().map(|s| {
            let key = PensionItem::Fixed(s.id.clone());
            WhichItem { name: named_apart(&names, &key), detail: detail(fixed_name(), s.owner.as_deref()), key }
        });
        pack.chain(fixed).collect()
    }

    /// The status of the "Add or change a pension income" tile (docs/ui-style-guide.md §3): it needs attention while a
    /// pension paying a fixed yearly amount ends before it starts, since it pays nothing; otherwise how many pension
    /// incomes there are, of either kind.
    pub fn pension_tile_status(&self) -> TileStatus {
        let backwards: Vec<&StreamItem> =
            self.fixed_pensions().into_iter().filter(|s| self.ends_before_start(s)).collect();
        if let [one] = backwards.as_slice() {
            let name = self.pension_name(&PensionItem::Fixed(one.id.clone()));
            return TileStatus::Attention(trf("{name} ends before it starts", &[("name", &name)]));
        }
        if !backwards.is_empty() {
            return TileStatus::Attention(trn(
                u64::try_from(backwards.len()).unwrap_or(u64::MAX),
                "{n} pension income ends before it starts",
                "{n} pension incomes end before they start",
            ));
        }
        match self.entitlements().len() + self.fixed_pensions().len() {
            0 => TileStatus::Nothing,
            n => TileStatus::Count(trn(
                u64::try_from(n).unwrap_or(u64::MAX),
                "{n} pension income",
                "{n} pension incomes",
            )),
        }
    }

    /// Whether the household has a plan: only then is a new pension income given decisions, and its task asks them.
    fn has_plans(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.household.scenarios.is_empty())
    }

    /// The decisions the task asks of its pension income of the pack's kind: in every plan for a new one, in this plan
    /// for one chosen. `None` for a pension paying a fixed yearly amount, which takes none.
    pub fn pension_decisions(&self, task: &PensionTask) -> Option<&FieldSet> {
        match &task.draft {
            PensionDraft::Pack(draft) => {
                pension_income::decisions_of(&self.pension_kinds, &draft.kind, self.has_plans())
            }
            PensionDraft::Fixed(_) => None,
        }
    }

    /// Why each decision of the task's pension income is not yet answered, by the field's name: said beside its input
    /// once a confirm was refused for it, until it is answered.
    pub fn pension_alerts(&self) -> BTreeMap<String, String> {
        let Some(task) = self.pension.as_ref().filter(|t| t.decisions_asked) else { return BTreeMap::new() };
        let (Some(fields), PensionDraft::Pack(draft)) = (self.pension_decisions(task), &task.draft) else {
            return BTreeMap::new();
        };
        let why = |field: &str| match &task.which {
            None => trf("{field} needs an answer before the pension income can be added.", &[("field", field)]),
            Some(_) => trf("{field} needs an answer before the changes can be saved.", &[("field", field)]),
        };
        missing_fields(fields, &Value::Object(draft.policy.clone()))
            .into_iter()
            .map(|f| (f.name.clone(), why(&tr_text(&f.label_key))))
            .collect()
    }

    /// The plan's decisions about pension income `id` of the pack's kind, as read: an empty object when it has none.
    pub fn pension_policy(&self, id: &str) -> Value {
        match &self.reading {
            Some(reading) => pension_income::policy_in(&reading.household, &self.scenario_id(), id),
            None => super::data::empty_object(),
        }
    }

    /// Who a new pension income is paid to: the household's one person; with two, no one, for the user to choose.
    fn new_owner(&self) -> Option<String> {
        match self.people() {
            [one] => Some(one.id.clone()),
            _ => None,
        }
    }

    /// Where a new pension income of `kind` starts: no name, paid to the household's one person or, with two, to no
    /// one yet, its kind's facts at their defaults and its decisions unmade. One paying a fixed yearly amount starts as
    /// a new income does, with no amount, from the start of the plan to its end, rising with prices.
    fn new_pension(&self, kind: &PensionKind) -> PensionDraft {
        match kind {
            PensionKind::Pack(id) => PensionDraft::Pack(PensionIncomeDraft {
                name: String::new(),
                owner: self.new_owner().unwrap_or_default(),
                kind: id.clone(),
                pack: pension_income::kind(&self.pension_kinds, id)
                    .map(|k| pack_defaults(&k.fields))
                    .unwrap_or_default(),
                policy: Map::new(),
            }),
            PensionKind::Fixed => PensionDraft::Fixed(StreamDraft {
                name: String::new(),
                owner: self.new_owner(),
                amount: None,
                start: Boundary::PlanStart,
                end: Boundary::PlanEnd,
                growth: Growth::Inflation { floor: None, cap: None },
                character: IncomeCharacter::DefinedBenefit.code(),
                kind: StreamKind::General,
                survivor: None,
            }),
        }
    }

    /// `draft` given kind `kind`, as a new pension income of that kind starts, with the name and who it is paid to that
    /// `draft` holds: what the kind choice asks for.
    pub fn pension_with_kind(&self, draft: &PensionDraft, kind: &PensionKind) -> PensionDraft {
        let mut fresh = self.new_pension(kind);
        match &mut fresh {
            PensionDraft::Pack(next) => {
                draft.name().clone_into(&mut next.name);
                next.owner = draft.owner().unwrap_or_default().to_owned();
            }
            PensionDraft::Fixed(next) => {
                draft.name().clone_into(&mut next.name);
                next.owner = draft.owner().map(str::to_owned);
            }
        }
        fresh
    }

    /// The kind a new pension income starts with: the pack's first, or, with none, a fixed yearly amount.
    fn first_kind(&self) -> PensionKind {
        self.pension_kinds.first().map_or(PensionKind::Fixed, |k| PensionKind::Pack(k.id.clone()))
    }

    /// The draft of pension income `which`, as the household holds it now.
    fn pension_draft(&self, which: &PensionItem) -> Option<PensionDraft> {
        match which {
            PensionItem::Pack(id) => {
                let income = self.entitlements().iter().find(|e| &e.id == id)?;
                Some(PensionDraft::Pack(PensionIncomeDraft::of(income, &self.pension_policy(id))))
            }
            PensionItem::Fixed(id) => {
                let stream = self.fixed_pensions().into_iter().find(|s| &s.id == id)?;
                Some(PensionDraft::Fixed(super::income::stream_draft_of(stream)))
            }
        }
    }

    /// Pension income `which` as the household holds it now, as the task keeps it to know whether it was changed
    /// elsewhere.
    fn pension_stored(&self, which: &PensionItem) -> Option<Stored> {
        match which {
            PensionItem::Pack(id) => {
                let income = self.entitlements().iter().find(|e| &e.id == id)?;
                Some(Stored::Pack(income.clone(), self.pension_policy(id)))
            }
            PensionItem::Fixed(id) => {
                self.fixed_pensions().into_iter().find(|s| &s.id == id).map(|s| Stored::Fixed(s.clone()))
            }
        }
    }

    /// Carries out what the user asked of the pension task, through the shell for anything that changes the household.
    pub(super) fn apply_pension(&mut self, shell: &mut ShellModel, intent: PensionIntent) {
        match intent {
            // A task with something typed is kept when this one is asked for, as Assets and debts' link does: what was
            // typed is not dropped, and the task kept says why (#573).
            PensionIntent::Open if self.typed() => self.keep_for_pension(),
            PensionIntent::Open => {
                self.close_other_tasks();
                let draft = self.new_pension(&self.first_kind());
                self.pension_serial += 1;
                self.pension = Some(PensionTask {
                    which: None,
                    draft: draft.clone(),
                    start: draft,
                    problem: None,
                    kept: None,
                    stored: None,
                    place: self.place.clone(),
                    decisions_asked: false,
                    serial: self.pension_serial,
                });
                self.problem = None;
            }
            PensionIntent::Choose(which) => self.choose_pension(which),
            PensionIntent::Edit(draft) => self.edit_pension(*draft),
            PensionIntent::Confirm => self.confirm_pension(shell),
            PensionIntent::Close => {
                self.pension = None;
                self.problem = None;
            }
        }
    }

    /// A link asked for another of the hub's tasks while this one holds something typed: it is kept as it is, and says
    /// why the task asked for is not shown, in the live region and at the top of the task.
    pub(super) fn keep_pension(&mut self) {
        let why = tr(
            "Add or change a pension income is still open with what was typed: save it or cancel it, then add the income.",
        );
        self.said.push(why.to_owned());
        if let Some(task) = self.pension.as_mut() {
            task.kept = Some(why.to_owned());
        }
    }

    /// A link asked for this task while one of the hub's tasks holds something typed: that one is kept as it is, and
    /// says why a new pension income is not shown, in the live region and at its top (#573).
    fn keep_for_pension(&mut self) {
        if let Some(task) = self.pension.as_mut().filter(|t| t.changed()) {
            let why = tr(
                "Add or change a pension income is still open with what was typed: save it or cancel it, then add the pension income.",
            );
            task.kept = Some(why.to_owned());
            self.said.push(why.to_owned());
        } else if let Some(task) = self.task.as_mut().filter(|t| t.changed()) {
            let why = tr(
                "Add or change an income is still open with what was typed: save it or cancel it, then add the pension income.",
            );
            task.kept = Some(why.to_owned());
            self.said.push(why.to_owned());
        } else if let Some(task) = self.annuity.as_mut().filter(|t| t.changed()) {
            let why = tr(
                "Add or change an annuity purchase is still open with what was typed: save it or cancel it, then add the pension income.",
            );
            task.kept = Some(why.to_owned());
            self.said.push(why.to_owned());
        }
    }

    /// Chooses in the task the pension income to change, or a new one: the fields show its values, and what was typed
    /// for the one before is dropped.
    fn choose_pension(&mut self, which: Option<PensionItem>) {
        let draft = match &which {
            Some(item) => self.pension_draft(item),
            None => Some(self.new_pension(&self.first_kind())),
        };
        let stored = which.as_ref().and_then(|item| self.pension_stored(item));
        let (Some(task), Some(draft)) = (self.pension.as_mut(), draft) else { return };
        self.pension_serial += 1;
        *task = PensionTask {
            which,
            draft: draft.clone(),
            start: draft,
            problem: None,
            kept: None,
            stored,
            place: task.place.clone(),
            decisions_asked: false,
            serial: self.pension_serial,
        };
        self.problem = None;
    }

    /// The task's draft changed. A new pension income given another kind starts afresh as that kind, keeping its name
    /// and who it is paid to: the old kind's facts and decisions would not fit it, and none is chosen for the person.
    /// One chosen keeps its kind, and who it is paid to when it is of the pack's kind.
    fn edit_pension(&mut self, draft: PensionDraft) {
        let Some((old, chosen)) = self.pension.as_ref().map(|t| (t.draft.clone(), t.which.is_some())) else { return };
        let draft = match (chosen, &old, draft) {
            (true, PensionDraft::Pack(was), PensionDraft::Pack(mut now)) => {
                now.kind.clone_from(&was.kind);
                now.owner.clone_from(&was.owner);
                PensionDraft::Pack(now)
            }
            (true, PensionDraft::Fixed(_), now @ PensionDraft::Fixed(_)) => now,
            // A chosen pension income is never made one of the other kind.
            (true, _, _) => return,
            (false, _, now) => now,
        };
        let new_kind = old.kind() != draft.kind();
        let draft = if new_kind {
            self.pension_serial += 1;
            self.pension_with_kind(&draft, &draft.kind())
        } else {
            draft
        };
        let serial = self.pension_serial;
        let Some(task) = self.pension.as_mut() else { return };
        if new_kind {
            task.decisions_asked = false;
            task.serial = serial;
            task.kept = None;
        }
        // The user is answering: what was said about the draft before no longer stands. A decision still unanswered
        // keeps saying so beside it.
        if old != draft {
            task.problem = None;
        }
        task.draft = draft;
    }

    /// Refuses the task's confirm: says why beside `field`, and announces it, since nothing else does (rule 21).
    fn refuse_pension(&mut self, field: PensionField, why: String) {
        self.said.push(why.clone());
        if let Some(task) = self.pension.as_mut() {
            task.problem = Some((field, why));
        }
    }

    /// Confirms the task, once it still belongs where it was opened, its pension income has a name and is paid to one
    /// of the household's people. A pension income of the pack's kind is added through `add_entitlement`, with every
    /// plan's decisions about it, or saved through `update_entitlement` and, for its decisions in this plan,
    /// `set_policy` ([`pension_income::add`], [`pension_income::save`]); one paying a fixed yearly amount through
    /// `add_stream` or `update_stream`. On success the task closes; on a refusal it stays open with its draft, and says
    /// why.
    fn confirm_pension(&mut self, shell: &mut ShellModel) {
        let Some(task) = self.pension.clone() else { return };
        // A second guard: nothing typed in one plan, household or mode is saved into another.
        if let Some(why) = task.place.refuses(&TaskPlace::of(shell)) {
            self.refuse_pension(PensionField::Whole, why.to_owned());
            return;
        }
        if task.draft.name().trim().is_empty() {
            self.refuse_pension(PensionField::Name, tr("Give the pension income a name.").to_owned());
            return;
        }
        if !task.draft.owner().is_some_and(|owner| self.people().iter().any(|p| p.id == owner)) {
            self.refuse_pension(PensionField::Owner, tr("Choose who it is paid to.").to_owned());
            return;
        }
        match (&task.which, &task.draft, &task.start) {
            (None, PensionDraft::Pack(draft), _) => pension_income::add(self, shell, draft),
            (Some(PensionItem::Pack(id)), PensionDraft::Pack(draft), PensionDraft::Pack(start)) => {
                let held = match &task.stored {
                    Some(Stored::Pack(was, policy)) => Some((was, policy)),
                    _ => None,
                };
                pension_income::save(self, shell, id, draft, start, held);
            }
            (None, PensionDraft::Fixed(draft), _) => self.add_fixed(shell, draft),
            (Some(PensionItem::Fixed(id)), PensionDraft::Fixed(draft), _) => self.save_fixed(shell, &task, id, draft),
            // The kind is fixed once it exists, so the draft is always of the kind chosen; were it not, nothing is saved.
            _ => self.refuse_pension(
                PensionField::Whole,
                tr("This pension income is of another kind now. Close the task and open it again.").to_owned(),
            ),
        }
    }

    /// The name the task gives the pension paying a fixed yearly amount `stream` once the plan holds it: in the place
    /// of the one of its id, or added after the rest.
    fn fixed_name_after(&self, stream: &StreamItem) -> String {
        let held = self.fixed_pensions();
        let mut after: Vec<&StreamItem> = held.iter().map(|s| if s.id == stream.id { stream } else { *s }).collect();
        if !held.iter().any(|s| s.id == stream.id) {
            after.push(stream);
        }
        named_apart(&pension_names(self.entitlements(), &after), &PensionItem::Fixed(stream.id.clone()))
    }

    /// Adds the new pension paying a fixed yearly amount `draft` to the current plan through `add_stream`, as an income
    /// of the defined-benefit character, once its yearly amount is typed: none is made up (rule 15).
    fn add_fixed(&mut self, shell: &mut ShellModel, draft: &StreamDraft) {
        let Some(amount) = draft.amount else {
            self.refuse_pension(PensionField::Amount, tr("Type the yearly amount.").to_owned());
            return;
        };
        let Some(scenario) = self.scenario() else {
            let why = tr("The household has no plan to add the pension income to.");
            self.refuse_pension(PensionField::Whole, why.to_owned());
            return;
        };
        let taken: Vec<&str> = scenario.streams.iter().map(|s| s.id.as_str()).collect();
        let id = new_id(&draft.name, &taken);
        let stream = StreamItem {
            id: id.clone(),
            name: draft.name.trim().to_owned(),
            owner: draft.owner.clone(),
            direction: StreamDirection::Income,
            annual_amount: amount,
            start: draft.start.clone(),
            end: draft.end.clone(),
            growth: draft.growth.clone(),
            survivor_percentage: draft.survivor.filter(|_| draft.owner.is_some()),
            kind: draft.kind,
            character: IncomeCharacter::DefinedBenefit.code(),
            class: SpendingClass::Essential,
            rest: Map::new(),
        };
        let done = trf(
            "Added the pension income {name} to {scenario}.",
            &[("name", &self.fixed_name_after(&stream)), ("scenario", &self.scenario_name())],
        );
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = args(&PutStream { household: &household, scenario: &scenario, stream: &stream });
        let outcome = commit(shell, self.reading.as_ref(), ADD_STREAM, request, &done);
        if self.took(outcome) {
            self.pension = None;
            self.say_if_backwards(shell, &id);
        }
    }

    /// Saves the changes `draft` holds to the pension paying a fixed yearly amount `id`, chosen in `task`, through
    /// `update_stream`, unless it was changed or removed elsewhere since it was chosen: then nothing is saved, as a
    /// backstop to the task closing when it is read so. The household is read fresh, as the pack's kind's save reads
    /// it: what is saved is put onto what is held now, never onto what the screen read before.
    fn save_fixed(&mut self, shell: &mut ShellModel, task: &PensionTask, id: &str, draft: &StreamDraft) {
        let Some(amount) = draft.amount else {
            self.refuse_pension(PensionField::Amount, tr("Type the yearly amount.").to_owned());
            return;
        };
        let Some(reading) = pension_income::fresh(self, shell) else { return };
        let plan = self.scenario_id();
        let held = reading
            .household
            .scenarios
            .iter()
            .find(|s| s.id == plan)
            .and_then(|s| s.streams.iter().find(|stream| stream.id == id).cloned());
        let Some(now) = held else {
            let why = trf(
                "This pension income is no longer in {scenario}. Choose another, or a new one.",
                &[("scenario", &self.scenario_name())],
            );
            self.refuse_pension(PensionField::Whole, why);
            return;
        };
        if task.stored != Some(Stored::Fixed(now.clone())) {
            let why = tr(
                "This pension income was changed elsewhere, so nothing was saved. Close the task and open it again.",
            );
            self.refuse_pension(PensionField::Whole, why.to_owned());
            return;
        }
        let next = StreamItem {
            name: draft.name.trim().to_owned(),
            owner: draft.owner.clone(),
            annual_amount: amount,
            start: draft.start.clone(),
            end: draft.end.clone(),
            growth: draft.growth.clone(),
            survivor_percentage: draft.survivor.filter(|_| draft.owner.is_some()),
            kind: draft.kind,
            ..now.clone()
        };
        if next == now {
            self.pension = None;
            self.said.push(tr("Nothing was changed.").to_owned());
            return;
        }
        let done = trf("Changed the pension income {name}.", &[("name", &self.fixed_name_after(&next))]);
        let (household, scenario) = (self.household(), self.scenario_id());
        let request = args(&PutStream { household: &household, scenario: &scenario, stream: &next });
        let outcome = commit(shell, Some(&reading), UPDATE_STREAM, request, &done);
        if self.took(outcome) {
            self.pension = None;
            self.say_if_backwards(shell, id);
        }
    }

    /// Closes the task once the pension income it changes is held otherwise than when it was chosen: changed or
    /// removed elsewhere, by an undo, another screen or the automation interface. Saving it would put back what was
    /// changed there. Only what the task changes counts: a change to another item leaves it open.
    pub(super) fn close_pension_if_changed_elsewhere(&mut self) {
        let Some(task) = &self.pension else { return };
        let Some(which) = &task.which else { return };
        let now = self.pension_stored(which);
        let same = match (&now, &task.stored) {
            (Some(Stored::Pack(now, policy_now)), Some(Stored::Pack(was, policy_was))) => {
                pension_income::same(now, was) && policy_now == policy_was
            }
            (Some(Stored::Fixed(now)), Some(Stored::Fixed(was))) => now == was,
            _ => false,
        };
        if same {
            return;
        }
        let said = if task.changed() {
            tr("This pension income was changed elsewhere, so its task was closed, and what was typed was not saved.")
        } else {
            tr("This pension income was changed elsewhere, so its task was closed.")
        };
        self.said.push(said.to_owned());
        self.pension = None;
        self.removal = None;
    }

    /// A removal confirmed: once it removed the pension income the task has chosen, the task closes, as there is
    /// nothing left in it to change.
    pub(super) fn pension_removed(&mut self, gone: &PensionItem) {
        if self.pension.as_ref().is_some_and(|task| task.which.as_ref() == Some(gone)) {
            self.pension = None;
        }
    }
}

/// The pension task is the host of a pension income's commands (#571, #572): it holds the draft, says why a confirm
/// was refused beside the field it is about, and names the pension income among the task's items.
impl Host for IncomeModel {
    fn decisions(&self, kind: &str) -> Option<&FieldSet> {
        pension_income::decisions_of(&self.pension_kinds, kind, self.has_plans())
    }

    fn refuse(&mut self, field: PensionIncomeField, why: String) {
        let field = match field {
            PensionIncomeField::Decisions => PensionField::Decisions,
            PensionIncomeField::Whole => PensionField::Whole,
        };
        self.refuse_pension(field, why);
    }

    fn ask_decisions(&mut self) {
        if let Some(task) = self.pension.as_mut() {
            task.decisions_asked = true;
        }
    }

    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        IncomeModel::took(self, outcome)
    }

    fn said(&mut self) -> &mut Vec<String> {
        &mut self.said
    }

    fn clear_problem(&mut self) {
        self.problem = None;
    }

    fn close(&mut self) {
        self.pension = None;
    }

    fn saved(&mut self, held: (EntitlementItem, Value), draft: &PensionIncomeDraft) {
        if let Some(task) = self.pension.as_mut() {
            task.stored = Some(Stored::Pack(held.0, held.1));
            if let PensionDraft::Pack(start) = &mut task.start {
                start.name.clone_from(&draft.name);
                start.pack.clone_from(&draft.pack);
            }
        }
    }

    fn name(&self, _household: &HouseholdData, incomes: &[EntitlementItem], id: &str) -> String {
        named_apart(&pension_names(incomes, &self.fixed_pensions()), &PensionItem::Pack(id.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    //! The confirm's own guards for a pension income (#461, moved here with the task, #572): an integration test reaches
    //! the confirm only through `apply`, which reads the household first and closes the task when it changed, so these
    //! call the confirm directly, over a reading made stale by a change elsewhere.

    use super::{PensionDraft, PensionField, PensionIntent, PensionItem, PensionKind};
    use crate::screens::income::{IncomeIntent, IncomeModel, Item};
    use crate::screens::pension_income::PensionIncomeDraft;
    use crate::shell::{Intent, ShellModel, Source};
    use retirecraft_ops::{Session, sample};
    use serde_json::json;

    /// The England sample's State Pension of Ellis.
    const SP: &str = "ellis-sp";

    /// The England sample, open in a shell of its own.
    fn shell() -> ShellModel {
        let mut shell = ShellModel::new(Session::without_store);
        shell.apply(Intent::Open(Source::Registry(sample::UK_ENGLAND_COUPLE.to_owned())));
        assert_eq!(shell.household(), Some(sample::UK_ENGLAND_COUPLE), "the sample opens");
        shell
    }

    /// A model over `shell` with its task open on the State Pension and `edit` made to its draft.
    fn task(shell: &mut ShellModel, edit: impl FnOnce(&mut PensionIncomeDraft)) -> IncomeModel {
        let mut model = IncomeModel::default();
        model.refresh(shell);
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Open));
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Choose(Some(PensionItem::Pack(SP.to_owned())))));
        let Some(PensionDraft::Pack(mut draft)) = model.pension_task().map(|t| t.draft.clone()) else {
            panic!("the task is open on the State Pension")
        };
        edit(&mut draft);
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Edit(Box::new(PensionDraft::Pack(draft)))));
        model
    }

    /// Changes the State Pension elsewhere, through another model's task, as `edit` does to its draft.
    fn elsewhere(shell: &mut ShellModel, edit: impl FnOnce(&mut PensionIncomeDraft)) {
        let mut other = task(shell, edit);
        other.apply(shell, IncomeIntent::Pension(PensionIntent::Confirm));
        assert!(other.pension_task().is_none(), "changed elsewhere: {:?}", other.pension_task().map(|t| &t.problem));
    }

    /// The State Pension as the shell holds it, read afresh: its name and the plan's decisions about it.
    fn held(shell: &mut ShellModel) -> (Option<String>, serde_json::Value) {
        let mut model = IncomeModel::default();
        model.refresh(shell);
        let name = model.entitlements().iter().find(|e| e.id == SP).map(|e| e.name.clone());
        (name, model.pension_policy(SP))
    }

    /// The field the task's last confirm was refused for.
    fn refused(model: &IncomeModel) -> Option<PensionField> {
        model.pension_task().and_then(|t| t.problem.as_ref().map(|(field, _)| *field))
    }

    #[test]
    fn the_confirm_refuses_once_the_plan_changed_and_saves_nothing() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        let plan = shell.scenario().map(str::to_owned);
        let other = model.reading().and_then(|r| r.household.scenarios.iter().find(|s| Some(&s.id) != plan.as_ref()));
        let other = other.map(|s| s.id.clone()).expect("a second plan");
        shell.apply(Intent::SelectScenario(other));
        model.confirm_pension(&mut shell);
        let why = model.pension_task().and_then(|t| t.problem.clone());
        assert!(
            why.as_ref()
                .is_some_and(|(field, why)| *field == PensionField::Whole && why.starts_with("The plan changed")),
            "the confirm refuses, saying the plan changed: {why:?}"
        );
        assert_eq!(held(&mut shell).0.as_deref(), Some("Ellis State Pension"), "and saves nothing");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_renamed_elsewhere_read_afresh_and_the_rename_stands() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        elsewhere(&mut shell, |d| d.name = "Renamed elsewhere".to_owned());
        // The model's reading is stale: only a fresh one shows the rename.
        model.confirm_pension(&mut shell);
        assert_eq!(refused(&model), Some(PensionField::Whole), "the confirm refuses");
        assert_eq!(held(&mut shell).0.as_deref(), Some("Renamed elsewhere"), "and the rename stands");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_whose_decisions_in_the_plan_changed_elsewhere() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        elsewhere(&mut shell, |d| {
            d.policy.insert("uprating".to_owned(), json!("none"));
        });
        model.confirm_pension(&mut shell);
        assert_eq!(refused(&model), Some(PensionField::Whole), "the confirm refuses");
        let (name, policy) = held(&mut shell);
        assert_eq!(name.as_deref(), Some("Ellis State Pension"), "the name typed is not saved");
        assert_eq!(policy.get("uprating"), Some(&json!("none")), "and the decision made elsewhere stands");
    }

    /// A model over `shell` with its task open on the pension paying a fixed yearly amount `id`, renamed `name` in its
    /// draft.
    fn fixed_task(shell: &mut ShellModel, id: &str, name: &str) -> IncomeModel {
        let mut model = IncomeModel::default();
        model.refresh(shell);
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Open));
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Choose(Some(PensionItem::Fixed(id.to_owned())))));
        let Some(PensionDraft::Fixed(mut draft)) = model.pension_task().map(|t| t.draft.clone()) else {
            panic!("the task is open on the fixed pension")
        };
        name.clone_into(&mut draft.name);
        model.apply(shell, IncomeIntent::Pension(PensionIntent::Edit(Box::new(PensionDraft::Fixed(draft)))));
        model
    }

    /// The names of the plan's pensions paying a fixed yearly amount, as the shell holds them, read afresh.
    fn fixed_names(shell: &mut ShellModel) -> Vec<String> {
        let mut model = IncomeModel::default();
        model.refresh(shell);
        model.fixed_pensions().iter().map(|s| s.name.clone()).collect()
    }

    #[test]
    fn the_confirm_refuses_a_fixed_pension_renamed_elsewhere_read_afresh_and_the_rename_stands() {
        let mut shell = shell();
        // A pension paying a fixed yearly amount, added through the task.
        let mut adding = IncomeModel::default();
        adding.refresh(&mut shell);
        adding.apply(&mut shell, IncomeIntent::Pension(PensionIntent::Open));
        let Some(draft) = adding.pension_task().map(|t| adding.pension_with_kind(&t.draft, &PensionKind::Fixed)) else {
            panic!("the task is open")
        };
        // The kind first, as its choice does: a new kind starts the draft afresh.
        adding.apply(&mut shell, IncomeIntent::Pension(PensionIntent::Edit(Box::new(draft))));
        let Some(PensionDraft::Fixed(mut draft)) = adding.pension_task().map(|t| t.draft.clone()) else {
            panic!("a fixed pension's draft")
        };
        draft.name = "Works pension".to_owned();
        draft.owner = Some("ellis".to_owned());
        draft.amount = Some(5_000.0);
        adding.apply(&mut shell, IncomeIntent::Pension(PensionIntent::Edit(Box::new(PensionDraft::Fixed(draft)))));
        adding.apply(&mut shell, IncomeIntent::Pension(PensionIntent::Confirm));
        assert!(adding.pension_task().is_none(), "added: {:?}", adding.pension_task().map(|t| &t.problem));
        adding.refresh(&mut shell);
        let id = adding.fixed_pensions().iter().find(|s| s.name == "Works pension").map(|s| s.id.clone());
        let id = id.expect("the plan holds it");

        let mut model = fixed_task(&mut shell, &id, "Typed here");
        let mut other = fixed_task(&mut shell, &id, "Renamed elsewhere");
        other.apply(&mut shell, IncomeIntent::Pension(PensionIntent::Confirm));
        assert!(other.pension_task().is_none(), "renamed elsewhere: {:?}", other.pension_task().map(|t| &t.problem));
        // The model's reading is stale: only a fresh one shows the rename.
        model.confirm_pension(&mut shell);
        assert_eq!(refused(&model), Some(PensionField::Whole), "the confirm refuses");
        let names = fixed_names(&mut shell);
        assert!(names.iter().any(|n| n == "Renamed elsewhere"), "and the rename stands: {names:?}");
        assert!(!names.iter().any(|n| n == "Typed here"), "with nothing typed here saved: {names:?}");
    }

    #[test]
    fn the_confirm_refuses_a_pension_income_removed_elsewhere() {
        let mut shell = shell();
        let mut model = task(&mut shell, |d| d.name = "Typed here".to_owned());
        let mut other = IncomeModel::default();
        other.refresh(&mut shell);
        other.apply(&mut shell, IncomeIntent::AskRemove(Item::Entitlement(SP.to_owned())));
        other.apply(&mut shell, IncomeIntent::ConfirmRemove);
        assert_eq!(held(&mut shell).0, None, "removed elsewhere");
        model.confirm_pension(&mut shell);
        assert_eq!(refused(&model), Some(PensionField::Whole), "the confirm refuses");
        assert_eq!(held(&mut shell).0, None, "and puts nothing back");
    }
}
