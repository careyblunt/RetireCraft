//! The screens of the left rail (docs/07 §11.1, §11.2): nine destinations in three groups, each with its views,
//! Preferences at the rail's foot, and Start, which is shown when no household is open.

use crate::i18n::tr;
use craft::behavior::IconId;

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
    /// Net worth by kind of wealth, from the recorded history to the plan's end (#537).
    NetWorth,
    /// The Events hub: a table of the events, then its task tiles.
    Events,
    /// Accounts and their balances.
    Accounts,
    /// Home and debts.
    HomeAndDebts,
    /// People and income streams, with a timeline that shows entitlement income too.
    Income,
    /// Scenarios and their comparison.
    Scenarios,
    /// The drawdown policy and conversions.
    Withdrawals,
    /// The expenses: a chart of yearly spending and the expense task's tile (#508).
    Expenses,
    /// The spending rule, the sustainable spending search, and the cuts and sustainable spending they give.
    SpendingRule,
    /// The figures in use.
    Figures,
    /// The app's settings.
    Settings,
}

/// One destination of the left rail: a pair of views (or one). A pair is named for what its views share, so the rail's
/// entry and the tab of its first view have names of their own (rule 21); a single view's destination takes its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Destination {
    /// Income.
    Income,
    /// Accounts and Home and debts.
    Accounts,
    /// Expenses and the Spending rule.
    Spending,
    /// The Events hub: a table of the events, then its task tiles.
    Events,
    /// The timeline.
    Timeline,
    /// Net worth by kind of wealth, from the recorded history to the plan's end (#537).
    NetWorth,
    /// Cash flow and the Tax year inspector.
    CashFlow,
    /// Scenarios and Withdrawals.
    Scenarios,
    /// Overview and Uncertainty.
    Overview,
    /// Settings and Figures: Preferences, at the rail's foot, apart from the groups.
    Preferences,
}

/// A group of the rail's destinations under its heading, in the order a plan is built (§11.1): the data a good result
/// needs, then the screens that confirm the situation, then the plan and its results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// The household's people, money and events.
    YourDetails,
    /// The screens that confirm the situation year by year.
    Check,
    /// The plans and their results.
    YourPlan,
}

impl Group {
    /// The rail's groups, top to bottom.
    pub const ALL: [Group; 3] = [Group::YourDetails, Group::Check, Group::YourPlan];

    /// The group's heading on the rail.
    pub fn title(self) -> &'static str {
        match self {
            Group::YourDetails => tr("Your details"),
            Group::Check => tr("Check"),
            Group::YourPlan => tr("Your plan"),
        }
    }

    /// The group's destinations, in the rail's order.
    pub fn destinations(self) -> &'static [Destination] {
        match self {
            Group::YourDetails => {
                &[Destination::Income, Destination::Accounts, Destination::Spending, Destination::Events]
            }
            Group::Check => &[Destination::Timeline, Destination::NetWorth, Destination::CashFlow],
            Group::YourPlan => &[Destination::Scenarios, Destination::Overview],
        }
    }
}

impl Destination {
    /// The rail's destinations, in its order (§11.1): the groups' top to bottom, then Preferences at the foot.
    pub const ALL: [Destination; 10] = [
        Destination::Income,
        Destination::Accounts,
        Destination::Spending,
        Destination::Events,
        Destination::Timeline,
        Destination::NetWorth,
        Destination::CashFlow,
        Destination::Scenarios,
        Destination::Overview,
        Destination::Preferences,
    ];

