//! The event editor's view model (docs/07 §5.9, §11.2 "Timeline", §11.7 C1): the household's shared events and the
//! current scenario's own, a draft for a new event, and the edits that change, override, detach and remove them. Plain
//! Rust: no egui. The view turns what the user does into an [`EventsIntent`], and [`EventsModel::apply`] carries it out
//! through the shell's one command path (C4, C5).
//!
//! **Shared and own.** A shared event is a fact every scenario holds; a change to it reaches every scenario. A scenario
//! changes a shared event only through its override (switched off, a moved start or end, its amounts scaled), or by
//! detaching it: the scenario then holds its own copy, and the shared event is switched off there, so later changes to
//! the shared event no longer reach it. The model reads the shared events twice: as stored (`list_events` without a
//! scenario), which is what an edit of the shared event starts from, so an override is never written into it; and as
//! the current scenario sees them, overrides applied, with its own events after them.
//!
//! Another screen that edits events (an income that is an event's effect, say) can hold an [`EventsModel`] of its own
//! and show the editor of `events_view` over it.

use super::common::{
    Names, Outcome, PendingRemoval, Reading, Stamp, commit, new_id, owners_of, read_household, scenario_names, stamp,
    warning_context, warning_text,
};
use super::fields::pack_defaults;
use super::home_debts::RepaymentKind;

use super::data::{
    Boundary, EffectData, EventCategory, EventData, EventEndData, EventOverrideData, EventRow, EventScope,
    EventsResult, FieldSet, Growth, IncomeCharacter, Kinds, ListEvents, MilestoneData, MilestonesResult, OfEvent,
    OfHousehold, OfScenario, OverpaymentData, PlannedLoanData, PlannedPropertyData, PropertyUse, PutEvent,
    RemovalPreview, RemoveEvent, Repayment, SetOverride, SpendingClass, StreamDirection, Who, args,
};
use crate::format::label_text;
use crate::i18n::{tr, tr_text, trf};
use crate::sentences::Said;
use crate::shell::ShellModel;
use crate::shell::results::{Month, read};
use retirecraft_ops::edit::LIST_KINDS;
use retirecraft_ops::events::{
    ADD_EVENT, CLEAR_EVENT_OVERRIDE, DETACH_EVENT, LIST_EVENTS, REMOVE_EVENT, SET_EVENT_OVERRIDE, UPDATE_EVENT,
};
use retirecraft_ops::queries::LIST_MILESTONES;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// Which event: where it lives and its id. A detached event has the shared event's id in the scenario's own list, so
/// the id alone does not say which.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventKey {
    /// Where it lives.
    pub scope: EventScope,
    /// Its id.
    pub id: String,
}

impl EventKey {
    /// The key of `row`.
    pub fn of(row: &EventRow) -> EventKey {
        EventKey { scope: row.scope, id: row.event.id.clone() }
    }
}

/// What a new effect does, as its form offers it: nothing yet, an amount each year or once, a scaling of a stream or
/// of contributions, an overpayment, a sale or a purchase (docs/07 §5.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewEffect {
    /// Nothing: a date for other things to be anchored to.
    Nothing,
    /// Spending each year while it lasts.
    Spending,
    /// Income each year while it lasts.
    Income,
    /// One payment out at its start.
    PaymentOut,
    /// One amount in at its start.
    MoneyIn,
    /// Multiplies a stream while it lasts, or from its start on when it has no end.
    ScaleStream,
    /// Multiplies the member's own contributions to an account.
    ScaleContribution,
    /// Pays off part or all of a debt early.
    Overpay,
    /// Sells all or part of a property.
    SellProperty,
    /// Buys a property, with a loan or without.
    BuyProperty,
}

/// Every character the core names, an inheritance or gift first: what an amount in starts at. Built from
/// [`IncomeCharacter::KNOWN`], so a character the core adds is offered too.
static MONEY_IN_CHARACTERS: LazyLock<Vec<IncomeCharacter>> = LazyLock::new(|| {
    let mut characters = IncomeCharacter::KNOWN.to_vec();
    // A stable sort: the windfall first, the rest in the core's order.
    characters.sort_by_key(|c| *c != IncomeCharacter::Windfall);
    characters
});

impl NewEffect {
    /// Every choice, in the order the form lists them.
    pub const ALL: [NewEffect; 10] = [
        NewEffect::Nothing,
        NewEffect::Spending,
        NewEffect::Income,
        NewEffect::PaymentOut,
        NewEffect::MoneyIn,
        NewEffect::ScaleStream,
        NewEffect::ScaleContribution,
        NewEffect::Overpay,
        NewEffect::SellProperty,
        NewEffect::BuyProperty,
    ];

    /// Whether it is an amount each year, which needs an end.
    pub fn yearly(self) -> bool {
        matches!(self, NewEffect::Spending | NewEffect::Income)
    }

    /// The characters a form offers for it: every one the core names (§6.1), the first the one it starts at; none when
    /// what it is plays no part. A pack's own character, read back, is kept as text ([`super::data::CharacterCode`]).
    pub fn characters(self) -> &'static [IncomeCharacter] {
        match self {
            NewEffect::Income => &IncomeCharacter::KNOWN,
            NewEffect::MoneyIn => MONEY_IN_CHARACTERS.as_slice(),
            _ => &[],
        }
    }
}

/// A loan a purchase starts, as a form holds it: each value held until it is given.
#[derive(Clone, Debug, PartialEq)]
pub struct LoanDraft {
    /// Its id, once it has one: a loan read back keeps it.
    pub id: Option<String>,
    /// Its name.
    pub name: String,
    /// The amount borrowed.
    pub amount: Option<f64>,
    /// The yearly interest rate, as a fraction.
    pub rate: Option<f64>,
    /// How it is repaid.
    pub repayment: RepaymentKind,
    /// The monthly payment, for a fixed payment.
    pub monthly: Option<f64>,
    /// The month it is cleared by, or its balance falls due.
    pub ends: Option<Month>,
}

impl LoanDraft {
    /// A loan named `name`, with nothing typed, repaid by a month.
    pub fn new(name: String) -> LoanDraft {
        LoanDraft {
            id: None,
            name,
            amount: None,
            rate: None,
            repayment: RepaymentKind::Term,
            monthly: None,
            ends: None,
        }
    }

