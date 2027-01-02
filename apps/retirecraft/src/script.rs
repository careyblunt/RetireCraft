//! What a run asks the window to do before its picture is taken (docs/07 §11.6, #309): turn what-if on, open the
//! warnings panel, open a form, open the folded sections (#344), and scroll a section into view. Each is done the way a
//! user or the automation interface does it: the shell's intents for the mode and the panel, a press of the form's own
//! button or of a section's disclosure through its AccessKit node, and a turn of the mouse wheel over the screen. Each
//! is then checked, and one that did not happen ends the run with the reason instead of a picture of something else
//! (AGENTS.md rule 15).
//!
//! The new effect form needs an event to add the effect to, and the task that changes a shared event in a plan needs a
//! shared event. When the task offers none, the script first adds a shared event as a user would: in the event task, on
//! a new event, it types a name and presses its add button. The household is a sample held in memory, so nothing is
//! saved.

use crate::i18n::{tr, trf};
use crate::launch::View;
use craft::egui::accesskit::Role as AccessRole;
use craft::egui::{Context, MouseWheelUnit, Pos2, Rect, Vec2, ViewportId};
use craft::keymap::{Key, Mods};
use craft::ui::contract::Role;
use craft::ui::runtime::egui::access::{AccessTree, Declared, NodeKey, is_interactive, name};
use craft::ui::runtime::windows::WindowHost;
use retirecraft_ui::shell::{ShellModel, change_label};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long the window draws after each step before the next one, so that runs land and the layout has settled.
const SETTLE: Duration = Duration::from_millis(1000);
/// The least number of frames between two steps.
const SETTLE_FRAMES: u32 = 10;
/// The room left above a section scrolled to, in points, so its heading is not cut by the edge of the screen.
const MARGIN: f32 = 8.0;
/// How many times the script looks for a folded section before it gives up: the results that hold the sections land
/// from a run on its own thread, so the first look may come before them. Each look waits for the window to settle.
const UNFOLD_LOOKS: usize = 30;

/// How many times the sections still closed are pressed again, so a fold inside a fold is opened too.
const UNFOLD_PASSES: usize = 3;

/// How many page-lengths the window is turned down while the folded sections are opened, so one below the edge of the
/// window, or inside another that has just opened there, is on the screen long enough to be pressed.
const UNFOLD_SWEEPS: usize = 4;

/// How many times a scroll that fell short is turned again.
const SCROLL_RETRIES: usize = 3;

/// A form a run can open (`RETIRECRAFT_FORM`), by the button a user presses to open it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Start: a new household (§11.8).
    Household,
    /// Accounts: the "Add or change an account" task, on a new account (#474).
    Account,
    /// Accounts: the "Add or change an account" task, with the first of the household's accounts chosen (#474).
    AccountChange,
    /// Accounts: the "Record a balance" task, with the first of the household's accounts chosen (#475).
    Balance,
    /// Accounts: the "Add or change contributions" task, on the household's first account (#476).
    Contributions,
    /// Home and debts: the "Add or change a property" task, on a new property (#477).
    Property,
    /// Home and debts: the "Add or change a property" task, with the first of the household's properties chosen (#477).
    PropertyChange,
    /// Home and debts: the "Add or change a debt" task, on a new debt (#478).
    Debt,
    /// Home and debts: the "Record a value or balance" task, with the first of the household's properties chosen, or
    /// its first debt when it has no property (#479).
    Value,
    /// Households: a new person, in the "Change the household" task (#457).
    Person,
    /// Households: the "Change the household" task, on the household's first person (#457).
    HouseholdChange,
    /// Income: the "Add or change a pension income" task, with the household's first pension income chosen (#572).
    PensionIncomeChange,
    /// Income: the "Add or change an income" task, on a new income (#455).
    Income,
    /// Income: the "Add or change an income" task, with the first of the plan's incomes chosen (#455).
    IncomeChange,
    /// Income: the "Add or change an annuity purchase" task, on a new purchase (#456).
    Annuity,
    /// Spending: the "Add or change an expense" task, on a new expense (#501).
    Expense,
    /// Spending: the "Set the spending rule" task, on the plan's rule (#502).
    Rule,
    /// Spending: the same task with a guardrail chosen and its trigger, release and cut typed, as a user types them, so
    /// the picture shows "Advanced: the guardrail" open (#515 review).
    Guardrail,
    /// Spending: the "Change the sustainable spending search" task, on the run's settings (#503).
    Search,
    /// Plans: the "Copy, rename or delete a plan" task, on the current plan (#558).
    PlanCopy,
    /// Plans: the "Retirement and life expectancy" task (#558).
    PlanDates,
    /// Plans: the "Inflation and returns" task (#558).
    PlanFigures,
    /// Plans: the "Country rules for this plan" task (#558).
    PlanRules,
    /// Plans: the "Moves between regions" task (#558).
    Move,
    /// Plans: the "Try a change" task (#558).
    TryChange,
    /// Plans: the same task with a month typed into "Stop saving from", as a user types it (#558).
    TryStop,
    /// Withdrawals: a new phase.
    Phase,
    /// Withdrawals: a new conversion.
    Conversion,
    /// Events: the "Add a one-off payment out" task, on a new one (#505).
    PaymentOut,
    /// Events: the "Add a one-off payment in" task, on a new one (#505).
    PaymentIn,
    /// Events: the "Add a period of extra spending" task, on a new one (#505).
    ExtraSpending,
    /// Events: the "Add a period of extra income" task, on a new one (#505).
    ExtraIncome,
    /// Events: the "Buy a property" task, on a new one (#506).
    Purchase,
    /// Events: the "Sell a property" task, on a new one (#506).
    Sale,
    /// Events: the "Pay off a debt early" task, on a new one (#506).
    Repayment,
    /// Events: the "Add or change an event" task, on a new event (#504).
    Event,
    /// Events: the "Add or change an event" task, with the first event chosen and "Add an effect" pressed (#504).
    Effect,
    /// Events: the "Change a shared event in this plan" task, with the first shared event chosen (#507).
    Override,
}