    /// The views of the destination, the one the rail opens first.
    pub fn views(self) -> &'static [View] {
        match self {
            Destination::Income => &[View::Income],
            Destination::Accounts => &[View::Accounts, View::HomeAndDebts],
            Destination::Spending => &[View::Expenses, View::SpendingRule],
            Destination::Events => &[View::Events],
            Destination::Timeline => &[View::Timeline],
            Destination::NetWorth => &[View::NetWorth],
            Destination::CashFlow => &[View::CashFlow, View::TaxYear],
            Destination::Scenarios => &[View::Scenarios, View::Withdrawals],
            Destination::Overview => &[View::Overview, View::Uncertainty],
            Destination::Preferences => &[View::Settings, View::Figures],
        }
    }

    /// The view the rail opens.
    pub fn first(self) -> View {
        self.views().first().copied().unwrap_or(View::Start)
    }

    /// The group the destination is listed under; none for Preferences, which stands at the rail's foot.
    pub fn group(self) -> Option<Group> {
        Group::ALL.into_iter().find(|group| group.destinations().contains(&self))
    }

    /// The name the rail shows. A destination of two views is named apart from both, since each view has a tab of its
    /// own under the top bar; one with a single view has no tabs, and takes the view's title.
    pub fn title(self) -> &'static str {
        match self {
            Destination::Overview => tr("Results"),
            Destination::CashFlow => tr("Cash and tax"),
            Destination::Accounts => tr("Assets and debts"),
            Destination::Scenarios => tr("Plans"),
            Destination::Preferences => tr("Preferences"),
            Destination::Spending => tr("Spending"),
            Destination::Income | Destination::Events | Destination::Timeline | Destination::NetWorth => {
                self.first().title()
            }
        }
    }

    /// The icon before the rail's name, from craft-ui's icon set.
    pub fn icon(self) -> IconId {
        IconId::new(match self {
            Destination::Income => "layers",
            Destination::Accounts => "folder",
            Destination::Spending => "droplet",
            Destination::Events => "flag",
            Destination::Timeline => "calendar",
            Destination::NetWorth => "chart_line",
            Destination::CashFlow => "list",
            Destination::Scenarios => "compass",
            Destination::Overview => "gauge",
            Destination::Preferences => "adjustments",
        })
    }

    /// Whether the destination shows a tab for each of its views: only when it has more than one.
    pub fn tabbed(self) -> bool {
        self.views().len() > 1
    }
}

/// The icon of the rail's Households entry, which opens Start.
pub const HOUSEHOLDS_ICON: IconId = IconId::new("home");

impl View {
    /// Every view, Start first.
    pub const ALL: &'static [View] = &[
        View::Start,
        View::Overview,
        View::Uncertainty,
        View::CashFlow,
        View::TaxYear,
        View::Timeline,
        View::NetWorth,
        View::Events,
        View::Accounts,
        View::HomeAndDebts,
        View::Income,
        View::Scenarios,
        View::Withdrawals,
        View::Expenses,
        View::SpendingRule,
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
            View::NetWorth => "networth",
            View::Events => "events",
            View::Accounts => "accounts",
            View::HomeAndDebts => "homedebts",
            View::Income => "income",
            View::Scenarios => "scenarios",
            View::Withdrawals => "withdrawals",
            View::Expenses => "expenses",
            View::SpendingRule => "spendingrule",
            View::Figures => "figures",
            View::Settings => "settings",
        }
    }

    /// The view a key names, in any case.
    pub fn from_key(key: &str) -> Option<View> {
        View::ALL.iter().copied().find(|view| view.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The view's title: the content's heading, the content's name, the view's tab, and the rail's entry of a destination
    /// of one view.
    pub fn title(self) -> &'static str {
        match self {
            View::Start => tr("Start"),
            View::Overview => tr("Overview"),
            View::Uncertainty => tr("Uncertainty"),
            View::CashFlow => tr("Cash flow"),
            View::TaxYear => tr("Tax year"),
            View::Timeline => tr("Timeline"),
            View::NetWorth => tr("Net worth"),
            View::Events => tr("Events"),
            View::Accounts => tr("Accounts"),
            View::HomeAndDebts => tr("Home and debts"),
            View::Income => tr("Income"),
            View::Scenarios => tr("Compare plans"),
            View::Withdrawals => tr("Withdrawals"),
            View::Expenses => tr("Expenses"),
            View::SpendingRule => tr("Spending rule"),
            View::Figures => tr("Figures"),
            View::Settings => tr("Settings"),
        }
    }

    /// The screen's heading, which also names the content region: the view's title, except that Settings and Figures are
    /// tabs of one screen, Preferences, named as the rail names it (#563).
    pub fn heading(self) -> &'static str {
        match self.destination() {
            Some(Destination::Preferences) => Destination::Preferences.title(),
            _ => self.title(),
        }
    }

    /// The destination of the rail that holds the view; none for Start.
    pub fn destination(self) -> Option<Destination> {
        Destination::ALL.into_iter().find(|destination| destination.views().contains(&self))
    }
}
