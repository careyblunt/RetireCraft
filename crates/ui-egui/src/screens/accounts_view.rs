//! The Accounts screen's view (docs/07 §11.2, §11.7 C1, C7, C9): it reads the [`AccountsModel`] and turns what the
//! user does into [`AccountsIntent`]s, which it hands to the model once the pass has drawn. It changes nothing itself.

use super::accounts::{AccountDraft, AccountsIntent, AccountsModel, BalanceDraft, Grouping};
use super::data::{AccountItem, Allocation, Role};
use super::fields::{
    Buffers, ChartKind, Number, NumberInput, SeriesChart, choice, field_key, form, month_field, number_field,
    pack_form, reading_notices, removal_question, required_text_field, series_chart, text_field_at,
};
use crate::chart::{TableData, TableOptions, table};
use crate::format::{money, month_text};
use crate::i18n::{tr, trf};
use crate::pass;
use crate::shell::ShellModel;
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

/// The Accounts screen: its view model and what its view keeps between passes.
#[derive(Default)]
pub struct AccountsScreen {
    /// The view model.
    pub model: AccountsModel,
    buffers: Buffers,
    /// Where the focus goes back to once the next pass has drawn: a question or a form closed.
    focus_back: Option<Back>,
    /// An account switched to a fixed yearly rate, held until its rate is typed: the account's id.
    to_fixed: Option<String>,
}

/// The control the focus goes back to when a question or a form closes, or goes to when the form opens (C9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Back {
    /// The remove button of the item shown, or the add button when no item is left to show.
    Remove,
    /// The add button.
    Add,
    /// The first field of the add form that has just opened.
    Form,
}

impl Back {
    /// The control to focus among those a pass drew.
    pub(super) fn target(self, remove: Option<Id>, add: Option<Id>, form: Option<Id>) -> Option<Id> {
        match self {
            Back::Remove => remove.or(add),
            Back::Add => add,
            Back::Form => form,
        }
    }
}

/// The tiers an account's money can be invested at, as the form offers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    VeryAggressive,
    Aggressive,
    Moderate,
    Conservative,
    VeryConservative,
    Fixed,
}

impl Tier {
    fn of(allocation: Allocation) -> Tier {
        match allocation {
            Allocation::VeryAggressive => Tier::VeryAggressive,
            Allocation::Aggressive => Tier::Aggressive,
            Allocation::Moderate => Tier::Moderate,
            Allocation::Conservative => Tier::Conservative,
            Allocation::VeryConservative => Tier::VeryConservative,
            Allocation::FixedRate(_) => Tier::Fixed,
        }
    }

    fn allocation(self, rate: f64) -> Allocation {
        match self {
            Tier::VeryAggressive => Allocation::VeryAggressive,
            Tier::Aggressive => Allocation::Aggressive,
            Tier::Moderate => Allocation::Moderate,
            Tier::Conservative => Allocation::Conservative,
            Tier::VeryConservative => Allocation::VeryConservative,
            Tier::Fixed => Allocation::FixedRate(rate),
        }
    }

    fn entries() -> Vec<Entry<Tier>> {
        vec![
            Entry::new(Tier::VeryAggressive, tr("Very aggressive")),
            Entry::new(Tier::Aggressive, tr("Aggressive")),
            Entry::new(Tier::Moderate, tr("Moderate")),
            Entry::new(Tier::Conservative, tr("Conservative")),
            Entry::new(Tier::VeryConservative, tr("Very conservative")),
            Entry::new(Tier::Fixed, tr("A fixed yearly rate")),
        ]
    }
}

/// What the account's settings form committed.
#[derive(Default)]
struct Settings {
    name: Option<String>,
    owner: Option<String>,
    kind: Option<String>,
    allocation: Option<Allocation>,
    fee: Option<f64>,
    pack: Vec<(String, Value)>,
    /// The name field of a new account's draft, as drawn: the form's first field.
    name_field: Option<Id>,
}

/// What the settings form shows: an account's, or a new account's draft.
struct Shape<'a> {
    name: &'a str,
    owner: &'a str,
    kind: &'a str,
    allocation: Allocation,
    fee: f64,
    pack: &'a Value,
    /// An account that exists, rather than a new account's draft: its name may not be emptied, and its kind is
    /// shown, not changed.
    existing: bool,
}