impl Form {
    /// Every form: Create and the household's task on Start, then the rest in the order the rail lists their screens.
    pub const ALL: [Form; 38] = [
        Form::Household,
        Form::HouseholdChange,
        Form::Person,
        Form::Account,
        Form::AccountChange,
        Form::Balance,
        Form::Contributions,
        Form::PensionIncomeChange,
        Form::Property,
        Form::PropertyChange,
        Form::Debt,
        Form::Value,
        Form::Income,
        Form::IncomeChange,
        Form::Annuity,
        Form::Expense,
        Form::Rule,
        Form::Guardrail,
        Form::Search,
        Form::PlanCopy,
        Form::PlanDates,
        Form::PlanFigures,
        Form::PlanRules,
        Form::Move,
        Form::TryChange,
        Form::TryStop,
        Form::Phase,
        Form::Conversion,
        Form::PaymentOut,
        Form::PaymentIn,
        Form::ExtraSpending,
        Form::ExtraIncome,
        Form::Purchase,
        Form::Sale,
        Form::Repayment,
        Form::Event,
        Form::Effect,
        Form::Override,
    ];

    /// The form's key, which `RETIRECRAFT_FORM` takes.
    pub fn key(self) -> &'static str {
        match self {
            Form::Household => "new-household",
            Form::Account => "new-account",
            Form::AccountChange => "change-account",
            Form::Balance => "record-balance",
            Form::Contributions => "change-contributions",
            Form::Property => "new-property",
            Form::PropertyChange => "change-property",
            Form::Debt => "new-debt",
            Form::Value => "record-value",
            Form::Person => "new-person",
            Form::HouseholdChange => "change-household",
            Form::PensionIncomeChange => "change-pension-income",
            Form::Income => "new-income",
            Form::IncomeChange => "change-income",
            Form::Annuity => "new-annuity",
            Form::Expense => "new-expense",
            Form::Rule => "set-spending-rule",
            Form::Guardrail => "set-spending-guardrail",
            Form::Search => "change-search",
            Form::PlanCopy => "copy-plan",
            Form::PlanDates => "change-plan-dates",
            Form::PlanFigures => "change-plan-figures",
            Form::PlanRules => "change-plan-rules",
            Form::Move => "new-move",
            Form::TryChange => "try-a-change",
            Form::TryStop => "try-a-change-stop",
            Form::Phase => "new-phase",
            Form::Conversion => "new-conversion",
            Form::PaymentOut => "new-payment-out",
            Form::PaymentIn => "new-payment-in",
            Form::ExtraSpending => "new-extra-spending",
            Form::ExtraIncome => "new-extra-income",
            Form::Purchase => "new-property-purchase",
            Form::Sale => "new-property-sale",
            Form::Repayment => "new-early-repayment",
            Form::Event => "new-event",
            Form::Effect => "new-effect",
            Form::Override => "change-shared-event",
        }
    }

    /// The form a key names, in any case.
    pub fn from_key(key: &str) -> Option<Form> {
        Form::ALL.iter().copied().find(|form| form.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The view the form is on.
    pub fn view(self) -> View {
        match self {
            Form::Household | Form::Person | Form::HouseholdChange => View::Start,
            Form::Account | Form::AccountChange | Form::Balance | Form::Contributions => View::Accounts,
            Form::Property | Form::PropertyChange | Form::Debt | Form::Value => View::HomeAndDebts,
            Form::Income | Form::IncomeChange | Form::Annuity | Form::PensionIncomeChange => View::Income,
            Form::Expense => View::Expenses,
            Form::Rule | Form::Guardrail | Form::Search => View::SpendingRule,
            Form::PlanCopy
            | Form::PlanDates
            | Form::PlanFigures
            | Form::PlanRules
            | Form::Move
            | Form::TryChange
            | Form::TryStop => View::Scenarios,
            Form::Phase | Form::Conversion => View::Withdrawals,
            Form::PaymentOut
            | Form::PaymentIn
            | Form::ExtraSpending
            | Form::ExtraIncome
            | Form::Purchase
            | Form::Sale
            | Form::Repayment
            | Form::Event
            | Form::Effect
            | Form::Override => View::Events,
        }
    }

    /// The button that opens the form, in the language in use.
    pub fn opener(self) -> &'static str {
        match self {
            Form::Household => tr("Create a household"),
            Form::Account | Form::AccountChange => tr("Add or change an account"),
            Form::Balance => tr("Record a balance"),
            Form::Contributions => tr("Add or change contributions"),
            Form::Property | Form::PropertyChange => tr("Add or change a property"),
            Form::Debt => tr("Add or change a debt"),
            Form::Value => tr("Record a value or balance"),
            // The open household's own action, named with it: [`Form::label`] gives it.
            Form::Person | Form::HouseholdChange => tr("Change the household"),
            Form::Income | Form::IncomeChange => tr("Add or change an income"),
            Form::Annuity => tr("Add or change an annuity purchase"),
            Form::PensionIncomeChange => tr("Add or change a pension income"),
            Form::Expense => tr("Add or change an expense"),
            Form::Rule | Form::Guardrail => tr("Set the spending rule"),
            Form::Search => tr("Change the sustainable spending search"),
            Form::PlanCopy => tr("Copy, rename or delete a plan"),
            Form::PlanDates => tr("Retirement and life expectancy"),
            Form::PlanFigures => tr("Inflation and returns"),
            Form::PlanRules => tr("Country rules for this plan"),
            Form::Move => tr("Moves between regions"),
            Form::TryChange | Form::TryStop => tr("Try a change"),
            Form::Phase => tr("Phases and the order of accounts"),
            Form::Conversion => tr("Conversions"),
            Form::PaymentOut => tr("Add a one-off payment out"),
            Form::PaymentIn => tr("Add a one-off payment in"),
            Form::ExtraSpending => tr("Add a period of extra spending"),
            Form::ExtraIncome => tr("Add a period of extra income"),
            Form::Purchase => tr("Buy a property"),
            Form::Sale => tr("Sell a property"),
            Form::Repayment => tr("Pay off a debt early"),
            Form::Event | Form::Effect => tr("Add or change an event"),
            Form::Override => tr("Change a shared event in this plan"),
        }
    }

    /// The name of the button that opens the form on the window of `shell`: [`Form::opener`], but for the open
    /// household's "Change" action, which is named with the household (#457).
    pub fn label(self, shell: &ShellModel) -> String {
        match self {
            Form::Person | Form::HouseholdChange => change_label(shell.household_name().unwrap_or_default()),
            _ => self.opener().to_owned(),
        }
    }

    /// What the form's task is to answer its first question, which item, with, as a user chooses one
    /// (docs/ui-style-guide.md §4): its first existing item, so the picture shows an item being changed, or a new one.
    fn picks(self) -> Option<Pick> {
        match self {
            Form::IncomeChange
            | Form::AccountChange
            | Form::Balance
            | Form::PropertyChange
            | Form::Value
            | Form::Effect
            | Form::Override
            | Form::PensionIncomeChange => Some(Pick::First),
            Form::Person | Form::Phase => Some(Pick::New),
            _ => None,
        }
    }

    /// The button that adds what the form holds, in the language in use: it is drawn only while the form is open.
    pub fn submit(self) -> &'static str {
        match self {
            Form::Household => tr("Create the household"),
            Form::Account => tr("Add the account"),
            Form::AccountChange => tr("Save the changes"),
            Form::Balance => tr("Record the balance"),
            Form::Contributions => tr("Save the contributions"),
            Form::Property => tr("Add the property"),
            Form::PropertyChange => tr("Save the changes"),
            Form::Debt => tr("Add the debt"),
            // The first item is a property when the household has one: its confirm records a value. In a household
            // with debts and no property it would read "Record the balance"; every built-in sample has a property.
            Form::Value => tr("Record the value"),
            Form::Person => tr("Add the person"),
            Form::HouseholdChange => tr("Save the changes"),
            Form::PensionIncomeChange => tr("Save the changes"),
            Form::Income => tr("Add the income"),
            Form::IncomeChange => tr("Save the changes"),
            Form::Annuity => tr("Add the annuity purchase"),
            Form::Expense => tr("Add the expense"),
            Form::Rule | Form::Guardrail => tr("Save the spending rule"),
            Form::Search => tr("Search again with these settings"),
            Form::PlanCopy => tr("Rename the plan"),
            Form::PlanDates | Form::PlanFigures | Form::PlanRules | Form::Move => tr("Save the changes"),
            Form::TryChange | Form::TryStop => tr("Try these changes"),
            Form::Phase => tr("Save the phases"),
            Form::Conversion => tr("Save the conversions"),
            Form::PaymentOut => tr("Add the one-off payment out"),
            Form::PaymentIn => tr("Add the one-off payment in"),
            Form::ExtraSpending => tr("Add the period of extra spending"),
            Form::ExtraIncome => tr("Add the period of extra income"),
            Form::Purchase => tr("Add the property purchase"),
            Form::Sale => tr("Add the property sale"),
            Form::Repayment => tr("Add the early repayment"),
            Form::Event => tr("Add the event"),
            Form::Effect | Form::Override => tr("Save the changes"),
        }
    }
}

