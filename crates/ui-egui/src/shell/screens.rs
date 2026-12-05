//! The screens of the left rail (docs/07 §11.1, §11.2): eight destinations, each with its views, and Start, which is
//! shown when no household is open.

use crate::i18n::tr;

/// One view of the app: Start, or one of the views a destination of the rail holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    /// The household list, the sample households and create.
    #[default]
    Start,
    /// Overview: the success gauge, the net-worth fan, key dates, top warnings and the assumptions used.
    Overview,
    /// Uncertainty: Monte Carlo, back-tests and stress tests.
    Uncertainty,
    /// Cash flow by tax year.
    CashFlow,
    /// The Tax year inspector, opened from Cash flow.
    TaxYear,
    /// The timeline of dated entries.
    Timeline,
    /// The event editor.
    Events,
    /// Accounts and their balances.
    Accounts,
    /// Home and debts.
    HomeAndDebts,
    /// People, entitlements and income streams.
    Income,
    /// Scenarios and their comparison.
    Scenarios,
    /// The drawdown policy and conversions.
    Withdrawals,
    /// Expenses and the spending rule.
    Spending,
    /// The figures in use.
    Figures,
    /// The app's settings.
    Settings,
}

/// One destination of the left rail: a pair of views (or one). A pair is named for what its views share, so the rail's
/// entry and the tab of its first view have names of their own (rule 21); a single view's destination takes its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Destination {
    /// Overview and Uncertainty.
    Overview,
    /// Cash flow and the Tax year inspector.
    CashFlow,
    /// Timeline and the event editor.
    Timeline,
    /// Accounts and Home and debts.
    Accounts,
    /// Income.
    Income,
    /// Scenarios and Withdrawals.
    Scenarios,
    /// Spending.
    Spending,
    /// Figures and Settings.
    Figures,
}

impl Destination {
    /// The rail's destinations, in its order (§11.1).
    pub const ALL: [Destination; 8] = [
        Destination::Overview,
        Destination::CashFlow,
        Destination::Timeline,
        Destination::Accounts,
        Destination::Income,
        Destination::Scenarios,
        Destination::Spending,
        Destination::Figures,
    ];

    /// The views of the destination, the one the rail opens first.
    pub fn views(self) -> &'static [View] {
        match self {
            Destination::Overview => &[View::Overview, View::Uncertainty],
            Destination::CashFlow => &[View::CashFlow, View::TaxYear],
            Destination::Timeline => &[View::Timeline, View::Events],
            Destination::Accounts => &[View::Accounts, View::HomeAndDebts],
            Destination::Income => &[View::Income],
            Destination::Scenarios => &[View::Scenarios, View::Withdrawals],
            Destination::Spending => &[View::Spending],
            Destination::Figures => &[View::Figures, View::Settings],
        }
    }

    /// The view the rail opens.
    pub fn first(self) -> View {
        self.views().first().copied().unwrap_or(View::Start)
    }

    /// The name the rail shows. A destination of two views is named apart from both, since each view has a tab of its
    /// own under the top bar; one with a single view has no tabs, and takes the view's title.
    pub fn title(self) -> &'static str {
        match self {
            Destination::Overview => tr("Results"),
            Destination::CashFlow => tr("Cash and tax"),
            Destination::Timeline => tr("Dates"),
            Destination::Accounts => tr("Assets and debts"),
            Destination::Scenarios => tr("Plans"),
            Destination::Figures => tr("Setup"),
            Destination::Income | Destination::Spending => self.first().title(),
        }
    }

    /// Whether the destination shows a tab for each of its views: only when it has more than one.
    pub fn tabbed(self) -> bool {
        self.views().len() > 1
    }
}