/// The settings every account has, and its kind's own facts: the same form for a new account and for one shown. Each
/// field's committed edit comes back in [`Settings`].
fn settings_form(
    ui: &mut Ui,
    model: &AccountsModel,
    buffers: &mut Buffers,
    prefix: &str,
    shape: &Shape<'_>,
    to_fixed: &mut bool,
) -> Settings {
    let people: Vec<Entry<String>> = model
        .reading()
        .map(|r| r.household.people.iter().map(|p| Entry::new(p.id.clone(), p.name.clone())).collect())
        .unwrap_or_default();
    let kinds: Vec<Entry<String>> =
        model.kinds().iter().map(|k| Entry::new(k.id.clone(), model.kind_name(&k.id))).collect();
    let currency = model.currency().to_owned();
    let (name, name_field) = if shape.existing {
        (required_text_field(ui, tr("Name"), buffers, &field_key(prefix, 1), shape.name), None)
    } else {
        text_field_at(ui, tr("Name"), buffers, &field_key(prefix, 1), shape.name)
    };
    let owner = choice(ui, tr("Owner"), shape.owner.to_owned(), &people);
    let kind = if shape.existing {
        // The kind's facts and every scenario's policy for the account belong to its kind, so a new kind is a new
        // account (rule 15: said, not offered and then refused).
        Text::new(trf("Kind: {kind}", &[("kind", &model.kind_name(shape.kind))])).show(ui);
        Text::new(tr("To change the kind, remove the account and add it again.")).shade(Shade::Muted).show(ui);
        None
    } else {
        choice(ui, tr("Kind"), shape.kind.to_owned(), &kinds)
    };
    // An account that exists is switched to a fixed rate only once its rate is typed: no rate is made up. A new
    // account's draft takes the switch at once, since nothing is committed until it is added.
    let held = shape.existing && *to_fixed;
    let shown = if held { Tier::Fixed } else { Tier::of(shape.allocation) };
    let mut allocation = None;
    if let Some(tier) = choice(ui, tr("Invested as"), shown, &Tier::entries())
        && tier != shown
    {
        *to_fixed = shape.existing && tier == Tier::Fixed && !matches!(shape.allocation, Allocation::FixedRate(_));
        if !*to_fixed {
            allocation = Some(tier.allocation(0.0));
        }
    }
    let rate = match shape.allocation {
        Allocation::FixedRate(rate) if !(*to_fixed) => Some(Some(rate)),
        _ if shape.existing && *to_fixed => Some(None),
        _ => None,
    };
    if let Some(rate) = rate {
        let key = field_key(prefix, 2);
        let input = NumberInput::new(tr("Fixed yearly rate"), &key, rate, Number::Percent)
            .range(Some(-1.0), Some(1.0))
            .required();
        if rate.is_none() {
            Text::new(tr("Type the yearly rate: the account changes once it is typed.")).shade(Shade::Muted).show(ui);
        }
        if let Some(Some(rate)) = number_field(ui, buffers, input) {
            allocation = Some(Allocation::FixedRate(rate));
            *to_fixed = false;
        }
    }
    let key = field_key(prefix, 3);
    let input = NumberInput::new(tr("Yearly fee"), &key, Some(shape.fee), Number::Percent)
        .range(Some(0.0), Some(1.0))
        .help(tr("The yearly charge, as a share of the balance."))
        .required();
    let fee = number_field(ui, buffers, input).flatten();
    let fields = model.kind(shape.kind).map(|k| k.fields.clone()).unwrap_or_default();
    let pack = pack_form(ui, &field_key(prefix, 4), &fields, shape.pack, buffers, &currency);
    Settings { name, owner, kind, allocation, fee, pack, name_field }
}