/// The choice a task's first question is answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    /// Its first existing item.
    First,
    /// A new one.
    New,
}

/// One step of a script.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// Check that what-if is on and the panel open, as asked.
    Check,
    /// Press the button that opens the form.
    Open(Form),
    /// Choose the task's first existing item, its first radio button.
    Pick(Form),
    /// Check that the form opened.
    Opened(Form),
    /// Type `text` into the field named `field`.
    Type {
        /// The field's name.
        field: String,
        /// What is typed.
        text: String,
    },
    /// Press the button named so.
    Press(String),
    /// Press the folded sections in view, then turn the page down by most of a window; with none left to turn, back to
    /// the top.
    Sweep(usize),
    /// Press a key, with its modifiers, where the focus is.
    Key(Key, Mods),
    /// Press the disclosure of every folded section on the screen that is closed; the count is of the looks made for
    /// one, while the screen shows none yet.
    Unfold(usize),
    /// Check that no folded section is left closed.
    Unfolded,
    /// Turn the wheel over one of the regions that scroll the section named, counted from the outermost, so that what
    /// it holds of the section comes to its top.
    Scroll(String, usize),
    /// Move the pointer to the window's corner, once the wheel has settled, so no hover lands in the picture.
    Rest,
    /// Check that the section is in view.
    Scrolled(String),
}