    /// The draft of a loan already planned: complete.
    pub fn of(loan: &PlannedLoanData) -> LoanDraft {
        let (repayment, monthly, ends) = match &loan.repayment {
            Repayment::Payment { monthly } => (RepaymentKind::Payment, Some(*monthly), None),
            Repayment::Term { ends } => (RepaymentKind::Term, None, Some(*ends)),
            Repayment::InterestOnly { ends } => (RepaymentKind::InterestOnly, None, Some(*ends)),
        };
        LoanDraft {
            id: Some(loan.id.clone()),
            name: loan.name.clone(),
            amount: Some(loan.amount),
            rate: Some(loan.annual_rate),
            repayment,
            monthly,
            ends,
        }
    }

    /// The loan, with `id()` as its id when it has none of its own, once everything it needs is given.
    pub fn build(&self, id: impl FnOnce() -> String) -> Option<PlannedLoanData> {
        let repayment = match self.repayment {
            RepaymentKind::Payment => Repayment::Payment { monthly: self.monthly? },
            RepaymentKind::Term => Repayment::Term { ends: self.ends? },
            RepaymentKind::InterestOnly => Repayment::InterestOnly { ends: self.ends? },
        };
        let name = self.name.trim();
        if name.is_empty() {
            return None;
        }
        Some(PlannedLoanData {
            amount: self.amount?,
            annual_rate: self.rate?,
            id: self.id.clone().unwrap_or_else(id),
            name: name.to_owned(),
            repayment,
        })
    }
}

/// What a new effect takes from the household it goes in: the owners of a property bought for everyone, the pack facts
/// a new property starts with, and the property and debt ids already taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Planning {
    /// Every person, in equal shares.
    pub everyone: Vec<(String, f64)>,
    /// The pack facts a new property starts with.
    pub property_pack: Map<String, Value>,
    /// The ids of properties, owned or planned.
    pub properties: Vec<String>,
    /// The ids of debts, owed or planned.
    pub debts: Vec<String>,
}

/// An effect being added, as its form holds it: what it does and its fields, each held until the effect is added.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectDraft {
    /// What it does.
    pub kind: NewEffect,
    /// The amount: yearly for spending or income, once for a payment or money in.
    pub amount: Option<f64>,
    /// What money in is, for tax.
    pub character: IncomeCharacter,
    /// Whether a one-off amount is in today's money, raised with prices to its date.
    pub real: bool,
    /// The account money in goes to, or a payment comes from.
    pub account: Option<String>,
    /// How a yearly amount grows.
    pub growth: Growth,
    /// Whether "By a fixed yearly rate" is picked for a yearly amount and its rate not typed yet: the draft makes no
    /// effect until it is, rather than one that rises with prices.
    pub rate_pending: bool,
    /// Whether a guardrail may cut yearly spending.
    pub class: SpendingClass,
    /// The person or dependant who pays or receives it.
    pub counterparty: Option<Who>,
    /// The stream a scaling multiplies.
    pub stream: Option<String>,
    /// What a scaling multiplies by.
    pub factor: Option<f64>,
    /// The debt an overpayment pays.
    pub liability: Option<String>,
    /// Whether an overpayment clears the debt in full, rather than paying the amount.
    pub clear_in_full: bool,
    /// The property a sale sells.
    pub property: Option<String>,
    /// The share of it sold, 0 to 1.
    pub share: Option<f64>,
    /// The costs of a sale or a purchase.
    pub costs: Option<f64>,
    /// The name of the property a purchase buys.
    pub name: String,
    /// What it is used as.
    pub usage: PropertyUse,
    /// Its owner, or `None` for every person in equal shares.
    pub owner: Option<String>,
    /// Its pack facts, as typed; the pack's defaults fill the rest.
    pub pack: Map<String, Value>,
    /// The loan it starts.
    pub loan: Option<LoanDraft>,
}

impl EffectDraft {
    /// A draft of an effect that does `kind`, with nothing typed: a yearly amount grows with prices and is essential.
    pub fn new(kind: NewEffect) -> EffectDraft {
        EffectDraft {
            kind,
            amount: None,
            character: kind.characters().first().copied().unwrap_or(IncomeCharacter::Earnings),
            real: true,
            account: None,
            growth: Growth::Inflation { floor: None, cap: None },
            rate_pending: false,
            class: SpendingClass::Essential,
            counterparty: None,
            stream: None,
            factor: None,
            liability: None,
            clear_in_full: true,
            property: None,
            share: None,
            costs: None,
            name: String::new(),
            usage: PropertyUse::Other,
            owner: None,
            pack: Map::new(),
            loan: None,
        }
    }

    /// The draft for another kind: what the new kind does not use starts again; the amount, how it grows, whether it
    /// is essential and who it is with carry over.
    #[must_use]
    pub fn with_kind(&self, kind: NewEffect) -> EffectDraft {
        if kind == self.kind {
            return self.clone();
        }
        EffectDraft {
            kind,
            character: kind.characters().first().copied().unwrap_or(IncomeCharacter::Earnings),
            account: None,
            ..self.clone()
        }
    }