impl AccountsScreen {
    /// Shows the screen over the shell's household and carries out what the user asked in it.
    pub fn show(&mut self, ui: &mut Ui, shell: &mut ShellModel) {
        self.model.refresh(shell);
        self.buffers.sync(self.model.revision());
        let ctx = ui.ctx().clone();
        let mut shown = Stack::new().pad(Pad::Page).gap(Gap::Section).scroll(Scroll::vertical()).show(ui, |ui, _| {
            let mut out = Drawn::default();
            self.page(ui, shell, &mut out);
            out
        });
        let drawn = shown.settle(|_, drawn| std::mem::take(drawn)).unwrap_or_default();
        // A question or a form closed last pass: the focus goes back to the control that opened it, as this pass drew
        // it, or to the add button when the item it was on is gone. The form opened last pass: the focus goes to its
        // first field, since the add button that opened it is no longer drawn (C9). A measuring run leaves it for the
        // real run, which makes the request (#212).
        let back = pass::take(&ctx, &mut self.focus_back);
        if let Some(id) = back.and_then(|back| back.target(drawn.remove_button, drawn.add_button, drawn.first_field)) {
            focus::request(&ctx, FocusTarget::Id(id));
        }
        let opens_form = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::OpenAdd));
        let closes_dialog =
            drawn.intents.iter().any(|i| matches!(i, AccountsIntent::CancelRemove | AccountsIntent::ConfirmRemove));
        let closes_form = drawn.intents.iter().any(|i| matches!(i, AccountsIntent::CloseAdd | AccountsIntent::Add));
        if drawn.intents.iter().any(|i| matches!(i, AccountsIntent::Select(_))) {
            self.to_fixed = None;
        }
        for intent in drawn.intents {
            self.model.apply(shell, intent);
        }
        if closes_dialog {
            self.focus_back = Some(Back::Remove);
        }
        if opens_form && self.model.new_account().is_some() {
            self.focus_back = Some(Back::Form);
        }
        if closes_form && self.model.new_account().is_none() {
            self.focus_back = Some(Back::Add);
        }
        pass::announce(&ctx, || self.model.take_said());
        if self.focus_back.is_some() {
            ctx.request_repaint();
        }
    }

    fn page(&mut self, ui: &mut Ui, shell: &ShellModel, out: &mut Drawn) {
        let model = &self.model;
        if let Some(error) = model.error() {
            Notice::new(Tone::Bad, error.to_owned()).show(ui);
            return;
        }
        let Some(reading) = model.reading() else { return };
        reading_notices(ui, reading);
        self.chart(ui, out);
        self.list(ui, out);
        if self.model.new_account().is_some() {
            self.add_form(ui, out);
        }
        if let Some(account) = self.model.selected().cloned() {
            self.detail(ui, shell, &account, out);
        }
        if let Some(removal) = self.model.removal().cloned() {
            match removal_question(ui, &removal, tr("Remove the account")) {
                Some(true) => out.intents.push(AccountsIntent::ConfirmRemove),
                Some(false) => out.intents.push(AccountsIntent::CancelRemove),
                None => {}
            }
        }
    }

    fn chart(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        let entries = vec![Entry::new(Grouping::Role, tr("By role")), Entry::new(Grouping::Owner, tr("By owner"))];
        if let Some(grouping) = choice(ui, tr("Group balances"), model.grouping(), &entries) {
            out.intents.push(AccountsIntent::Group(grouping));
        }
        let recorded = model.recorded();
        let labels = recorded.labels();
        let heading = match model.grouping() {
            Grouping::Role => tr("Recorded balances by role, in the money of each month"),
            Grouping::Owner => tr("Recorded balances by owner, in the money of each month"),
        };
        let currency = model.currency().to_owned();
        let chart = SeriesChart {
            heading,
            labels: &labels,
            series: &recorded.series,
            kind: ChartKind::Stacked,
            currency: &currency,
            shares: false,
            point: tr("Month shown"),
        };
        series_chart(ui, "accounts", &chart, &mut self.buffers);
        Text::new(trf(
            "All accounts: {amount}, each at its latest recorded balance.",
            &[("amount", &money(&currency, self.model.total(), Style::NoMinor))],
        ))
        .show(ui);
    }

    fn list(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let model = &self.model;
        Text::new(tr("Accounts")).role(TypeRole::Heading).show(ui);
        if let Some(problem) = model.problem() {
            Notice::new(Tone::Warn, problem.to_owned()).show(ui);
        }
        for warning in model.warnings() {
            Notice::new(Tone::Warn, warning.clone()).show(ui);
        }
        if model.accounts().is_empty() {
            Text::new(tr("No accounts yet.")).shade(Shade::Muted).show(ui);
        }
        let currency = model.currency().to_owned();
        let selected = model.selected().map(|a| a.id.clone());
        for account in model.accounts() {
            let balance = match account.latest() {
                Some(o) => trf(
                    "{amount} at {month}",
                    &[("amount", &money(&currency, o.balance, Style::NoMinor)), ("month", &month_text(o.as_of))],
                ),
                None => tr("no balance recorded").to_owned(),
            };
            let label = trf(
                "{name}: {kind}, {owner}, {balance}",
                &[
                    ("name", &account.name),
                    ("kind", &model.kind_name(&account.kind)),
                    ("owner", &model.person_name(&account.owner)),
                    ("balance", &balance),
                ],
            );
            let on = selected.as_deref() == Some(account.id.as_str());
            if ToggleButton::new(label, Bind::given(on))
                .description(tr("Shows this account's balances, contributions and settings."))
                .show(ui)
                .clicks
                > 0
            {
                out.intents.push(AccountsIntent::Select(account.id.clone()));
            }
        }
        if model.new_account().is_none() {
            let add = Button::new(tr("Add an account")).show(ui);
            out.add_button = Some(add.response.id);
            if add.clicks > 0 {
                out.intents.push(AccountsIntent::OpenAdd);
            }
        }
    }

    fn add_form(&mut self, ui: &mut Ui, out: &mut Drawn) {
        let Some(draft) = self.model.new_account().cloned() else { return };
        let (model, buffers) = (&self.model, &mut self.buffers);
        let (intents, first) = form(ui, tr("New account"), |ui| {
            let mut intents = Vec::new();
            let mut next = draft.clone();
            let pack = Value::Object(draft.pack.clone());
            let shape = Shape {
                name: &draft.name,
                owner: &draft.owner,
                kind: &draft.kind,
                allocation: draft.allocation,
                fee: draft.fee,
                pack: &pack,
                existing: false,
            };
            let settings = settings_form(ui, model, buffers, NEW, &shape, &mut false);
            let first = settings.name_field;
            apply_to_draft(&mut next, settings);
            let currency = model.currency().to_owned();
            let key = field_key(NEW, 5);
            let input = NumberInput::new(tr("Balance"), &key, draft.balance, Number::Money(&currency))
                .help(tr("Optional: the balance to record with the account."));
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            let key = field_key(NEW, 6);
            if let Some(month) = month_field(ui, tr("Month of the balance"), buffers, &key, Some(draft.as_of)) {
                next.as_of = month;
            }
            let key = field_key(NEW, 7);
            let input = NumberInput::new(tr("Cost basis"), &key, draft.cost_basis, Number::Money(&currency))
                .range(Some(0.0), None)
                .help(tr("What the investments cost, for the tax on gains."));
            if model.kind(&next.kind).is_some_and(|k| k.role == Role::Taxable)
                && let Some(basis) = number_field(ui, buffers, input)
            {
                next.cost_basis = basis;
            }
            if next != draft {
                intents.push(AccountsIntent::EditNew(next));
            }
            Row::new().gap(Gap::Tight).show(ui, |ui, _| {
                if Button::new(tr("Add the account")).show(ui).clicks > 0 {
                    intents.push(AccountsIntent::Add);
                }
                if Button::new(tr("Cancel")).show(ui).clicks > 0 {
                    intents.push(AccountsIntent::CloseAdd);
                }
            });
            (intents, first)
        });
        out.intents.extend(intents);
        out.first_field = first;
    }

    fn detail(&mut self, ui: &mut Ui, shell: &ShellModel, account: &AccountItem, out: &mut Drawn) {
        let currency = self.model.currency().to_owned();
        let prefix = format!("={}", account.id);
        let (model, buffers) = (&self.model, &mut self.buffers);
        // A switch to a fixed rate is held here until its rate is typed.
        let mut to_fixed = self.to_fixed.as_deref() == Some(account.id.as_str());
        let changed = form(ui, &account.name, |ui| {
            let shape = Shape {
                name: &account.name,
                owner: &account.owner,
                kind: &account.kind,
                allocation: account.allocation,
                fee: account.fee,
                pack: &account.pack,
                existing: true,
            };
            changed_account(account, settings_form(ui, model, buffers, &prefix, &shape, &mut to_fixed))
        });
        self.to_fixed = to_fixed.then(|| account.id.clone());
        if let Some(changed) = changed {
            out.intents.push(AccountsIntent::Update(changed));
        }

        Text::new(tr("Recorded balances, in the money of each month")).role(TypeRole::BodyStrong).show(ui);
        let mut observations = account.observations.clone();
        observations.sort_by_key(|o| o.as_of);
        let taxable = account.role() == Role::Taxable;
        let mut headers = vec![tr("Month").to_owned(), tr("Balance").to_owned()];
        if taxable {
            headers.push(tr("Cost basis").to_owned());
        }
        let rows: Vec<Vec<String>> = observations
            .iter()
            .map(|o| {
                let mut row = vec![month_text(o.as_of), money(&currency, o.balance, Style::Full)];
                if taxable {
                    row.push(o.cost_basis.map_or_else(|| tr("none").to_owned(), |b| money(&currency, b, Style::Full)));
                }
                row
            })
            .collect();
        let label = trf("Recorded balances of {account}", &[("account", &account.name)]);
        table(ui, &TableData { label, headers, rows }, &TableOptions::amounts());

        let draft = self.model.balance_draft();
        let buffers = &mut self.buffers;
        let intents = form(ui, tr("Record a balance"), |ui| {
            let mut intents = Vec::new();
            let mut next: BalanceDraft = draft.clone();
            let key = field_key(&prefix, 8);
            let month_key = field_key(&key, 1);
            if let Some(month) = month_field(ui, tr("Month recorded"), buffers, &month_key, Some(draft.as_of)) {
                next.as_of = month;
            }
            let balance_key = field_key(&key, 2);
            let input =
                NumberInput::new(tr("Balance to record"), &balance_key, draft.balance, Number::Money(&currency))
                    .help(tr("A balance recorded for a month that has one replaces it."));
            if let Some(balance) = number_field(ui, buffers, input) {
                next.balance = balance;
            }
            let basis_key = field_key(&key, 3);
            let input =
                NumberInput::new(tr("Cost basis to record"), &basis_key, draft.cost_basis, Number::Money(&currency))
                    .range(Some(0.0), None);
            if taxable && let Some(basis) = number_field(ui, buffers, input) {
                next.cost_basis = basis;
            }
            if next != draft {
                intents.push(AccountsIntent::EditBalance(next));
            }
            if Button::new(tr("Record the balance")).show(ui).clicks > 0 {
                intents.push(AccountsIntent::Record);
            }
            intents
        });
        out.intents.extend(intents);

        match self.model.contributions(shell, &account.id) {
            Some((scenario, lines)) => {
                Text::new(trf("Contributions in {scenario}", &[("scenario", &scenario)]))
                    .role(TypeRole::BodyStrong)
                    .show(ui);
                if lines.is_empty() {
                    Text::new(tr("This scenario makes no contributions to the account.")).shade(Shade::Muted).show(ui);
                }
                for line in lines {
                    Text::new(trf("{name}: {what}", &[("name", &line.name), ("what", &line.what)])).show(ui);
                }
            }
            None => {
                Text::new(tr("The household has no scenario, so no contributions are planned."))
                    .shade(Shade::Muted)
                    .show(ui);
            }
        }
        Text::new(tr("Changing contributions on this screen is not built yet. They can be set from retirecraft-cli and over MCP with set_policy."))
            .shade(Shade::Muted)
            .show(ui);

        let remove = Button::new(tr("Remove the account…"))
            .description(tr("Shows what removing it would change, and asks before anything is removed."))
            .show(ui);
        out.remove_button = Some(remove.response.id);
        if remove.clicks > 0 {
            out.intents.push(AccountsIntent::AskRemove(account.id.clone()));
        }
    }
}