/// What a run asks of the window before its picture, step by step, each after the window has settled.
pub struct Script {
    what_if: bool,
    panel: bool,
    steps: VecDeque<Step>,
    since: Option<Instant>,
    frames: u32,
    outcome: Option<Result<(), String>>,
    /// Whether an event was added for the new effect form.
    seeded: bool,
    /// Whether the folded sections were opened to find the button of the form.
    revealed: bool,
    /// How many more times a section left closed is pressed again: one inside another, such as the figures inside a
    /// chart's "About this chart", shows only once the one around it is open.
    unfold_passes: usize,
    /// How many more times a scroll that fell short is turned again: a page far longer than the window takes more than
    /// one turn of the wheel.
    scroll_retries: usize,
    /// How long the window draws between two steps.
    settle: Duration,
}

impl Script {
    /// The script of a run: `what_if` and `panel` are asked of the shell at its start; the form is opened, then the
    /// section scrolled to.
    pub fn new(what_if: bool, panel: bool, form: Option<Form>, scroll_to: Option<String>) -> Self {
        let mut steps = VecDeque::new();
        if what_if || panel {
            steps.push_back(Step::Check);
        }
        if let Some(form) = form {
            steps.push_back(Step::Open(form));
            if form.picks().is_some() {
                steps.push_back(Step::Pick(form));
            }
            // A new effect is added to the event chosen, as a user adds one, in what is typed (#504).
            if form == Form::Effect {
                steps.push_back(Step::Press(tr("Add an effect").to_owned()));
            }
            steps.push_back(Step::Opened(form));
            if form == Form::Guardrail {
                steps.extend(guardrail_steps());
            }
            if form == Form::TryStop {
                steps.extend(stop_steps());
            }
        }
        if let Some(name) = scroll_to {
            steps.extend([Step::Scroll(name.clone(), 0), Step::Rest, Step::Scrolled(name)]);
        }
        Script {
            what_if,
            panel,
            steps,
            since: None,
            frames: 0,
            outcome: None,
            seeded: false,
            revealed: false,
            unfold_passes: UNFOLD_PASSES,
            scroll_retries: SCROLL_RETRIES,
            settle: SETTLE,
        }
    }

    /// The same script with another time between two steps.
    #[must_use]
    pub fn settle(mut self, settle: Duration) -> Self {
        self.settle = settle;
        self
    }

    /// The same script, opening the folded sections of the screen once the form is open and before the scroll, so a
    /// section scrolled to shows what it holds.
    #[must_use]
    pub fn unfolding(mut self) -> Self {
        let at = self.steps.iter().position(|step| matches!(step, Step::Scroll(..))).unwrap_or(self.steps.len());
        self.steps.insert(at, Step::Unfolded);
        self.steps.insert(at, Step::Sweep(UNFOLD_SWEEPS));
        self.steps.insert(at, Step::Unfold(0));
        // Results that land after the sweep, such as the simulated paths on a slow machine, bring folded sections the
        // sweep never saw: once the section is scrolled to, those in view are opened too.
        if matches!(self.steps.back(), Some(Step::Scrolled(_))) {
            self.steps.extend([Step::Unfold(0), Step::Unfolded]);
        }
        self
    }

    /// How the script ended: `None` while it runs, else whether every step did what it was to do.
    pub fn outcome(&self) -> Option<&Result<(), String>> {
        self.outcome.as_ref()
    }

