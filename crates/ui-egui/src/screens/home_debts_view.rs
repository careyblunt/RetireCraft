//! The Home and debts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`HomeDebtsModel`] and turns what
//! the user does into [`HomeDebtsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing
//! itself.

use super::common::{owners_text, people_names};
use super::data::{DebtItem, DebtKind, Growth, PropertyItem, PropertyUse, Repayment};
use super::fields::{
    Buffers, ChartKind, Number, NumberInput, SeriesChart, choice, field_key, form, month_field, number_field,
    pack_form, reading_notices, removal_question, required_text_field, series_chart, text_field_at,
};
use super::home_debts::{
    AmountDraft, DebtDraft, HomeDebtsIntent, HomeDebtsModel, Item, NewItem, PropertyDraft, RepaymentKind, Schedule,
};
use crate::chart::{TableData, TableOptions, table};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf};
use crate::pass;
use crate::shell::ShellModel;
use crate::shell::results::Month;
use craft::egui::{Id, Ui};
use craft::theme::TypeRole;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, ToggleButton};
use craft::ui::contract::{Bind, Entry, Gap, Pad, Props as _, Scroll, Show as _, ShowContainer as _};
use craft::ui::display::{Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::notices::Notice;
use craft::ui::runtime::focus::{self, FocusTarget};
use retirecraft_money::Style;
use serde_json::Value;

/// The Home and debts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct HomeDebtsScreen {
    /// The view model.
    pub model: HomeDebtsModel,
    buffers: Buffers,
    /// The add form open now, whose add button the focus goes back to when it closes.
    adding: Option<Adding>,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
    focus_back: Option<Back>,
    /// A debt switched to a fixed monthly payment, held until its amount is typed: the debt's id.
    to_payment: Option<String>,
}

/// Which add form is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Adding {
    Property,
    Debt,
}

/// The control the focus goes back to when a question or a form closes, or goes to when a form opens (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Back {
    /// The remove button of the item shown, or the first add button when no item is left to show.
    Remove,
    /// The add button of a form.
    Add(Adding),
    /// The first field of the add form that has just opened.
    Form,
}

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<HomeDebtsIntent>,
    add_property: Option<Id>,
    add_debt: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
}

/// The owner choices of a new item: each person, and every person in equal shares.
fn owner_entries(model: &HomeDebtsModel) -> Vec<Entry<Option<String>>> {
    let mut entries: Vec<Entry<Option<String>>> = model
        .reading()
        .map(|r| r.household.people.iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())).collect())
        .unwrap_or_default();
    if entries.len() > 1 {
        entries.push(Entry::new(None, tr("Everyone, in equal shares")));
    }
    entries
}

/// The property a debt can be secured on, and none.
fn secured_entries(model: &HomeDebtsModel) -> Vec<Entry<Option<String>>> {
    let mut entries = vec![Entry::new(None, tr("Not secured on a property"))];
    entries.extend(model.properties().iter().map(|p| Entry::new(Some(p.id.clone()), p.name.clone())));
    entries
}

fn kind_entries() -> Vec<Entry<DebtKind>> {
    [DebtKind::Mortgage, DebtKind::Loan, DebtKind::Other]
        .into_iter()
        .map(|k| Entry::new(k, HomeDebtsModel::debt_kind_name(k)))
        .collect()
}

fn usage_entries() -> Vec<Entry<PropertyUse>> {
    [PropertyUse::MainHome, PropertyUse::Other]
        .into_iter()
        .map(|u| Entry::new(u, HomeDebtsModel::usage_name(u)))
        .collect()
}

fn repayment_entries() -> Vec<Entry<RepaymentKind>> {
    vec![
        Entry::new(RepaymentKind::Term, tr("Repaid by a month")),
        Entry::new(RepaymentKind::Payment, tr("A fixed monthly payment")),
        Entry::new(RepaymentKind::InterestOnly, tr("Interest only")),
    ]
}

/// The kind of a repayment.
fn repayment_kind(repayment: &Repayment) -> RepaymentKind {
    match repayment {
        Repayment::Payment { .. } => RepaymentKind::Payment,
        Repayment::Term { .. } => RepaymentKind::Term,
        Repayment::InterestOnly { .. } => RepaymentKind::InterestOnly,
    }
}