    /// The effect the draft makes, none for [`NewEffect::Nothing`]; or what the draft still needs, in words.
    /// `has_end` says whether the event it goes on has an end, which an amount each year needs; `planning` gives a
    /// purchase its owners, pack facts and new ids.
    ///
    /// # Errors
    /// The draft lacks something its kind needs: an amount, an end and a typed fixed rate for a yearly amount, an
    /// account, a stream, a factor, a debt, a property, a share, costs, a name, or a loan's amount, rate and repayment.
    pub fn effect(&self, has_end: bool, planning: &Planning) -> Result<Option<EffectData>, String> {
        match self.kind {
            NewEffect::Nothing => return Ok(None),
            NewEffect::ScaleStream => {
                return Ok(Some(EffectData::ScaleStream {
                    stream: pick(&self.stream, tr("Choose the stream it multiplies."))?,
                    factor: need(self.factor, tr("Type what it multiplies by."))?,
                }));
            }
            NewEffect::ScaleContribution => {
                return Ok(Some(EffectData::ScaleContribution {
                    account: pick(&self.account, tr("Choose the account whose contributions it multiplies."))?,
                    factor: need(self.factor, tr("Type what it multiplies by."))?,
                }));
            }
            NewEffect::Overpay => {
                let liability = pick(&self.liability, tr("Choose the debt it pays."))?;
                let amount = if self.clear_in_full {
                    OverpaymentData::ClearInFull
                } else {
                    OverpaymentData::Fixed(need(self.amount, tr("Type the amount."))?)
                };
                return Ok(Some(EffectData::Overpay { liability, amount, from: self.account.clone() }));
            }
            NewEffect::SellProperty => {
                return Ok(Some(EffectData::SellProperty {
                    property: pick(&self.property, tr("Choose the property it sells."))?,
                    share: need(self.share, tr("Type the share sold."))?,
                    costs: need(self.costs, tr("Type the selling costs, 0 for none."))?,
                    proceeds_to: pick(&self.account, tr("Choose the account the proceeds go to."))?,
                }));
            }
            NewEffect::BuyProperty => return self.purchase(planning).map(Some),
            NewEffect::Spending | NewEffect::Income | NewEffect::PaymentOut | NewEffect::MoneyIn => {}
        }
        let amount = need(self.amount, tr("Type the amount."))?;
        if self.kind.yearly() && !has_end {
            return Err(tr("An amount each year needs an end: choose when the event ends.").to_owned());
        }
        if self.kind.yearly() && self.rate_pending {
            return Err(tr("Type the yearly rate.").to_owned());
        }
        let character = if self.kind.characters().contains(&self.character) {
            self.character
        } else {
            self.kind.characters().first().copied().unwrap_or(IncomeCharacter::Earnings)
        };
        let flow = |direction| EffectData::Flow {
            direction,
            annual_amount: amount,
            growth: self.growth.clone(),
            class: self.class,
            character: character.code(),
            counterparty: self.counterparty.clone(),
        };
        let lump = |direction, account: Option<String>| EffectData::LumpSum {
            direction,
            amount,
            real: self.real,
            character: character.code(),
            account,
            counterparty: self.counterparty.clone(),
        };
        Ok(Some(match self.kind {
            NewEffect::Nothing
            | NewEffect::ScaleStream
            | NewEffect::ScaleContribution
            | NewEffect::Overpay
            | NewEffect::SellProperty
            | NewEffect::BuyProperty => return Ok(None),
            NewEffect::Spending => flow(StreamDirection::Expense),
            NewEffect::Income => flow(StreamDirection::Income),
            NewEffect::PaymentOut => lump(StreamDirection::Expense, self.account.clone()),
            NewEffect::MoneyIn => match &self.account {
                Some(account) => lump(StreamDirection::Income, Some(account.clone())),
                None => return Err(tr("Choose the account the money goes to.").to_owned()),
            },
        }))
    }

    /// The purchase the draft makes, with new ids for the property and its loan.
    fn purchase(&self, planning: &Planning) -> Result<EffectData, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(tr("Name the property it buys.").to_owned());
        }
        let price = need(self.amount, tr("Type the price."))?;
        if self.rate_pending {
            return Err(tr("Type the yearly rate.").to_owned());
        }
        let costs = need(self.costs, tr("Type the buying costs, 0 for none."))?;
        let taken: Vec<&str> = planning.properties.iter().map(String::as_str).collect();
        let owners = match &self.owner {
            Some(person) => vec![(person.clone(), 1.0)],
            None => planning.everyone.clone(),
        };
        let mut pack = planning.property_pack.clone();
        pack.extend(self.pack.clone());
        let loan = match &self.loan {
            Some(loan) => {
                let debts: Vec<&str> = planning.debts.iter().map(String::as_str).collect();
                let built = loan.build(|| new_id(&loan.name, &debts));
                Some(built.ok_or_else(|| {
                    tr("Give the loan its name, amount, interest rate and how it is repaid.").to_owned()
                })?)
            }
            None => None,
        };
        Ok(EffectData::BuyProperty {
            property: PlannedPropertyData {
                id: new_id(name, &taken),
                name: name.to_owned(),
                usage: self.usage,
                owners,
                growth: self.growth.clone(),
                pack: Value::Object(pack),
            },
            price,
            costs,
            from: self.account.clone(),
            loan,
        })
    }
}

/// A value a draft needs, or `why` it can't be made.
fn need(value: Option<f64>, why: &str) -> Result<f64, String> {
    value.ok_or_else(|| why.to_owned())
}

/// A choice a draft needs, or `why` it can't be made.
fn pick(value: &Option<String>, why: &str) -> Result<String, String> {
    value.clone().ok_or_else(|| why.to_owned())
}

/// A new event, as its form holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct EventDraft {
    /// Shared by every scenario, or the current scenario's own.
    pub scope: EventScope,
    /// Its name.
    pub name: String,
    /// Its group.
    pub category: EventCategory,
    /// The person or dependant it is about.
    pub about: Option<Who>,
    /// When it starts.
    pub start: Boundary,
    /// When it ends; `None` for a single moment.
    pub end: Option<EventEndData>,
    /// What it does first. More effects are added once the event is.
    pub effect: NewEffect,
    /// The amount: yearly for spending or income, once for a payment or money in.
    pub amount: Option<f64>,
    /// What money in is, for tax.
    pub character: IncomeCharacter,
    /// Whether a one-off amount is in today's money, raised with prices to its date.
    pub real: bool,
    /// The account money in goes to, or a payment comes from.
    pub account: Option<String>,
    /// How a yearly amount grows.
    pub growth: Growth,
    /// Whether a fixed yearly rate is picked and not typed yet.
    pub rate_pending: bool,
    /// Whether a guardrail may cut yearly spending.
    pub class: SpendingClass,
    /// The person or dependant who pays or receives the amount.
    pub counterparty: Option<Who>,
    /// What the other kinds of effect hold: a scaling's stream and factor, an overpayment, a sale or a purchase. Its
    /// fields that mirror the ones above are not read.
    pub rest: Box<EffectDraft>,
    /// A note.
    pub note: String,
}