    /// Called every frame, before it is drawn: takes the next step once the window has settled since the last one.
    pub fn step(&mut self, ctx: &Context, shell: &ShellModel) {
        if self.outcome.is_some() {
            return;
        }
        ctx.request_repaint();
        let since = *self.since.get_or_insert_with(|| {
            // The steps find what they press and check in the tree of the last frame.
            WindowHost::of(ctx).keep_access_trees();
            Instant::now()
        });
        self.frames += 1;
        if self.frames < SETTLE_FRAMES || since.elapsed() < self.settle {
            return;
        }
        (self.since, self.frames) = (None, 0);
        let Some(step) = self.steps.pop_front() else {
            self.outcome = Some(Ok(()));
            return;
        };
        let host = WindowHost::of(ctx);
        let tree = host.access_tree(ViewportId::ROOT);
        let result = match (&step, tree.as_deref()) {
            (Step::Check, _) => self.check(shell),
            (_, None) => Err(tr("The window gave no accessibility tree.").to_owned()),
            (Step::Pick(form @ (Form::Effect | Form::Override)), Some(tree)) if !self.seeded && !has_item(tree) => {
                self.seeded = true;
                self.seed(*form);
                Ok(())
            }
            // A form whose button sits in a folded section, such as a conversion's under "Advanced" (#432): the
            // closed sections are opened, as a user opens them, and the button looked for again once they have.
            (Step::Open(form), Some(tree))
                if !self.revealed
                    && control(tree, &form.label(shell)).is_none()
                    && disclosures(tree).iter().any(|key| tree.expanded_of(*key) == Some(false)) =>
            {
                self.revealed = true;
                self.steps.push_front(Step::Open(*form));
                unfold(&host, tree, 0).map(|_| ())
            }
            (Step::Open(form), Some(tree)) => open(&host, tree, *form, &form.label(shell)),
            (Step::Pick(form), Some(tree)) => pick(&host, tree, *form),
            (Step::Type { field, text }, Some(tree)) => type_into(&host, tree, field, text),
            (Step::Press(button), Some(tree)) => press(&host, tree, button),
            (Step::Key(key, mods), Some(_)) => {
                host.inject_key(ViewportId::ROOT, *key, *mods, false);
                Ok(())
            }
            (Step::Unfold(looks), Some(tree)) => unfold(&host, tree, *looks).map(|pressed| {
                // The results that hold the sections may not have landed yet: look again once the window settles.
                if !pressed {
                    self.steps.push_front(Step::Unfold(looks + 1));
                }
            }),
            (Step::Sweep(left), Some(tree)) => {
                sweep(&host, tree, *left);
                if *left > 0 {
                    self.steps.push_front(Step::Sweep(left - 1));
                }
                Ok(())
            }
            (Step::Unfolded, Some(tree)) => match unfolded(tree) {
                Err(_) if self.unfold_passes > 0 => {
                    self.unfold_passes -= 1;
                    self.steps.push_front(Step::Unfolded);
                    self.steps.push_front(Step::Unfold(0));
                    Ok(())
                }
                result => result,
            },
            (Step::Opened(form), Some(tree)) => opened(tree, *form, &form.label(shell)),
            (Step::Scroll(wanted, depth), Some(tree)) => scroll(&host, tree, wanted, *depth).map(|more| {
                // The regions inside it move with it, so each is turned once the one around it has settled.
                if more {
                    self.steps.push_front(Step::Scroll(wanted.clone(), depth + 1));
                }
            }),
            (Step::Rest, Some(tree)) => {
                if let Some(window) = window(tree) {
                    host.inject_move(ViewportId::ROOT, window.left_top(), Mods::default(), 0.0);
                }
                Ok(())
            }
            (Step::Scrolled(wanted), Some(tree)) => match scrolled(tree, wanted) {
                Err(_) if self.scroll_retries > 0 && named(tree, wanted).is_some() => {
                    self.scroll_retries -= 1;
                    self.steps.push_front(Step::Scrolled(wanted.clone()));
                    self.steps.push_front(Step::Rest);
                    self.steps.push_front(Step::Scroll(wanted.clone(), 0));
                    Ok(())
                }
                result => result,
            },
        };
        if let Err(message) = result {
            self.outcome = Some(Err(message));
        }
    }

    /// Puts first the steps that add a shared event in the event task opened on a new one, as a user adds one, and then
    /// open `form`'s task again and choose it. The task "Change a shared event in this plan" with no shared event links to
    /// the event task, which its first step presses (#507).
    fn seed(&mut self, form: Form) {
        let mut steps = Vec::new();
        if form == Form::Override {
            steps.push(Step::Press(Form::Event.opener().to_owned()));
        }
        steps.extend([
            Step::Type { field: tr("Name").to_owned(), text: tr("Example event").to_owned() },
            Step::Press(Form::Event.submit().to_owned()),
            Step::Open(form),
            Step::Pick(form),
        ]);
        for step in steps.into_iter().rev() {
            self.steps.push_front(step);
        }
    }

    /// What-if is on and the panel open, if they were asked for.
    fn check(&self, shell: &ShellModel) -> Result<(), String> {
        if self.what_if && !shell.what_if() {
            return Err(tr(
                "RETIRECRAFT_WHAT_IF is on, but what-if mode did not turn on. What-if mode needs a household with a plan.",
            )
            .to_owned());
        }
        if self.panel && !shell.panel() {
            return Err(tr("RETIRECRAFT_WARNINGS is open, but the warnings panel did not open.").to_owned());
        }
        Ok(())
    }
}

/// The steps that choose a guardrail in the open "Set the spending rule" task and type its values, as a user does by
/// keyboard: the rule's list is opened, moved from "No rule" to the guardrail with Down and chosen with Enter, then
/// the trigger, release and cut are typed. The sample is held in memory, and nothing is saved until the task's confirm,
/// which the script does not press.
fn guardrail_steps() -> Vec<Step> {
    let typed = |field: &str, text: &str| Step::Type { field: field.to_owned(), text: text.to_owned() };
    vec![
        Step::Press(tr("Which rule").to_owned()),
        Step::Key(Key::Down, Mods::default()),
        Step::Key(Key::Enter, Mods::default()),
        typed(tr("Cut when the portfolio falls below this share of the plan"), "80"),
        typed(tr("Restore when the portfolio is back above this share of the plan"), "90"),
        typed(tr("Cut to discretionary spending"), "10"),
    ]
}

/// The steps that type a month into the open "Try a change" task's "Stop saving from" field and commit it, as a user
/// does. The sample is held in memory, and the script does not press the task's confirm.
fn stop_steps() -> Vec<Step> {
    vec![
        Step::Type { field: tr("Stop saving from").to_owned(), text: "2027-01".to_owned() },
        Step::Key(Key::Enter, Mods::default()),
    ]
}