/// The key prefix of the new item forms' fields.
const NEW: &str = "+";

/// The form that records an amount on the item shown: its heading, which names it, the key prefix of its fields, the
/// amount's label and the button's.
struct Record<'a> {
    heading: &'a str,
    prefix: &'a str,
    amount: &'a str,
    button: &'a str,
}

/// How a property's value grows, in words.
fn growth_text(growth: &Growth) -> String {
    let percent = |rate: f64| ((rate * 10000.0).round() / 100.0).to_string();
    match growth {
        Growth::Inflation { floor: None, cap: None } => tr("Its value grows with inflation.").to_owned(),
        Growth::Inflation { floor, cap } => {
            let bound = |rate: &Option<f64>| {
                rate.map_or_else(|| tr("none").to_owned(), |r| trf("{rate}%", &[("rate", &percent(r))]))
            };
            trf(
                "Its value grows with inflation, at least {floor} and at most {cap} a year.",
                &[("floor", &bound(floor)), ("cap", &bound(cap))],
            )
        }
        Growth::Fixed(rate) => trf("Its value grows by {rate}% a year.", &[("rate", &percent(*rate))]),
        Growth::None => tr("Its value stays the same in the money of each year.").to_owned(),
    }
}

impl HomeDebtsScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, &mut out);
            out
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to an add button when the item it was on is gone. A form opened last pass: the focus goes to its first
        // field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it for the real run,
        // which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back).and_then(|back| match back {
            Back::Remove => drawn.remove_button.or(drawn.add_property),
            Back::Add(Adding::Property) => drawn.add_property,
            Back::Add(Adding::Debt) => drawn.add_debt,
            Back::Form => drawn.first_field,
        });
        if let Some(id) = back {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let mut opens_form = false;
        for intent in &drawn.intents {
            match intent {
                HomeDebtsIntent::OpenAddProperty => self.adding = Some(Adding::Property),
                HomeDebtsIntent::OpenAddDebt => self.adding = Some(Adding::Debt),
                HomeDebtsIntent::Select(_) => self.to_payment = None,
                _ => {}
            }
            opens_form |= matches!(intent, HomeDebtsIntent::OpenAddProperty | HomeDebtsIntent::OpenAddDebt);
        }
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, HomeDebtsIntent::CancelRemove | HomeDebtsIntent::ConfirmRemove));
        let closes_form = drawn
            .intents
            .iter()
            .any(|i| matches!(i, HomeDebtsIntent::CloseAdd | HomeDebtsIntent::AddProperty | HomeDebtsIntent::AddDebt));
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if closes_dialog {
            self.focus_back = Some(Back::Remove);
        }
        if opens_form && self.model.new_item().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form
            && self.model.new_item().is_none()
            && let Some(adding) = self.adding.take()
        {
            self.focus_back = Some(Back::Add(adding));
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, out: &mut Drawn) {
        if let Some(error) = self.model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = self.model.reading() else { return };
        reading_notices(ui, reading);
        self.net_worth(ui);
        if let Some(problem) = self.model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in self.model.warnings() {
            Notice::new(Tone::Warn, warning.clone()).show(ui);
        }
        self.property_list(ui, out);
        self.debt_list(ui, out);
        match self.model.new_item().cloned() {
            Some(NewItem::Property(draft)) => self.add_property(ui, &draft, out),
            Some(NewItem::Debt(draft)) => self.add_debt(ui, &draft, out),
            None => {}
        }
        if let Some(property) = self.model.selected_property().cloned() {
            self.property_detail(ui, &property, out);
        } else if let Some(debt) = self.model.selected_debt().cloned() {
            self.debt_detail(ui, &debt, out);
        }
        if let Some(removal) = self.model.removal().cloned() {
            let title = match self.model.selected() {
                Some(Item::Debt(_)) => tr("Remove the debt"),
                _ => tr("Remove the property"),
            };
            match removal_question(ui, &removal, title) {
                Some(true) => out.intents.push(HomeDebtsIntent::ConfirmRemove),
                Some(false) => out.intents.push(HomeDebtsIntent::CancelRemove),
                None => {}
            }
        }
    }

    fn net_worth(&self, ui: &mut Ui) {
        let currency = self.model.currency();
        let worth = self.model.net_worth();
        let amount = |v: f64| money(currency, v, Style::NoMinor);
        Text::new(tr("Net worth")).role(TypeRole::Heading).show(ui);
        let rows = vec![
            vec![tr("Accounts").to_owned(), amount(worth.accounts)],
            vec![tr("Property").to_owned(), amount(worth.property)],
            vec![tr("Less debts").to_owned(), amount(-worth.debts)],
            vec![tr("Net worth").to_owned(), amount(worth.net)],
        ];
        let headers = vec![tr("Part").to_owned(), tr("Amount, in the money of the month recorded").to_owned()];
        let label = tr("Net worth: accounts plus property minus debts").to_owned();
        table(ui, &TableData { label, headers, rows }, &TableOptions::amounts());
        Text::new(trf(
            "Net worth is accounts plus property minus debts: {net}. Each is its latest recorded amount, in the money of the month it was recorded.",
            &[("net", &amount(worth.net))],
        ))
        .shade(Shade::Muted)
        .show(ui);
    }

    fn property_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        Text::new(tr("Property")).role(TypeRole::Heading).show(ui);
        let values = self.model.values();
        let labels = values.labels();
        let chart = SeriesChart {
            heading: tr("Recorded property values, in the money of each month"),
            labels: &labels,
            series: &values.series,
            kind: ChartKind::Lines,
            currency: &currency,
            shares: false,
            point: tr("Month shown"),
        };
        series_chart(ui, &field_key(NEW, 0), &chart, &mut self.buffers);
        let model = &self.model;
        if model.properties().is_empty() {
            Text::new(tr("No property yet.")).shade(Shade::Muted).show(ui);
        }
        for property in model.properties() {
            let value = match property.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(&currency, o.value, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no value recorded").to_owned(),
            };
            let label = trf(
                "{name}: {usage}, {value}",
                &[("name", &property.name), ("usage", HomeDebtsModel::usage_name(property.usage)), ("value", &value)],
            );
            let item = Item::Property(property.id.clone());
            let on = model.selected() == Some(&item);
            if ToggleButton::new(label, Bind::given(on))
                .description(tr("Shows this property's values and settings."))
                .show(ui)
                .clicks
                > 0
            {
                out.intents.push(HomeDebtsIntent::Select(item));
            }
        }
        if model.new_item().is_none() {
            let add = Button::new(tr("Add a property")).show(ui);
            out.add_property = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(HomeDebtsIntent::OpenAddProperty);
            }
        }
    }

    fn debt_list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let currency = model.currency().to_owned();
        Text::new(tr("Debts")).role(TypeRole::Heading).show(ui);
        if model.debts().is_empty() {
            Text::new(tr("No debts yet.")).shade(Shade::Muted).show(ui);
        }
        for debt in model.debts() {
            let balance = match debt.latest() {
                Some(o) => trf(
                    "{amount} owed at {month}",
                    &[("amount", &money(&currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let cleared = match model.schedule(&debt.id) {
                Some(Schedule::Ready(s)) => match s.cleared {
                    Some(month) => trf("cleared in {month}", &[("month", &month_text(month))]),
                    None => tr("not cleared within the plan").to_owned(),
                },
                Some(Schedule::Failed(_)) => tr("no schedule").to_owned(),
                None => tr("no scenario to work out a schedule in").to_owned(),
            };
            let label = trf(
                "{name}: {kind}, {balance}, {cleared}",
                &[
                    ("name", &debt.name),
                    ("kind", HomeDebtsModel::debt_kind_name(debt.kind)),
                    ("balance", &balance),
                    ("cleared", &cleared),
                ],
            );
            let item = Item::Debt(debt.id.clone());
            let on = model.selected() == Some(&item);
            if ToggleButton::new(label, Bind::given(on))
                .description(tr("Shows this debt's schedule, balances and settings."))
                .show(ui)
                .clicks
                > 0
            {
                out.intents.push(HomeDebtsIntent::Select(item));
            }
        }
        if model.new_item().is_none() {
            let add = Button::new(tr("Add a debt")).show(ui);
            out.add_debt = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(HomeDebtsIntent::OpenAddDebt);
            }
        }
    }

    fn add_property(&mut self, ui: &mut Ui, draft: &PropertyDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers) = (&self.model, &mut self.buffers);
        let (intents, first) = form(ui, tr("New property"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(NEW, 1), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(usage) = choice(ui, tr("Used as"), draft.usage, &usage_entries()) {
                next.usage = usage;
            }
            if let Some(owner) = choice(ui, tr("Owner"), draft.owner.clone(), &owner_entries(model)) {
                next.owner = owner;
            }
            let value_key = field_key(NEW, 2);
            let input = NumberInput::new(tr("Value"), &value_key, draft.value, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("Optional: the value to record with the property."));
            if let Some(value) = number_field(ui, buffers, input) {
                next.value = value;
            }
            if let Some(month) =
                month_field(ui, tr("Month of the value"), buffers, &field_key(NEW, 3), Some(draft.as_of))
            {
                next.as_of = month;
            }
            let pack = Value::Object(draft.pack.clone());
            for (name, value) in pack_form(ui, &field_key(NEW, 4), model.property_fields(), &pack, buffers, &currency) {
                if value.is_null() {
                    next.pack.remove(&name);
                } else {
                    next.pack.insert(name, value);
                }
            }
            Text::new(tr("Its value grows with inflation. Changing that on this screen is not built yet."))
                .shade(Shade::Muted)
                .show(ui);
            if next != *draft {
                intents.push(HomeDebtsIntent::EditNewProperty(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if Button::new(tr("Add the property")).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::AddProperty);
                }
                if Button::new(tr("Cancel")).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn add_debt(&mut self, ui: &mut Ui, draft: &DebtDraft, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let (model, buffers) = (&self.model, &mut self.buffers);
        let (intents, first) = form(ui, tr("New debt"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let (name, first) = text_field_at(ui, tr("Name"), buffers, &field_key(NEW, 11), &draft.name);
            if let Some(name) = name {
                next.name = name;
            }
            if let Some(kind) = choice(ui, tr("Kind"), draft.kind, &kind_entries()) {
                next.kind = kind;
            }
            if let Some(owner) = choice(ui, tr("Owner"), draft.owner.clone(), &owner_entries(model)) {
                next.owner = owner;
            }
            let balance_key = field_key(NEW, 12);
            let input = NumberInput::new(tr("Balance owed"), &balance_key, draft.balance, Number::Money(&currency))
                .range(Some(0.0), None);
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            if let Some(month) =
                month_field(ui, tr("Month of the balance"), buffers, &field_key(NEW, 13), Some(draft.as_of))
            {
                next.as_of = month;
            }
            let rate_key = field_key(NEW, 14);
            let input = NumberInput::new(tr("Yearly interest rate"), &rate_key, Some(draft.rate), Number::Percent)
                .range(Some(0.0), Some(1.0))
                .required();
            if let Some(Some(rate)) = number_field(ui, buffers, input) {
                next.rate = rate;
            }
            if let Some(repayment) = choice(ui, tr("Repayment"), draft.repayment, &repayment_entries()) {
                next.repayment = repayment;
            }
            match next.repayment {
                RepaymentKind::Payment => {
                    let monthly_key = field_key(NEW, 15);
                    let input =
                        NumberInput::new(tr("Monthly payment"), &monthly_key, draft.monthly, Number::Money(&currency))
                            .range(Some(0.0), None);
                    if let Some(monthly) = number_field(ui, buffers, input) {
                        next.monthly = monthly;
                    }
                }
                RepaymentKind::Term | RepaymentKind::InterestOnly => {
                    if let Some(month) =
                        month_field(ui, tr("Month it ends"), buffers, &field_key(NEW, 16), Some(draft.ends))
                    {
                        next.ends = month;
                    }
                }
            }
            if let Some(secured) = choice(ui, tr("Secured on"), draft.secured_on.clone(), &secured_entries(model)) {
                next.secured_on = secured;
            }
            if next != *draft {
                intents.push(HomeDebtsIntent::EditNewDebt(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if Button::new(tr("Add the debt")).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::AddDebt);
                }
                if Button::new(tr("Cancel")).show(ui).clicks > 0 {
                    intents.push(HomeDebtsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    /// The form to record an amount on the item shown, and its button.
    fn record_form(&mut self, ui: &mut Ui, record: &Record<'_>, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let draft = self.model.amount_draft();
        let buffers = &mut self.buffers;
        let intents = form(ui, record.heading, |ui| {
            let mut intents = Vec::new();
            let mut next: AmountDraft = draft.clone();
            if let Some(month) =
                month_field(ui, tr("Month recorded"), buffers, &field_key(record.prefix, 21), Some(draft.as_of))
            {
                next.as_of = month;
            }
            let amount_key = field_key(record.prefix, 22);
            let input = NumberInput::new(record.amount, &amount_key, draft.amount, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("An amount recorded for a month that has one replaces it."));
            if let Some(amount) = number_field(ui, buffers, input) {
                next.amount = amount;
            }
            if next != draft {
                intents.push(HomeDebtsIntent::EditAmount(next));
            }
            if Button::new(record.button.to_owned()).show(ui).clicks > 0 {
                intents.push(HomeDebtsIntent::Record);
            }
            intents
        });
        out.intents.extend(intents);
    }

    fn property_detail(&mut self, ui: &mut Ui, property: &PropertyItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        // Keyed apart from a debt's fields, so a property and a debt of the same id never share what is typed.
        let prefix = format!("#{}", property.id);
        let (model, buffers) = (&self.model, &mut self.buffers);
        let changed = form(ui, &property.name, |ui| {
            let mut next = property.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &property.name) {
                next.name = name;
            }
            if let Some(usage) = choice(ui, tr("Used as"), property.usage, &usage_entries()) {
                next.usage = usage;
            }
            let edits =
                pack_form(ui, &field_key(&prefix, 2), model.property_fields(), &property.pack, buffers, &currency);
            if !edits.is_empty() {
                let mut pack = next.pack.as_object().cloned().unwrap_or_default();
                for (name, value) in edits {
                    if value.is_null() {
                        pack.remove(&name);
                    } else {
                        pack.insert(name, value);
                    }
                }
                next.pack = Value::Object(pack);
            }
            (next != *property).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(HomeDebtsIntent::UpdateProperty(next));
        }
        Text::new(trf("Owned by {owners}.", &[("owners", &owners_text(&property.owners, &people))])).show(ui);
        Text::new(growth_text(&property.growth)).show(ui);
        let basis = match property.cost_basis {
            Some(basis) => trf("Cost basis: {amount}.", &[("amount", &money(&currency, basis, Style::Full))]),
            None => tr("No cost basis is recorded.").to_owned(),
        };
        Text::new(basis).show(ui);
        Text::new(tr("Changing owners, growth and cost basis on this screen is not built yet."))
            .shade(Shade::Muted)
            .show(ui);

        Text::new(tr("Recorded values, in the money of each month")).role(TypeRole::BodyStrong).show(ui);
        let mut observations = property.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let rows: Vec<Vec<String>> =
            observations.iter().map(|o| vec![month_text(o.as_of), money(&currency, o.value, Style::Full)]).collect();
        let headers = vec![tr("Month").to_owned(), tr("Value").to_owned()];
        let label = trf("Recorded values of {property}", &[("property", &property.name)]);
        table(ui, &TableData { label, headers, rows }, &TableOptions::amounts());
        let record = Record {
            heading: tr("Record a value"),
            prefix: &prefix,
            amount: tr("Value to record"),
            button: tr("Record the value"),
        };
        self.record_form(ui, &record, out);
        let remove = Button::new(tr("Remove the property…"))
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(HomeDebtsIntent::AskRemove(Item::Property(property.id.clone())));
        }
    }

    fn debt_detail(&mut self, ui: &mut Ui, debt: &DebtItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let people = self.model.reading().map(|r| people_names(&r.household)).unwrap_or_default();
        // Keyed apart from a property's fields, so a property and a debt of the same id never share what is typed.
        let prefix = format!("&{}", debt.id);
        let (model, buffers) = (&self.model, &mut self.buffers);
        // A switch to a fixed monthly payment is held here until its amount is typed: no payment is made up.
        let pending = &mut self.to_payment;
        let held = pending.as_deref() == Some(debt.id.as_str());
        let changed = form(ui, &debt.name, |ui| {
            let mut next = debt.clone();
            if let Some(name) = required_text_field(ui, tr("Name"), buffers, &field_key(&prefix, 1), &debt.name) {
                next.name = name;
            }
            if let Some(kind) = choice(ui, tr("Kind"), debt.kind, &kind_entries()) {
                next.kind = kind;
            }
            match debt.rate.as_slice() {
                [] => {
                    Text::new(tr("No interest rate is set.")).show(ui);
                    Text::new(tr("Setting a rate on this screen is not built yet.")).shade(Shade::Muted).show(ui);
                }
                [step] => {
                    let rate_key = field_key(&prefix, 2);
                    let input = NumberInput::new(
                        tr("Yearly interest rate"),
                        &rate_key,
                        Some(step.annual_rate),
                        Number::Percent,
                    )
                    .range(Some(0.0), Some(1.0))
                    .required();
                    if let Some(Some(rate)) = number_field(ui, buffers, input)
                        && let Some(first) = next.rate.first_mut()
                    {
                        first.annual_rate = rate;
                    }
                }
                steps => {
                    let listed: Vec<String> = steps
                        .iter()
                        .map(|s| {
                            trf(
                                "{rate}% from {month}",
                                &[
                                    ("rate", &((s.annual_rate * 10000.0).round() / 100.0).to_string()),
                                    ("month", &month_text(s.from)),
                                ],
                            )
                        })
                        .collect();
                    Text::new(trf("Interest rates: {rates}.", &[("rates", &listed.join("; "))])).show(ui);
                    Text::new(tr("Changing a debt with several rate steps on this screen is not built yet."))
                        .shade(Shade::Muted)
                        .show(ui);
                }
            }
            let kind = if held { RepaymentKind::Payment } else { repayment_kind(&debt.repayment) };
            let as_of = debt.latest().map_or(Month { year: 2000, month: 1 }, |o| o.as_of);
            if let Some(picked) = choice(ui, tr("Repayment"), kind, &repayment_entries())
                && picked != kind
            {
                let ends = match &debt.repayment {
                    Repayment::Term { ends } | Repayment::InterestOnly { ends } => *ends,
                    Repayment::Payment { .. } => Month { year: as_of.year + 20, month: as_of.month },
                };
                *pending = None;
                match picked {
                    RepaymentKind::Payment => *pending = Some(debt.id.clone()),
                    RepaymentKind::Term => next.repayment = Repayment::Term { ends },
                    RepaymentKind::InterestOnly => next.repayment = Repayment::InterestOnly { ends },
                }
            }
            let payment = match &debt.repayment {
                Repayment::Payment { monthly } => Some(Some(*monthly)),
                _ if pending.as_deref() == Some(debt.id.as_str()) => Some(None),
                _ => None,
            };
            if let Some(monthly) = payment {
                let monthly_key = field_key(&prefix, 3);
                let input = NumberInput::new(tr("Monthly payment"), &monthly_key, monthly, Number::Money(&currency))
                    .range(Some(0.0), None)
                    .required();
                if monthly.is_none() {
                    Text::new(tr("Type the monthly payment: the repayment changes once it is typed."))
                        .shade(Shade::Muted)
                        .show(ui);
                }
                if let Some(Some(amount)) = number_field(ui, buffers, input) {
                    next.repayment = Repayment::Payment { monthly: amount };
                    *pending = None;
                }
            } else if let Repayment::Term { ends } | Repayment::InterestOnly { ends } = &debt.repayment
                && let Some(month) = month_field(ui, tr("Month it ends"), buffers, &field_key(&prefix, 4), Some(*ends))
                && let Repayment::Term { ends: slot } | Repayment::InterestOnly { ends: slot } = &mut next.repayment
            {
                *slot = month;
            }
            if let Some(secured) = choice(ui, tr("Secured on"), debt.secured_on.clone(), &secured_entries(model)) {
                next.secured_on = secured;
            }
            (next != *debt).then_some(next)
        });
        if let Some(next) = changed {
            out.intents.push(HomeDebtsIntent::UpdateDebt(next));
        }
        Text::new(trf(
            "Owed by {owners}; {terms}.",
            &[("owners", &owners_text(&debt.owners, &people)), ("terms", &self.model.repayment_text(debt))],
        ))
        .show(ui);
        Text::new(tr("Changing owners on this screen is not built yet.")).shade(Shade::Muted).show(ui);

        self.schedule(ui, debt);

        Text::new(tr("Recorded balances, in the money of each month")).role(TypeRole::BodyStrong).show(ui);
        let mut observations = debt.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let rows: Vec<Vec<String>> =
            observations.iter().map(|o| vec![month_text(o.as_of), money(&currency, o.balance, Style::Full)]).collect();
        let headers = vec![tr("Month").to_owned(), tr("Balance").to_owned()];
        let label = trf("Recorded balances of {debt}", &[("debt", &debt.name)]);
        table(ui, &TableData { label, headers, rows }, &TableOptions::amounts());
        let record = Record {
            heading: tr("Record a balance"),
            prefix: &prefix,
            amount: tr("Balance to record"),
            button: tr("Record the balance"),
        };
        self.record_form(ui, &record, out);
        let remove = Button::new(tr("Remove the debt…"))
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(HomeDebtsIntent::AskRemove(Item::Debt(debt.id.clone())));
        }
    }

    /// The debt's schedule in the current scenario: when it is cleared, and its payments, interest and balance by year.
    fn schedule(&mut self, ui: &mut Ui, debt: &DebtItem) {
        let currency = self.model.currency().to_owned();
        let amount = |v: f64| money(&currency, v, Style::NoMinor);
        Text::new(tr("Schedule, in the money of each month")).role(TypeRole::BodyStrong).show(ui);
        let schedule = match self.model.schedule(&debt.id) {
            Some(Schedule::Ready(schedule)) => schedule.clone(),
            Some(Schedule::Failed(why)) => {
                Notice::new(Tone::Warn, why.clone()).show(ui);
                return;
            }
            None => {
                Text::new(tr("The household has no scenario, so no schedule can be worked out.")).show(ui);
                return;
            }
        };
        let years = self.model.schedule_years(&debt.id);
        let payments: f64 = years.iter().map(|y| y.payments).sum();
        let interest: f64 = years.iter().map(|y| y.interest).sum();
        let cleared = match schedule.cleared {
            Some(month) => trf("It is cleared in {month}.", &[("month", &month_text(month))]),
            None => tr("It is not cleared within the plan.").to_owned(),
        };
        Text::new(trf(
            "From {opening} owed, {payments} is paid in all, {interest} of it interest. {cleared}",
            &[
                ("opening", &amount(schedule.opening)),
                ("payments", &amount(payments)),
                ("interest", &amount(interest)),
                ("cleared", &cleared),
            ],
        ))
        .show(ui);
        if !schedule.overpayments_included {
            Text::new(tr("The schedule follows the debt's own terms: overpayments that events make are not in it."))
                .shade(Shade::Muted)
                .show(ui);
        }
        let context = super::common::warning_context(self.model.reading());
        for warning in &schedule.warnings {
            Notice::new(Tone::Warn, super::common::warning_text(warning, &context)).show(ui);
        }
        let labels: Vec<String> = years.iter().map(|y| y.year.to_string()).collect();
        let series =
            vec![(tr("Balance owed at the end of the year").to_owned(), years.iter().map(|y| y.balance).collect())];
        let chart = SeriesChart {
            heading: &trf("{debt}: balance owed by year", &[("debt", &debt.name)]),
            labels: &labels,
            series: &series,
            kind: ChartKind::Lines,
            currency: &currency,
            shares: false,
            point: tr("Year shown"),
        };
        series_chart(ui, &field_key(&debt.id, 30), &chart, &mut self.buffers);
        let headers = vec![
            tr("Year").to_owned(),
            tr("Payments").to_owned(),
            tr("Interest").to_owned(),
            tr("Balance at the end").to_owned(),
        ];
        let rows: Vec<Vec<String>> = years
            .iter()
            .map(|y| vec![y.year.to_string(), amount(y.payments), amount(y.interest), amount(y.balance)])
            .collect();
        let label = trf("Schedule of {debt} by year", &[("debt", &debt.name)]);
        table(ui, &TableData { label, headers, rows }, &TableOptions::amounts());
    }
}