impl View {
    /// Every view, Start first.
    pub const ALL: &'static [View] = &[
        View::Start,
        View::Overview,
        View::Uncertainty,
        View::CashFlow,
        View::TaxYear,
        View::Timeline,
        View::Events,
        View::Accounts,
        View::HomeAndDebts,
        View::Income,
        View::Scenarios,
        View::Withdrawals,
        View::Spending,
        View::Figures,
        View::Settings,
    ];

    /// The name `RETIRECRAFT_START_VIEW` takes (docs/07 §11.6).
    pub fn key(self) -> &'static str {
        match self {
            View::Start => "start",
            View::Overview => "overview",
            View::Uncertainty => "uncertainty",
            View::CashFlow => "cashflow",
            View::TaxYear => "taxyear",
            View::Timeline => "timeline",
            View::Events => "events",
            View::Accounts => "accounts",
            View::HomeAndDebts => "homedebts",
            View::Income => "income",
            View::Scenarios => "scenarios",
            View::Withdrawals => "withdrawals",
            View::Spending => "spending",
            View::Figures => "figures",
            View::Settings => "settings",
        }
    }

    /// The view a key names, in any case.
    pub fn from_key(key: &str) -> Option<View> {
        View::ALL.iter().copied().find(|view| view.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The view's title: the top bar's heading and the view's tab, and the rail's entry of a destination of one view.
    pub fn title(self) -> &'static str {
        match self {
            View::Start => tr("Start"),
            View::Overview => tr("Overview"),
            View::Uncertainty => tr("Uncertainty"),
            View::CashFlow => tr("Cash flow"),
            View::TaxYear => tr("Tax year"),
            View::Timeline => tr("Timeline"),
            View::Events => tr("Events"),
            View::Accounts => tr("Accounts"),
            View::HomeAndDebts => tr("Home and debts"),
            View::Income => tr("Income"),
            View::Scenarios => tr("Scenarios"),
            View::Withdrawals => tr("Withdrawals"),
            View::Spending => tr("Spending"),
            View::Figures => tr("Figures"),
            View::Settings => tr("Settings"),
        }
    }

    /// What the view is for, under its title in the top bar.
    pub fn subtitle(self) -> &'static str {
        match self {
            View::Start => tr("Open a household, or try a sample"),
            View::Overview => tr("The open scenario's projection"),
            View::Uncertainty => tr("Simulated paths, back-tests and stress tests"),
            View::CashFlow => tr("Income against spending, tax and withdrawals, by tax year"),
            View::TaxYear => tr("One tax year's income and tax, line by line"),
            View::Timeline => tr("Everything dated, from today to the end of the plan"),
            View::Events => tr("Dates, anchors and effects of one event"),
            View::Accounts => tr("Balances by role and owner over time"),
            View::HomeAndDebts => tr("Property values and debt schedules"),
            View::Income => tr("People, entitlements and income streams"),
            View::Scenarios => tr("The household's scenarios, side by side"),
            View::Withdrawals => tr("Which accounts are drawn each year"),
            View::Spending => tr("Expenses and the spending rule"),
            View::Figures => tr("The figures in use, with their sources"),
            View::Settings => tr("Language, region, currency, theme, updates and agents"),
        }
    }

    /// The destination of the rail that holds the view; none for Start.
    pub fn destination(self) -> Option<Destination> {
        Destination::ALL.into_iter().find(|destination| destination.views().contains(&self))
    }

    /// Whether the view is built: Start; Overview; Uncertainty; Cash flow; the Tax year inspector; Timeline; Events;
    /// Accounts; Home and debts; Income; Scenarios; Withdrawals; Spending; and Settings. Every other view says that it is
    /// not built yet (AGENTS.md rule 15).
    pub fn built(self) -> bool {
        matches!(
            self,
            View::Start
                | View::Overview
                | View::Uncertainty
                | View::CashFlow
                | View::TaxYear
                | View::Timeline
                | View::Events
                | View::Accounts
                | View::HomeAndDebts
                | View::Income
                | View::Scenarios
                | View::Withdrawals
                | View::Spending
                | View::Settings
        )
    }
}