/// The nodes of the tree in reading order: depth first from the root, the children in their order, the hidden left out.
fn in_order(tree: &AccessTree) -> Vec<NodeKey> {
    let mut ordered = Vec::new();
    let mut pending: Vec<NodeKey> = tree.root_key().into_iter().collect();
    while let Some(key) = pending.pop() {
        if tree.is_hidden(key) {
            continue;
        }
        ordered.push(key);
        pending.extend(tree.children_of(key).into_iter().rev());
    }
    ordered
}

/// The first control named `label`.
fn control(tree: &AccessTree, label: &str) -> Option<NodeKey> {
    in_order(tree).into_iter().find(|key| name(tree, *key) == Some(label) && is_interactive(tree, *key))
}

/// Whether the task's first question offers an existing item: a radio button other than "A new one".
fn has_item(tree: &AccessTree) -> bool {
    in_order(tree).into_iter().any(|key| {
        tree.role_of(key) == Some(Role::Node(AccessRole::RadioButton)) && name(tree, key) != Some(tr("A new one"))
    })
}

/// Presses the button that opens `form`, through its AccessKit node, as an assistive technology or the automation
/// interface presses it.
fn open(host: &WindowHost, tree: &AccessTree, form: Form, button: &str) -> Result<(), String> {
    let key = control(tree, button).ok_or_else(|| {
        trf(
            "RETIRECRAFT_FORM is {form}, but the screen has no “{button}” button to open it. The household may not have what the form needs, such as an event for an effect.",
            &[("form", form.key()), ("button", button)],
        )
    })?;
    if tree.is_disabled_key(key) {
        return Err(trf(
            "RETIRECRAFT_FORM is {form}, but its “{button}” button is disabled.",
            &[("form", form.key()), ("button", button)],
        ));
    }
    host.inject_access(ViewportId::ROOT, key, Declared::Click);
    Ok(())
}

/// Answers the first question of the task `form` opened, pressed through its AccessKit node: with its first existing
/// item, the first radio button, for the question lists the items before "A new one"; or with "A new one".
fn pick(host: &WindowHost, tree: &AccessTree, form: Form) -> Result<(), String> {
    let radios =
        in_order(tree).into_iter().filter(|key| tree.role_of(*key) == Some(Role::Node(AccessRole::RadioButton)));
    let new = |key: &NodeKey| name(tree, *key) == Some(tr("A new one"));
    let found = match form.picks() {
        Some(Pick::New) => radios.into_iter().find(new).ok_or_else(|| {
            if form == Form::Phase {
                // A plan drawn in proportion has no phases: the task says to choose drawing in phases first.
                return trf(
                    "RETIRECRAFT_FORM is {form}, but the plan draws in proportion, so the task has no phases to add one to: choose drawing in phases first.",
                    &[("form", form.key())],
                );
            }
            trf(
                "RETIRECRAFT_FORM is {form}, but the task offers no new one: the household may be full.",
                &[("form", form.key())],
            )
        }),
        _ => radios.into_iter().next().filter(|key| !new(key)).ok_or_else(|| {
            trf(
                "RETIRECRAFT_FORM is {form}, but the task has no item to choose: the plan may have none yet.",
                &[("form", form.key())],
            )
        }),
    };
    let key = found?;
    host.inject_access(ViewportId::ROOT, key, Declared::Click);
    Ok(())
}

/// Clicks into the field named `field` and types `text` there, as a user types it.
fn type_into(host: &WindowHost, tree: &AccessTree, field: &str, text: &str) -> Result<(), String> {
    let key = control(tree, field).ok_or_else(|| {
        trf("The field “{field}” is not on the screen, so nothing could be typed into it.", &[("field", field)])
    })?;
    host.inject_access(ViewportId::ROOT, key, Declared::Click);
    host.inject_text(ViewportId::ROOT, text);
    // Enter commits the field, as it does for a user (§11.7 C5).
    host.inject_key(ViewportId::ROOT, Key::Enter, Mods::default(), false);
    Ok(())
}

/// Presses the button named `button`.
fn press(host: &WindowHost, tree: &AccessTree, button: &str) -> Result<(), String> {
    match control(tree, button) {
        Some(key) if !tree.is_disabled_key(key) => {
            host.inject_access(ViewportId::ROOT, key, Declared::Click);
            Ok(())
        }
        _ => Err(trf("The button “{button}” is not on the screen, or is disabled.", &[("button", button)])),
    }
}

/// The disclosures of the screen's folded sections, closed or open. A section's disclosure is the button with an expanded
/// state inside its title, a heading, inside the section's group; another control that opens something, such as a date
/// picker's button, sits in no such place.
fn disclosures(tree: &AccessTree) -> Vec<NodeKey> {
    let is =
        |key: Option<NodeKey>, role: AccessRole| key.is_some_and(|key| tree.role_of(key) == Some(Role::Node(role)));
    in_order(tree)
        .into_iter()
        .filter(|key| tree.role_of(*key) == Some(Role::Node(AccessRole::Button)) && tree.expanded_of(*key).is_some())
        .filter(|key| {
            let heading = above(tree, *key);
            is(heading, AccessRole::Heading) && is(heading.and_then(|h| above(tree, h)), AccessRole::Group)
        })
        .collect()
}