/// The key prefix of the new account form's fields.
const NEW: &str = "+";

/// What one pass drew: what the user asked, and the controls the focus goes back to.
#[derive(Default)]
struct Drawn {
    intents: Vec<AccountsIntent>,
    add_button: Option<Id>,
    remove_button: Option<Id>,
    /// The first field of the add form drawn.
    first_field: Option<Id>,
}

/// Puts what the settings form committed into a new account's draft.
fn apply_to_draft(draft: &mut AccountDraft, settings: Settings) {
    if let Some(name) = settings.name {
        draft.name = name;
    }
    if let Some(owner) = settings.owner {
        draft.owner = owner;
    }
    if let Some(kind) = settings.kind {
        draft.kind = kind;
    }
    if let Some(allocation) = settings.allocation {
        draft.allocation = allocation;
    }
    if let Some(fee) = settings.fee {
        draft.fee = fee;
    }
    for (name, value) in settings.pack {
        if value.is_null() {
            draft.pack.remove(&name);
        } else {
            draft.pack.insert(name, value);
        }
    }
}

/// The account as the settings form's committed edits make it, if they change it.
fn changed_account(account: &AccountItem, settings: Settings) -> Option<AccountItem> {
    let mut next = account.clone();
    // The name field commits only a name that is not empty; the kind is not offered for an account that exists.
    if let Some(name) = settings.name {
        next.name = name;
    }
    if let Some(owner) = settings.owner {
        next.owner = owner;
    }
    if let Some(allocation) = settings.allocation {
        next.allocation = allocation;
    }
    if let Some(fee) = settings.fee {
        next.fee = fee;
    }
    if !settings.pack.is_empty() {
        let mut pack = next.pack.as_object().cloned().unwrap_or_default();
        for (name, value) in settings.pack {
            if value.is_null() {
                pack.remove(&name);
            } else {
                pack.insert(name, value);
            }
        }
        next.pack = Value::Object(pack);
    }
    (next != *account).then_some(next)
}