impl EventDraft {
    /// A draft of an event living in `scope`, starting at the start of the plan, a single moment that does nothing.
    pub fn new(scope: EventScope) -> EventDraft {
        let effect = EffectDraft::new(NewEffect::Nothing);
        EventDraft {
            scope,
            name: String::new(),
            category: EventCategory::Other,
            about: None,
            start: Boundary::PlanStart,
            end: None,
            effect: effect.kind,
            amount: effect.amount,
            character: effect.character,
            real: effect.real,
            account: effect.account.clone(),
            growth: effect.growth.clone(),
            rate_pending: effect.rate_pending,
            class: effect.class,
            counterparty: effect.counterparty.clone(),
            rest: Box::new(effect),
            note: String::new(),
        }
    }

    /// What the draft's effect is, as the effect form holds it.
    pub fn effect_draft(&self) -> EffectDraft {
        EffectDraft {
            kind: self.effect,
            amount: self.amount,
            character: self.character,
            real: self.real,
            account: self.account.clone(),
            growth: self.growth.clone(),
            rate_pending: self.rate_pending,
            class: self.class,
            counterparty: self.counterparty.clone(),
            ..(*self.rest).clone()
        }
    }

    /// The draft with its effect as `effect` holds it.
    #[must_use]
    pub fn with_effect(&self, effect: EffectDraft) -> EventDraft {
        EventDraft {
            effect: effect.kind,
            amount: effect.amount,
            character: effect.character,
            real: effect.real,
            account: effect.account.clone(),
            growth: effect.growth.clone(),
            rate_pending: effect.rate_pending,
            class: effect.class,
            counterparty: effect.counterparty.clone(),
            rest: Box::new(effect),
            ..self.clone()
        }
    }

    /// The event the draft makes, with the id `id`; or what the draft still needs, in words.
    ///
    /// # Errors
    /// The draft has no name, no amount for its effect, no end or no typed fixed rate for a yearly amount, or no account
    /// for money in.
    pub fn event(&self, id: String, planning: &Planning) -> Result<EventData, String> {
        if self.name.trim().is_empty() {
            return Err(tr("Give the event a name.").to_owned());
        }
        let effects = self.effect_draft().effect(self.end.is_some(), planning)?.into_iter().collect();
        Ok(EventData {
            id,
            name: self.name.trim().to_owned(),
            category: self.category,
            about: self.about.clone(),
            start: self.start.clone(),
            end: self.end.clone(),
            effects,
            note: self.note.clone(),
        })
    }
}

/// Something the user asked of the event editor.
#[derive(Clone, Debug, PartialEq)]
pub enum EventsIntent {
    /// Show an event.
    Select(EventKey),
    /// Open the form for a new event living in a scope.
    OpenAdd(EventScope),
    /// Close the form, dropping its draft.
    CloseAdd,
    /// The new event's draft changed.
    EditNew(EventDraft),
    /// Add the new event.
    Add,
    /// A setting of the event shown was committed: the whole event as it is to be. For a shared event this is the
    /// event as stored, which every scenario shares.
    Update(EventData),
    /// The current scenario's override of the shared event shown, whole, as it is to be.
    SetOverride(EventOverrideData),
    /// Drop the current scenario's override of the shared event shown.
    ClearOverride,
    /// Make the shared event shown the current scenario's own.
    Detach,
    /// Ask to remove the event shown: its preview first.
    AskRemove,
    /// Remove it, as the preview said.
    ConfirmRemove,
    /// Keep it.
    CancelRemove,
    /// Open the form for a new effect on the event shown.
    OpenAddEffect,
    /// The new effect's draft changed.
    EditEffect(Box<EffectDraft>),
    /// Add the new effect to the event shown, after its others.
    AddEffect,
    /// Close the new effect's form, dropping its draft.
    CloseAddEffect,
    /// Move an effect of the event shown, by its place in the list: to the place before it when `earlier`, else to the
    /// place after it. The core takes an event's one-time effects of the same month in this order.
    MoveEffect {
        /// Its place, from 0.
        index: usize,
        /// Earlier, or later.
        earlier: bool,
    },
    /// Ask to remove an effect of the event shown, by its place in the list: what it would change first.
    AskRemoveEffect(usize),
    /// Remove it, as asked.
    ConfirmRemoveEffect,
    /// Keep it.
    CancelRemoveEffect,
}

/// The removal of an effect, waiting for its confirmation (C5): which effect, and what else removing it changes. An
/// effect is removed by sending the event without it, which no operation previews, so the editor says what follows
/// from the event itself.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectRemoval {
    /// The event it is on.
    pub key: EventKey,
    /// The event's name.
    pub event: String,
    /// The effect's place in the list, from 0.
    pub index: usize,
    /// The effect, as it was when asked.
    pub effect: EffectData,
    /// The whole event, as it was when asked: what the question says follows from it.
    pub asked_of: EventData,
    /// What else removing it changes, in words.
    pub changes: Vec<String>,
    /// Which question this is, counted by the screen: each asks afresh.
    pub serial: u64,
}

/// The event editor's state.
#[derive(Default)]
pub struct EventsModel {
    stamp: Option<Stamp>,
    reading: Option<Reading>,
    scenario: Option<String>,
    shared: Vec<EventData>,
    rows: Vec<EventRow>,
    milestones: Vec<MilestoneData>,
    property_fields: FieldSet,
    error: Option<String>,
    selected: Option<EventKey>,
    new: Option<EventDraft>,
    removal: Option<(PendingRemoval, EventKey)>,
    new_effect: Option<(EventKey, EffectDraft)>,
    effect_removal: Option<EffectRemoval>,
    problem: Option<String>,
    warnings: Vec<Said>,
    said: Vec<String>,
    revision: u64,
    asked: u64,
}