/// The nearest node above `key` that is more than a box around others: one with a role of its own.
fn above(tree: &AccessTree, key: NodeKey) -> Option<NodeKey> {
    let mut at = tree.parent_of_key(key);
    while let Some(parent) = at {
        let plain =
            matches!(tree.role_of(parent), Some(Role::Node(AccessRole::GenericContainer | AccessRole::Unknown)));
        if !plain {
            return Some(parent);
        }
        at = tree.parent_of_key(parent);
    }
    None
}

/// Presses the disclosure of each folded section that is closed, through its AccessKit node, as an assistive technology
/// presses it. `true` once there was a section to open, or every one is open already; `false` while the screen shows none
/// yet. After `UNFOLD_LOOKS` looks with none, the run ends with the reason.
fn unfold(host: &WindowHost, tree: &AccessTree, looks: usize) -> Result<bool, String> {
    let found = disclosures(tree);
    if found.is_empty() {
        return if looks + 1 < UNFOLD_LOOKS {
            Ok(false)
        } else {
            Err(tr("RETIRECRAFT_FOLDS is open, but the screen has no folded section to open.").to_owned())
        };
    }
    for key in found {
        if tree.expanded_of(key) == Some(false) && !tree.is_disabled_key(key) {
            host.inject_access(ViewportId::ROOT, key, Declared::Click);
        }
    }
    Ok(true)
}

/// One turn of the sweep that opens the folded sections: those in view are pressed, and the page is turned down by most
/// of a window; at the last turn (`left` is 0) it is turned back up to the top. A section below the edge of the window
/// is not on the screen, so it would otherwise stay closed, and one inside another shows only once that is open.
fn sweep(host: &WindowHost, tree: &AccessTree, left: usize) {
    let found = disclosures(tree);
    for key in &found {
        if tree.expanded_of(*key) == Some(false) && !tree.is_disabled_key(*key) {
            host.inject_access(ViewportId::ROOT, *key, Declared::Click);
        }
    }
    let Some(window) = window(tree) else { return };
    let region = found.first().and_then(|key| scrollers(tree, *key).first().copied()).and_then(|r| tree.bounds_of(r));
    let at = region.map_or(window.center(), |region| region.intersect(window).center());
    let by = if left == 0 { -window.height() * UNFOLD_SWEEPS as f32 * 2.0 } else { window.height() * 0.8 };
    host.inject_wheel(ViewportId::ROOT, at, Vec2::new(0.0, -by), MouseWheelUnit::Point, Mods::default());
}

/// Every folded section of the screen is open.
fn unfolded(tree: &AccessTree) -> Result<(), String> {
    let closed: Vec<&str> = disclosures(tree)
        .into_iter()
        .filter(|key| tree.expanded_of(*key) == Some(false))
        .filter_map(|key| tree.name_of(key))
        .collect();
    if closed.is_empty() {
        Ok(())
    } else {
        Err(trf(
            "RETIRECRAFT_FOLDS is open, but these sections did not open: {sections}.",
            &[("sections", &closed.join("; "))],
        ))
    }
}

/// The form is open: its add button is on the screen.
fn opened(tree: &AccessTree, form: Form, button: &str) -> Result<(), String> {
    if control(tree, form.submit()).is_none() {
        return Err(trf(
            "RETIRECRAFT_FORM is {form}: “{button}” was pressed, but the form did not open.",
            &[("form", form.key()), ("button", button)],
        ));
    }
    // A pension income is chosen only when the household has one: a task left on a new one is refused, not drawn as if
    // it were the picture asked for (rule 15).
    if form == Form::PensionIncomeChange && control(tree, tr("Remove the pension income…")).is_none() {
        return Err(trf(
            "RETIRECRAFT_FORM is {form}, but the household has no pension income to choose.",
            &[("form", form.key())],
        ));
    }
    Ok(())
}

/// The first node whose name is `wanted`, in any case, and its bounds.
fn named(tree: &AccessTree, wanted: &str) -> Option<(NodeKey, Rect)> {
    let wanted = wanted.trim();
    in_order(tree).into_iter().find_map(|key| {
        let found = tree.name_of(key).is_some_and(|label| label.trim().eq_ignore_ascii_case(wanted));
        found.then(|| tree.bounds_of(key).map(|rect| (key, rect))).flatten()
    })
}

/// The headings on the screen, for the message that says a name was not found.
fn headings(tree: &AccessTree) -> Vec<String> {
    in_order(tree)
        .into_iter()
        .filter(|key| tree.role_of(*key) == Some(Role::Node(AccessRole::Heading)))
        .filter_map(|key| tree.name_of(key).map(str::to_owned))
        .collect()
}

/// The refusal of a name that is on no node of the screen.
fn not_found(tree: &AccessTree, wanted: &str) -> String {
    let headings = headings(tree);
    if headings.is_empty() {
        // The screen's headings may be drawn as labels, with no heading role to find them by.
        return trf(
            "RETIRECRAFT_SCROLL_TO is {name}, but nothing on the screen has that name. Use the words of a heading, a label or a control as the screen shows them.",
            &[("name", wanted)],
        );
    }
    trf(
        "RETIRECRAFT_SCROLL_TO is {name}, but nothing on the screen has that name. The headings on the screen are: {headings}.",
        &[("name", wanted), ("headings", &headings.join("; "))],
    )
}

/// The regions that scroll the node, the outermost first: each node above it whose content reaches past its bounds,
/// top or bottom. AccessKit gives a scrolling region of the window no role of its own here, so it is known by what it
/// clips: a node that only groups others is as tall as they are. Above a region, its content counts only as far as the
/// region's own bounds, so the nodes around a region are not taken for regions themselves. A table that draws only the
/// rows it shows clips nothing it draws, so it is not one.
fn scrollers(tree: &AccessTree, key: NodeKey) -> Vec<NodeKey> {
    let mut found = Vec::new();
    let mut at = tree.parent_of_key(key);
    while let Some(parent) = at {
        if let Some(bounds) = tree.bounds_of(parent)
            && let Some(content) = content(tree, parent, found.last().copied())
            && (content.top() < bounds.top() - 0.5 || content.bottom() > bounds.bottom() + 0.5)
        {
            found.push(parent);
        }
        at = tree.parent_of_key(parent);
    }
    found.reverse();
    found
}

/// The window's bounds: those of the first node from the root that has any.
fn window(tree: &AccessTree) -> Option<Rect> {
    let mut at = tree.root_key();
    while let Some(key) = at {
        if let Some(bounds) = tree.bounds_of(key) {
            return Some(bounds);
        }
        at = tree.children_of(key).into_iter().next();
    }
    None
}

/// The bounds of every node below `key`, together; below `clipped`, only its own bounds.
fn content(tree: &AccessTree, key: NodeKey, clipped: Option<NodeKey>) -> Option<Rect> {
    let mut pending = tree.children_of(key);
    let mut all: Option<Rect> = None;
    while let Some(next) = pending.pop() {
        if let Some(rect) = tree.bounds_of(next) {
            all = Some(all.map_or(rect, |all| all.union(rect)));
        }
        if Some(next) != clipped {
            pending.extend(tree.children_of(next));
        }
    }
    all
}

/// Turns the wheel over the region `depth` of those that scroll the section named `wanted` (the outermost is 0), by as
/// much as brings what it holds of the section, the next region in or the section itself, to its top: always for the
/// outermost, and for a region inside it only when that is out of sight. The wheel turns
/// at a point of the region that is in the window and outside the next region in, so that the region itself, not one
/// inside it, takes the turn. The region stops at its end, so what it holds may stay lower. `true` when a region inside
/// it is still to turn.
fn scroll(host: &WindowHost, tree: &AccessTree, wanted: &str, depth: usize) -> Result<bool, String> {
    let (key, rect) = named(tree, wanted).ok_or_else(|| not_found(tree, wanted))?;
    let regions = scrollers(tree, key);
    let window = window(tree);
    let bounds = |key: NodeKey| tree.bounds_of(key);
    let (Some(region), Some(window)) = (regions.get(depth).copied().and_then(bounds), window) else {
        // Nothing (more) scrolls it: it is where it is, in view or not, which the next step checks.
        return Ok(false);
    };
    let inner = regions.get(depth + 1).copied().and_then(bounds);
    let subject = inner.unwrap_or(rect);
    let by = subject.top() - region.top() - MARGIN;
    let seen = region.intersect(window);
    // A region inside another turns only if what it holds is out of sight: the outermost brings it to the top.
    let hidden = depth == 0 || !seen.y_range().contains(subject.top());
    if hidden && by.abs() >= 1.0 && seen.is_positive() {
        let at = wheel_at(seen, inner);
        host.inject_wheel(ViewportId::ROOT, at, Vec2::new(0.0, -by), MouseWheelUnit::Point, Mods::default());
    }
    Ok(depth + 1 < regions.len())
}

/// Where the wheel turns over the part `seen` of a region: its centre, or else the middle of the room beside or above
/// or below the region inside it, `inner`, which would take the turn there itself.
fn wheel_at(seen: Rect, inner: Option<Rect>) -> Pos2 {
    let Some(inner) = inner else { return seen.center() };
    let (x, y) = (seen.center().x, seen.center().y);
    [
        Pos2::new(x, y),
        Pos2::new((seen.left() + inner.left()) / 2.0, y),
        Pos2::new((inner.right() + seen.right()) / 2.0, y),
        Pos2::new(x, (seen.top() + inner.top()) / 2.0),
        Pos2::new(x, (inner.bottom() + seen.bottom()) / 2.0),
    ]
    .into_iter()
    .find(|at| seen.contains(*at) && !inner.contains(*at))
    .unwrap_or_else(|| seen.center())
}

/// The section named `wanted` is in view: its top is inside the window and inside every region that scrolls it.
fn scrolled(tree: &AccessTree, wanted: &str) -> Result<(), String> {
    let (key, rect) = named(tree, wanted).ok_or_else(|| not_found(tree, wanted))?;
    let top = rect.top();
    let regions: Vec<Rect> = scrollers(tree, key).into_iter().filter_map(|key| tree.bounds_of(key)).collect();
    let shown = window(tree).is_some_and(|window| window.y_range().contains(top))
        && regions.iter().all(|region| region.y_range().contains(top));
    if shown {
        Ok(())
    } else {
        Err(trf("RETIRECRAFT_SCROLL_TO is {name}, but it could not be scrolled into view.", &[("name", wanted)]))
    }
}