impl EventsModel {
    /// Reads the events again when the shell has changed since they were last read.
    pub fn refresh(&mut self, shell: &mut ShellModel) {
        let now = stamp(shell);
        if now.is_none() || now == self.stamp {
            return;
        }
        self.stamp = now;
        self.revision += 1;
        self.scenario = shell.scenario().map(str::to_owned);
        let reading = match read_household(shell) {
            Ok(reading) => reading,
            Err(error) => {
                self.reading = None;
                self.error = Some(trf(
                    "The household could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
                return;
            }
        };
        let household = reading.household.id.clone();
        let list = |scenario: Option<&str>| {
            retirecraft_ops::call(&reading.session, LIST_EVENTS, args(&ListEvents { household: &household, scenario }))
                .and_then(read::<EventsResult>)
        };
        let listed = list(None).and_then(|shared| Ok((shared, list(self.scenario.as_deref())?)));
        match listed {
            Ok((shared, rows)) => {
                self.shared = shared.events.into_iter().map(|r| r.event).collect();
                self.rows = rows.events;
                self.error = None;
            }
            Err(error) => {
                self.shared.clear();
                self.rows.clear();
                self.error = Some(trf(
                    "The events could not be read: {message} ({code})",
                    &[("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
        // The milestones name the points an event can be anchored to; without them the anchors are still listed by
        // code, so a failure here is not the editor's error.
        self.milestones = self
            .scenario
            .as_deref()
            .and_then(|scenario| {
                retirecraft_ops::call(
                    &reading.session,
                    LIST_MILESTONES,
                    args(&OfScenario { household: &household, scenario }),
                )
                .and_then(read::<MilestonesResult>)
                .ok()
            })
            .map(|m| m.milestones)
            .unwrap_or_default();
        // The pack's property facts give a property a purchase plans its first values; without them it starts with
        // none, and the core says what is missing when the purchase is sent.
        self.property_fields =
            retirecraft_ops::call(&reading.session, LIST_KINDS, args(&OfHousehold { household: &household }))
                .and_then(read::<Kinds>)
                .map(|k| FieldSet { fields: k.property_fields })
                .unwrap_or_default();
        if !self.selected.as_ref().is_some_and(|key| self.row(key).is_some()) {
            self.selected = self.rows.first().map(EventKey::of);
        }
        self.reading = Some(reading);
    }

    /// What was read, if it was.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Why the events could not be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The current scenario's id.
    pub fn scenario(&self) -> Option<&str> {
        self.scenario.as_deref()
    }

    /// The current scenario's name.
    pub fn scenario_name(&self) -> String {
        let id = self.scenario.clone().unwrap_or_default();
        self.reading.as_ref().and_then(|r| scenario_names(&r.household).get(&id).cloned()).unwrap_or(id)
    }

    /// The events as the current scenario sees them: the shared ones, overrides applied, then its own.
    pub fn rows(&self) -> &[EventRow] {
        &self.rows
    }

    /// The shared events as stored, with no scenario's override.
    pub fn shared(&self) -> &[EventData] {
        &self.shared
    }

    /// The pack's milestones in the current scenario.
    pub fn milestones(&self) -> &[MilestoneData] {
        &self.milestones
    }

    /// The fields of a property's pack facts, for a purchase.
    pub fn property_fields(&self) -> &FieldSet {
        &self.property_fields
    }

    /// What a new effect takes from the household: its people in equal shares, a new property's pack facts, and the
    /// property and debt ids it holds or any of its events plans, in any scenario.
    pub fn planning(&self) -> Planning {
        let mut planning = Planning { property_pack: pack_defaults(&self.property_fields), ..Planning::default() };
        if let Some(reading) = &self.reading {
            let h = &reading.household;
            planning.everyone = owners_of(None, h);
            planning.properties.extend(h.properties.iter().map(|p| p.id.clone()));
            planning.debts.extend(h.liabilities.iter().map(|d| d.id.clone()));
            // Every scenario's own purchases too, not only the current one's: the core takes an id any of them plans.
            let (properties, loans) = h.planned_ids();
            planning.properties.extend(properties);
            planning.debts.extend(loans);
        }
        let events = self.shared.iter().chain(self.rows.iter().map(|r| &r.event));
        for effect in events.flat_map(|e| &e.effects) {
            if let EffectData::BuyProperty { property, loan, .. } = effect {
                planning.properties.push(property.id.clone());
                planning.debts.extend(loan.iter().map(|l| l.id.clone()));
            }
        }
        planning
    }

    /// The row of `key`.
    pub fn row(&self, key: &EventKey) -> Option<&EventRow> {
        self.rows.iter().find(|r| EventKey::of(r) == *key)
    }

    /// The event shown.
    pub fn selected(&self) -> Option<&EventKey> {
        self.selected.as_ref()
    }

    /// The row of the event shown.
    pub fn selected_row(&self) -> Option<&EventRow> {
        self.selected.as_ref().and_then(|key| self.row(key))
    }

    /// The event shown as its editor edits it: a shared event as stored, which every scenario shares; a scenario's own
    /// as it is.
    pub fn editable(&self) -> Option<&EventData> {
        let key = self.selected.as_ref()?;
        match key.scope {
            EventScope::Household => self.shared.iter().find(|e| e.id == key.id),
            EventScope::Scenario => self.row(key).map(|r| &r.event),
        }
    }

    /// The form open for a new event.
    pub fn new_event(&self) -> Option<&EventDraft> {
        self.new.as_ref()
    }

    /// The removal waiting for its confirmation.
    pub fn removal(&self) -> Option<&PendingRemoval> {
        self.removal.as_ref().map(|(removal, _)| removal)
    }

    /// The form open for a new effect on the event shown.
    pub fn new_effect(&self) -> Option<&EffectDraft> {
        match &self.new_effect {
            Some((key, draft)) if self.selected.as_ref() == Some(key) => Some(draft),
            _ => None,
        }
    }

    /// The removal of an effect of the event shown, waiting for its confirmation.
    pub fn effect_removal(&self) -> Option<&EffectRemoval> {
        self.effect_removal.as_ref().filter(|r| self.selected.as_ref() == Some(&r.key))
    }

    /// A problem with a draft or an edit, while it stands.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The warnings the last change carried, in words.
    pub fn warnings(&self) -> &[Said] {
        &self.warnings
    }

    /// The revision: it moves on each time the fields are to show the values in force again.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What to announce, taken.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// The currency of the household's money.
    pub fn currency(&self) -> &str {
        self.reading.as_ref().map_or("", |r| r.household.currency.as_str())
    }

    /// The names a point in the plan is written with: people, dependants, debts, events and milestones.
    pub fn names(&self) -> Names {
        let mut names = Names::default();
        let currency = self.currency().to_owned();
        if let Some(reading) = &self.reading {
            let h = &reading.household;
            names.people.extend(h.people.iter().map(|p| (p.id.clone(), p.name.clone())));
            names.people.extend(h.dependants.iter().map(|d| (d.id.clone(), d.name.clone())));
            names.debts.extend(h.liabilities.iter().map(|d| (d.id.clone(), d.name.clone())));
        }
        names.events.extend(self.shared.iter().map(|e| (e.id.clone(), e.name.clone())));
        names.events.extend(self.rows.iter().map(|r| (r.event.id.clone(), r.event.name.clone())));
        names
            .milestones
            .extend(self.milestones.iter().map(|m| ((m.who.clone(), m.code.clone()), label_text(&m.label, &currency))));
        names
    }

    /// Shows the event with id `id` as the current scenario has it: its own copy when it has one, else the shared one.
    /// `false` when the scenario has no event of that id.
    pub fn open(&mut self, shell: &mut ShellModel, id: &str) -> bool {
        self.refresh(shell);
        let found = self
            .rows
            .iter()
            .filter(|r| r.event.id == id)
            .max_by_key(|r| (r.enabled, r.scope == EventScope::Scenario))
            .map(EventKey::of);
        match found {
            Some(key) => {
                self.apply(shell, EventsIntent::Select(key));
                true
            }
            None => false,
        }
    }

    /// Carries out what the user asked, through the shell for anything that changes the household.
    pub fn apply(&mut self, shell: &mut ShellModel, intent: EventsIntent) {
        self.refresh(shell);
        match intent {
            EventsIntent::Select(key) => {
                if self.selected.as_ref() != Some(&key) {
                    self.selected = Some(key);
                    self.new_effect = None;
                    self.effect_removal = None;
                    self.problem = None;
                    // The fields show the new event's values, not what was typed for the last one.
                    self.revision += 1;
                }
            }
            EventsIntent::OpenAdd(scope) => {
                self.new = Some(EventDraft::new(scope));
                self.problem = None;
            }
            EventsIntent::CloseAdd => {
                self.new = None;
                self.problem = None;
            }
            EventsIntent::EditNew(draft) => self.new = Some(draft),
            EventsIntent::Add => self.add(shell),
            EventsIntent::Update(event) => self.update(shell, &event),
            EventsIntent::SetOverride(over) => self.set_override(shell, &over),
            EventsIntent::ClearOverride => self.clear_override(shell),
            EventsIntent::Detach => self.detach(shell),
            EventsIntent::AskRemove => self.ask_remove(),
            EventsIntent::ConfirmRemove => self.confirm_remove(shell),
            EventsIntent::CancelRemove => {
                if self.removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
            EventsIntent::OpenAddEffect => {
                if let (Some(key), Some(event)) = (self.selected.clone(), self.editable()) {
                    let kind = if event.end.is_some() { NewEffect::Spending } else { NewEffect::PaymentOut };
                    self.new_effect = Some((key, EffectDraft::new(kind)));
                    self.problem = None;
                }
            }
            EventsIntent::EditEffect(draft) => {
                if let Some((_, held)) = &mut self.new_effect {
                    *held = *draft;
                }
            }
            EventsIntent::AddEffect => self.add_effect(shell),
            EventsIntent::CloseAddEffect => {
                self.new_effect = None;
                self.problem = None;
            }
            EventsIntent::MoveEffect { index, earlier } => self.move_effect(shell, index, earlier),
            EventsIntent::AskRemoveEffect(index) => self.ask_remove_effect(index),
            EventsIntent::ConfirmRemoveEffect => self.confirm_remove_effect(shell),
            EventsIntent::CancelRemoveEffect => {
                if self.effect_removal.take().is_some() {
                    self.said.push(tr("Nothing was removed.").to_owned());
                }
            }
        }
    }

    /// The open household's id.
    fn household(&self) -> String {
        self.reading.as_ref().map(|r| r.household.id.clone()).unwrap_or_default()
    }

    /// The scenario a scope's edit names: the current one for a scenario's own event, none for a shared one.
    fn scope_scenario(&self, scope: EventScope) -> Result<Option<String>, String> {
        match (scope, &self.scenario) {
            (EventScope::Household, _) => Ok(None),
            (EventScope::Scenario, Some(id)) => Ok(Some(id.clone())),
            (EventScope::Scenario, None) => {
                Err(tr("The household has no scenario, so an event can't be made a scenario's own.").to_owned())
            }
        }
    }

    /// Takes what a commit came to: its words to announce and its warnings to show, or its refusal, after which the
    /// fields show the values in force.
    fn took(&mut self, outcome: Result<Outcome, String>) -> bool {
        match outcome {
            Ok(outcome) => {
                let context = warning_context(self.reading.as_ref());
                self.warnings = outcome.warnings.iter().map(|w| warning_text(w, &context)).collect();
                self.said.extend(outcome.announcements(&context));
                self.problem = None;
                true
            }
            Err(reason) => {
                // In the what-if mode the edit was tried on the copy first: the copy is read again, so it shows only
                // what is held.
                self.stamp = None;
                self.revision += 1;
                self.problem = Some(reason);
                false
            }
        }
    }

    /// Shows why a draft or an edit was not sent, and announces it, since nothing else does: the shell toasts only a
    /// refusal of an operation it was sent (rule 21).
    fn refuse(&mut self, why: String) {
        self.said.push(why.clone());
        self.problem = Some(why);
    }

    fn add(&mut self, shell: &mut ShellModel) {
        let Some(draft) = self.new.clone() else { return };
        let scenario = match self.scope_scenario(draft.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let mut taken: Vec<&str> = self.shared.iter().map(|e| e.id.as_str()).collect();
        taken.extend(self.rows.iter().map(|r| r.event.id.as_str()));
        let id = new_id(&draft.name, &taken);
        let event = match draft.event(id, &self.planning()) {
            Ok(event) => event,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let household = self.household();
        let done = match draft.scope {
            EventScope::Household => trf("Added the shared event {name}.", &[("name", &event.name)]),
            EventScope::Scenario => trf(
                "Added the event {name} to {scenario} only.",
                &[("name", &event.name), ("scenario", &self.scenario_name())],
            ),
        };
        let request =
            PutEvent { household: &household, scope: draft.scope, scenario: scenario.as_deref(), event: &event };
        let outcome = commit(shell, self.reading.as_ref(), ADD_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.new = None;
            self.selected = Some(EventKey { scope: draft.scope, id: event.id });
        }
    }

    fn update(&mut self, shell: &mut ShellModel, event: &EventData) {
        let Some(key) = self.selected.clone() else { return };
        if self.editable() == Some(event) {
            return;
        }
        let done = match key.scope {
            EventScope::Household => {
                trf("Changed the shared event {name} in every scenario.", &[("name", &event.name)])
            }
            EventScope::Scenario => trf(
                "Changed the event {name} in {scenario}.",
                &[("name", &event.name), ("scenario", &self.scenario_name())],
            ),
        };
        self.put(shell, &key, event, &done);
    }

    /// Sends the whole event `event`, which lives where `key` says, as it is to be; `done` says what that did. Whether
    /// it was taken.
    fn put(&mut self, shell: &mut ShellModel, key: &EventKey, event: &EventData, done: &str) -> bool {
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.refuse(why);
                return false;
            }
        };
        let household = self.household();
        let request = PutEvent { household: &household, scope: key.scope, scenario: scenario.as_deref(), event };
        let outcome = commit(shell, self.reading.as_ref(), UPDATE_EVENT, args(&request), done);
        self.took(outcome)
    }

    fn add_effect(&mut self, shell: &mut ShellModel) {
        let Some((key, draft)) = self.new_effect.clone() else { return };
        if self.selected.as_ref() != Some(&key) {
            return;
        }
        let Some(mut event) = self.editable().cloned() else { return };
        let effect = match draft.effect(event.end.is_some(), &self.planning()) {
            Ok(Some(effect)) => effect,
            Ok(None) => {
                self.refuse(tr("Choose what the effect does.").to_owned());
                return;
            }
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        event.effects.push(effect);
        let scenario = self.scenario_name();
        let done = match key.scope {
            EventScope::Household => {
                trf("Added an effect to the shared event {name} in every scenario.", &[("name", &event.name)])
            }
            EventScope::Scenario => trf(
                "Added an effect to the event {name} in {scenario}.",
                &[("name", &event.name), ("scenario", &scenario)],
            ),
        };
        if self.put(shell, &key, &event, &done) {
            self.new_effect = None;
        }
    }

    fn move_effect(&mut self, shell: &mut ShellModel, index: usize, earlier: bool) {
        let Some(key) = self.selected.clone() else { return };
        let Some(mut event) = self.editable().cloned() else { return };
        let to = if earlier { index.checked_sub(1) } else { index.checked_add(1) };
        let Some(to) = to.filter(|to| *to < event.effects.len() && index < event.effects.len()) else { return };
        event.effects.swap(index, to);
        let (from_n, to_n) = ((index + 1).to_string(), (to + 1).to_string());
        let scenario = self.scenario_name();
        let done = match key.scope {
            EventScope::Household => trf(
                "Effect {from} of the shared event {name} is now effect {to}, in every scenario.",
                &[("from", &from_n), ("name", &event.name), ("to", &to_n)],
            ),
            EventScope::Scenario => trf(
                "Effect {from} of the event {name} is now effect {to}, in {scenario}.",
                &[("from", &from_n), ("name", &event.name), ("to", &to_n), ("scenario", &scenario)],
            ),
        };
        self.put(shell, &key, &event, &done);
    }

    /// Asks to remove effect `index` of the event shown: nothing changes until it is confirmed (C5).
    fn ask_remove_effect(&mut self, index: usize) {
        let Some(key) = self.selected.clone() else { return };
        let Some(event) = self.editable().cloned() else { return };
        let Some(effect) = event.effects.get(index).cloned() else { return };
        let asked_of = event.clone();
        let mut changes = Vec::new();
        if key.scope == EventScope::Household {
            changes.push(tr("The event is shared: the effect goes in every scenario that has it.").to_owned());
        }
        if event.effects.len() == 1 {
            changes.push(trf(
                "{name} then does nothing: it stays a date other things can be anchored to.",
                &[("name", &event.name)],
            ));
        }
        if let EffectData::BuyProperty { property, loan, .. } = &effect {
            changes.push(trf("{property} is no longer bought.", &[("property", &property.name)]));
            if let Some(loan) = loan {
                changes.push(trf("The loan {loan} no longer starts.", &[("loan", &loan.name)]));
            }
        }
        self.asked += 1;
        self.effect_removal =
            Some(EffectRemoval { key, event: event.name, index, effect, asked_of, changes, serial: self.asked });
        self.problem = None;
    }

    fn confirm_remove_effect(&mut self, shell: &mut ShellModel) {
        let Some(removal) = self.effect_removal.take() else { return };
        if self.selected.as_ref() != Some(&removal.key) {
            return;
        }
        let Some(mut event) = self.editable().cloned() else { return };
        // The question's words came from the whole event: any change since, not only to this effect, asks again.
        if event != removal.asked_of {
            self.refuse(tr("The event changed since you asked. Nothing was removed: ask again.").to_owned());
            return;
        }
        event.effects.remove(removal.index);
        let n = (removal.index + 1).to_string();
        let scenario = self.scenario_name();
        let done = match removal.key.scope {
            EventScope::Household => trf(
                "Removed effect {n} from the shared event {name} in every scenario.",
                &[("n", &n), ("name", &event.name)],
            ),
            EventScope::Scenario => trf(
                "Removed effect {n} from the event {name} in {scenario}.",
                &[("n", &n), ("name", &event.name), ("scenario", &scenario)],
            ),
        };
        self.put(shell, &removal.key, &event, &done);
    }

    /// The shared event shown and the current scenario, for an override or a detach; else why there are none.
    fn shared_in_scenario(&self) -> Result<(String, String, String), String> {
        let scenario = self.scenario.clone().ok_or_else(|| {
            tr("The household has no scenario, so a shared event can't be changed in one.").to_owned()
        })?;
        match &self.selected {
            Some(EventKey { scope: EventScope::Household, id }) => {
                let name = self.shared.iter().find(|e| &e.id == id).map_or_else(|| id.clone(), |e| e.name.clone());
                Ok((scenario, id.clone(), name))
            }
            _ => Err(tr("Only a shared event has a scenario's override.").to_owned()),
        }
    }

    fn set_override(&mut self, shell: &mut ShellModel, over: &EventOverrideData) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        if self.selected_row().and_then(|r| r.over.as_ref()) == Some(over) {
            return;
        }
        let household = self.household();
        let done = trf("Changed {name} in {scenario} only.", &[("name", &name), ("scenario", &self.scenario_name())]);
        let request = SetOverride { household: &household, scenario: &scenario, event: &id, over };
        let outcome = commit(shell, self.reading.as_ref(), SET_EVENT_OVERRIDE, args(&request), &done);
        self.took(outcome);
    }

    fn clear_override(&mut self, shell: &mut ShellModel) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let household = self.household();
        let done = trf(
            "{name} in {scenario} is the shared event again.",
            &[("name", &name), ("scenario", &self.scenario_name())],
        );
        let request = OfEvent { household: &household, scenario: &scenario, event: &id };
        let outcome = commit(shell, self.reading.as_ref(), CLEAR_EVENT_OVERRIDE, args(&request), &done);
        self.took(outcome);
    }

    fn detach(&mut self, shell: &mut ShellModel) {
        let (scenario, id, name) = match self.shared_in_scenario() {
            Ok(found) => found,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let household = self.household();
        let done = trf(
            "{name} is now {scenario}'s own: later changes to the shared event don't reach it there.",
            &[("name", &name), ("scenario", &self.scenario_name())],
        );
        let request = OfEvent { household: &household, scenario: &scenario, event: &id };
        let outcome = commit(shell, self.reading.as_ref(), DETACH_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.selected = Some(EventKey { scope: EventScope::Scenario, id });
            self.revision += 1;
        }
    }

    /// Previews the removal of the event shown in the session the screen reads (the copy, in the what-if mode), so
    /// nothing changes until it is confirmed (C5).
    fn ask_remove(&mut self) {
        let (Some(reading), Some(key)) = (&self.reading, self.selected.clone()) else { return };
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let name = self.editable().map_or_else(|| key.id.clone(), |e| e.name.clone());
        let request = RemoveEvent {
            household: &reading.household.id,
            scope: key.scope,
            scenario: scenario.as_deref(),
            id: &key.id,
            confirm: false,
        };
        let preview =
            retirecraft_ops::call(&reading.session, REMOVE_EVENT, args(&request)).and_then(read::<RemovalPreview>);
        match preview {
            Ok(preview) => {
                let scenarios = scenario_names(&reading.household);
                let mut removal =
                    PendingRemoval::of(REMOVE_EVENT, &key.id, &name, &preview.changes, &preview.warnings, &scenarios);
                self.asked += 1;
                removal.serial = self.asked;
                self.removal = Some((removal, key));
                self.problem = None;
            }
            Err(error) => {
                self.refuse(trf(
                    "{name} can't be removed: {message} ({code})",
                    &[("name", &name), ("message", &tr_text(&error.to_string())), ("code", error.code())],
                ));
            }
        }
    }

    fn confirm_remove(&mut self, shell: &mut ShellModel) {
        let Some((removal, key)) = self.removal.take() else { return };
        let scenario = match self.scope_scenario(key.scope) {
            Ok(scenario) => scenario,
            Err(why) => {
                self.refuse(why);
                return;
            }
        };
        let household = self.household();
        let done = trf("Removed {name}.", &[("name", &removal.name)]);
        let request = RemoveEvent {
            household: &household,
            scope: key.scope,
            scenario: scenario.as_deref(),
            id: &key.id,
            confirm: true,
        };
        let outcome = commit(shell, self.reading.as_ref(), REMOVE_EVENT, args(&request), &done);
        if self.took(outcome) {
            self.selected = None;
        }
    }
}

/// An event's group in words.
pub fn category_name(category: EventCategory) -> &'static str {
    match category {
        EventCategory::Education => tr("Education"),
        EventCategory::Care => tr("Care"),
        EventCategory::Work => tr("Work"),
        EventCategory::Home => tr("Home"),
        EventCategory::Debt => tr("Debt"),
        EventCategory::Gift => tr("Gift"),
        EventCategory::Inheritance => tr("Inheritance"),
        EventCategory::Other => tr("Other"),
    }
}

/// What a new event does, in words.
pub fn new_effect_name(effect: NewEffect) -> &'static str {
    match effect {
        NewEffect::Nothing => tr("Nothing yet: a date to anchor other things to"),
        NewEffect::Spending => tr("Spending each year while it lasts"),
        NewEffect::Income => tr("Income each year while it lasts"),
        NewEffect::PaymentOut => tr("One payment out at its start"),
        NewEffect::MoneyIn => tr("One amount in at its start"),
        NewEffect::ScaleStream => tr("Multiplies an income or spending stream"),
        NewEffect::ScaleContribution => tr("Multiplies the contributions to an account"),
        NewEffect::Overpay => tr("Pays off part or all of a debt"),
        NewEffect::SellProperty => tr("Sells all or part of a property"),
        NewEffect::BuyProperty => tr("Buys a property"),
    }
}

/// An event's end in words.
pub fn end_words(end: Option<&EventEndData>, names: &Names) -> String {
    match end {
        None => tr("a single moment").to_owned(),
        Some(EventEndData::For { months }) => {
            let months = crate::i18n::trn(u64::from(*months), "{n} month", "{n} months");
            trf("lasts {months}", &[("months", &months)])
        }
        Some(EventEndData::Until(boundary)) => {
            trf("until {point}", &[("point", &super::common::boundary_words(boundary, names))])
        }
    }
}
