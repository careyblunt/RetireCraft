//! The command line as clap derive types (RFC-0018 §2.1). The help text is these doc comments.
//!
//! Every subcommand but `project`, `tools` and `mcp` names one operation of the registry and only builds its arguments
//! ([`crate::request`]); it runs through the same path as `call`, so its result and its errors are `call`'s.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::builder::TypedValueParser;
use clap::{ArgAction, CommandFactory, Parser, Subcommand};

/// RetireCraft's command line and MCP server.
///
/// Every operation of the registry can be run: `call <op>` runs any of them with JSON arguments, `tools` lists them,
/// and most have a subcommand of their own, grouped as in the design (`scenario clone`, `figures check`). A change is
/// saved to the household's file when the command ends. A destructive operation shows what it would change, with a
/// token, until it is given `--confirm` or that `--token`. `mcp` serves every operation as an MCP tool. Results are
/// projections of your own assumptions, not advice.
#[derive(Debug, Parser)]
#[command(name = "retirecraft-cli", version, propagate_version = true, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Project one scenario of a household: a table of each tax year, or JSON with `--json`.
    ///
    /// The table sums net worth's accounts, property and debts, each kind in its own column; `--json` gives each one.
    /// Debts are written as positive balances and taken away: Net worth = Accounts + Property - Debts. Each amount is
    /// rounded to whole units on its own, so a row can differ from that by a unit or two.
    ///
    /// Monte Carlo runs 1,000 simulated paths from a fixed seed unless asked otherwise; the table is the deterministic path.
    /// Results are projections of your own assumptions, not advice.
    Project(ProjectArgs),
    /// Explain one tax year of a scenario: income and spending by stream, tax lines, withdrawals, net worth by account,
    /// property and debt, and warnings.
    ///
    /// Results are projections of your own assumptions, not advice.
    ExplainYear {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The year the tax year starts in.
        #[arg(long, value_name = "YEAR")]
        tax_year: i32,
        #[command(flatten)]
        basis: Basis,
    },
    /// Run Monte Carlo on one scenario: the share of paths that last, and net-worth percentiles.
    ///
    /// Results are projections of your own assumptions, not advice.
    MonteCarlo {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        #[command(flatten)]
        basis: Basis,
        #[command(flatten)]
        run: Paths,
    },
    /// Run a scenario from each start year of a returns history (see `import history`).
    ///
    /// Results are projections of your own assumptions, not advice.
    Backtest {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The history as `import history` gives it: JSON, or `@file`.
        #[arg(long, value_name = "JSON", value_parser = json_parser())]
        history: JsonArg,
        /// Each risk tier's share in stocks: JSON, or `@file`.
        #[arg(long, value_name = "JSON", value_parser = json_parser())]
        stock_share: JsonArg,
    },
    /// Put several scenarios side by side. It reports differences and does not say which is better.
    ///
    /// Results are projections of your own assumptions, not advice.
    Compare {
        #[command(flatten)]
        at: Hh,
        /// The scenarios' ids, at least two, comma-separated.
        #[arg(long, value_name = "IDS", value_delimiter = ',', required = true)]
        scenarios: Vec<String>,
        #[command(flatten)]
        basis: Basis,
        /// `monte_carlo` (the default) or `deterministic`.
        #[arg(long, value_name = "METHOD")]
        method: Option<String>,
        #[command(flatten)]
        run: Paths,
    },
    /// Find the yearly spending at which a chosen share of simulated paths last.
    ///
    /// The share and band are settings, not recommendations. Results are projections of your own assumptions, not advice.
    SustainableSpending {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The share of paths that must last, above 0 and at most 1. Without it, 0.80.
        #[arg(long, value_name = "SHARE")]
        rate: Option<f64>,
        /// Other shares to show beside it, comma-separated. Without it, 0.70 and 0.95.
        #[arg(long, value_name = "SHARES", value_delimiter = ',')]
        band: Option<Vec<f64>>,
        /// `all` or `discretionary_only`.
        #[arg(long, value_name = "SCOPE")]
        scope: Option<String>,
        #[command(flatten)]
        run: Paths,
    },
    /// The people of a household.
    Person {
        #[command(subcommand)]
        command: PersonCommand,
    },
    /// The dependants of a household.
    Dependant {
        #[command(subcommand)]
        command: DependantCommand,
    },
    /// Accounts and their recorded balances.
    Account {
        #[command(subcommand)]
        command: AccountCommand,
    },
    /// Entitlements: rights to future income, such as a state pension.
    Entitlement {
        #[command(subcommand)]
        command: EntitlementCommand,
    },
    /// Debts and their recorded balances.
    Debt {
        #[command(subcommand)]
        command: DebtCommand,
    },
    /// Property and its recorded values.
    Property {
        #[command(subcommand)]
        command: PropertyCommand,
    },
    /// Events: shared by every scenario or in one, with each scenario's overrides.
    Event {
        #[command(subcommand)]
        command: EventCommand,
    },
    /// Scenarios, and what is decided in each: policies, streams, assumptions and the rest.
    Scenario {
        #[command(subcommand)]
        command: ScenarioCommand,
    },
    /// A pack's figures for each tax year, and the user's changes to them.
    Figures {
        #[command(subcommand)]
        command: FiguresCommand,
    },
    /// Read a file into a form the operations take.
    Import {
        #[command(subcommand)]
        command: ImportCommand,
    },
    /// Export a projection or a household. Not available yet: each answers `not_yet`.
    Export {
        #[command(subcommand)]
        command: ExportCommand,
    },
    /// This build's version and engine version, and each pack with the tax years it has figures for.
    About {
        #[command(flatten)]
        at: Data,
    },
    /// Describe a pack for creating a household: its regions, currency, fields, and cited default assumptions.
    ///
    /// With `--birth-years`, also the pack's life expectancy default for a person born in each year, where it has one.
    /// The defaults are the cited sources' figures, starting values to change, not advice.
    DescribePack {
        /// The pack's id, as `about` lists it.
        #[arg(value_name = "PACK")]
        pack: String,
        /// Birth years, comma-separated.
        #[arg(long, value_name = "YEARS", value_delimiter = ',')]
        birth_years: Vec<i32>,
        #[command(flatten)]
        at: Data,
    },
    /// Check for a newer version. Not available yet: it answers `not_yet`.
    Updates {
        #[command(flatten)]
        at: Data,
    },
    /// Run any operation by name, with JSON arguments, for scripts.
    ///
    /// The result is printed as JSON. An unknown operation or arguments that do not fit its schema are an
    /// `error: <code>: …` on stderr, and the same code as the subcommands give. Destructive operations preview unless
    /// given `--confirm` or `--token`. `tools` lists the operations.
    Call(CallArgs),
    /// List the operations, each with its description; with `--json`, with its argument schema too.
    Tools(ToolsArgs),
    /// Serve MCP (JSON-RPC over stdio), confined to the given folders (RFC-0015).
    ///
    /// The server refuses to start unless at least one read root and one write root are given. A relative path is taken from the first write root.
    /// It starts no other program. Every operation is a tool. The server keeps one session while it runs, so `undo` and
    /// `redo` work across calls, and nothing is written to the data folder until the `save` tool is called.
    Mcp(McpArgs),
}

/// A household to work on, and where its file is.
#[derive(Debug, clap::Args)]
pub struct Hh {
    /// The household's id: its file name in the data folder, without `.yaml`.
    #[arg(long, value_name = "ID", env = "RETIRECRAFT_HOUSEHOLD")]
    pub household: String,
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
    /// Accepted for scripts; the result is always JSON.
    #[arg(long)]
    pub json: bool,
}

/// The data folder only.
#[derive(Debug, clap::Args)]
pub struct Data {
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
    /// Accepted for scripts; the result is always JSON.
    #[arg(long)]
    pub json: bool,
}

/// A pack, given by id or as the pack of a household. `RETIRECRAFT_HOUSEHOLD` does not stand in for `--household` here.
#[derive(Debug, clap::Args)]
pub struct Pk {
    /// The pack's id. Give this or `--household`.
    #[arg(long, value_name = "ID", conflicts_with = "household")]
    pub pack: Option<String>,
    /// A household's id: its pack.
    #[arg(long, value_name = "ID")]
    pub household: Option<String>,
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
    /// Accepted for scripts; the result is always JSON.
    #[arg(long)]
    pub json: bool,
}

/// Today's money or the money of each year.
#[derive(Debug, clap::Args)]
pub struct Basis {
    /// Amounts in today's money. Without `--real` or `--nominal`, the scenario's own setting.
    #[arg(long, conflicts_with = "nominal")]
    pub real: bool,
    /// Amounts in the money of each year.
    #[arg(long)]
    pub nominal: bool,
}

/// How many simulated paths, and from which seed.
#[derive(Debug, clap::Args)]
pub struct Paths {
    /// The number of Monte Carlo paths, from 1 to 10,000. Without it, 1,000.
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    pub paths: Option<i64>,
    /// The Monte Carlo seed, from 0 to 2^53 - 1. Without it, 0: the same input and seed always give the same result.
    #[arg(long, value_name = "N", allow_negative_numbers = true)]
    pub seed: Option<i64>,
}

/// Applying a destructive operation, which otherwise only previews.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct Apply {
    /// Apply the change. Ask the user first: without this, the command shows what it would change and changes nothing.
    #[arg(long, conflicts_with = "token")]
    pub confirm: bool,
    /// Apply the change that a preview showed, if neither it nor the household's file has changed since.
    #[arg(long, value_name = "TOKEN")]
    pub token: Option<String>,
}

/// JSON given on the command line, or `@file` to read it from a file. Read when the command runs.
#[derive(Debug, Clone)]
pub struct JsonArg(pub OsString);

fn json_parser() -> impl TypedValueParser<Value = JsonArg> {
    clap::builder::OsStringValueParser::new().map(JsonArg)
}

#[derive(Debug, Subcommand)]
pub enum PersonCommand {
    /// Add a person (one or two planners). Pass `--policy` when the household has scenarios.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The person as stored: JSON, or `@file`.
        #[arg(value_name = "PERSON", value_parser = json_parser())]
        person: JsonArg,
        /// The person's policy in each scenario (`retirement`, `life_expectancy_age`): JSON, or `@file`.
        #[arg(long, value_name = "JSON", value_parser = json_parser())]
        policy: Option<JsonArg>,
    },
    /// Replace the person with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The person as stored: JSON, or `@file`.
        #[arg(value_name = "PERSON", value_parser = json_parser())]
        person: JsonArg,
    },
    /// Remove a person and what refers to them. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The person's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
}

#[derive(Debug, Subcommand)]
pub enum DependantCommand {
    /// Add a dependant: someone the household supports who is not a planner.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The dependant as stored: JSON, or `@file`.
        #[arg(value_name = "DEPENDANT", value_parser = json_parser())]
        dependant: JsonArg,
    },
    /// Replace the dependant with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The dependant as stored: JSON, or `@file`.
        #[arg(value_name = "DEPENDANT", value_parser = json_parser())]
        dependant: JsonArg,
    },
    /// Remove a dependant and what refers to them. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The dependant's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
}

#[derive(Debug, Subcommand)]
pub enum AccountCommand {
    /// Add an account, owned by one person, of one of the pack's kinds.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The account as stored: JSON, or `@file`.
        #[arg(value_name = "ACCOUNT", value_parser = json_parser())]
        account: JsonArg,
    },
    /// Replace the account with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The account as stored: JSON, or `@file`.
        #[arg(value_name = "ACCOUNT", value_parser = json_parser())]
        account: JsonArg,
    },
    /// Remove an account and what refers to it. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The account's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// List the account and entitlement kinds the household's pack offers, and the fields of a property's and a person's
    /// pack facts.
    Kinds {
        #[command(flatten)]
        at: Hh,
    },
    /// Record one balance on an account for a month; one already recorded for that month is replaced.
    RecordBalance {
        #[command(flatten)]
        at: Hh,
        /// The account's id.
        #[arg(long, value_name = "ID")]
        account: String,
        /// The month the balance describes, as `YYYY-MM`.
        #[arg(long, value_name = "YYYY-MM", value_parser = month)]
        as_of: Month,
        /// The balance.
        #[arg(long, value_name = "AMOUNT", allow_negative_numbers = true)]
        balance: f64,
        /// What was paid for what the account holds.
        #[arg(long, value_name = "AMOUNT")]
        cost_basis: Option<f64>,
    },
    /// List the recorded balances of one account, or of every account, oldest first.
    Balances {
        #[command(flatten)]
        at: Hh,
        /// The account's id. Without it, every account.
        #[arg(long, value_name = "ID")]
        account: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum EntitlementCommand {
    /// Add an entitlement (a right to future income), owned by one person, of one of the pack's kinds. Pass `--policy` for the scenarios' decisions.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The entitlement as stored: JSON, or `@file`.
        #[arg(value_name = "ENTITLEMENT", value_parser = json_parser())]
        entitlement: JsonArg,
        /// The entitlement's policy in each scenario (`pack`: the kind's decision fields): JSON, or `@file`.
        #[arg(long, value_name = "JSON", value_parser = json_parser())]
        policy: Option<JsonArg>,
    },
    /// Replace the entitlement with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The entitlement as stored: JSON, or `@file`.
        #[arg(value_name = "ENTITLEMENT", value_parser = json_parser())]
        entitlement: JsonArg,
    },
    /// Remove an entitlement and its scenario policies. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The entitlement's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
}

#[derive(Debug, Subcommand)]
pub enum DebtCommand {
    /// Add a debt: a mortgage, a loan or another debt.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The debt as stored: JSON, or `@file`.
        #[arg(value_name = "LIABILITY", value_parser = json_parser())]
        liability: JsonArg,
    },
    /// Replace the debt with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The debt as stored: JSON, or `@file`.
        #[arg(value_name = "LIABILITY", value_parser = json_parser())]
        liability: JsonArg,
    },
    /// Remove a debt and what refers to it. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The debt's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// Record what is owed on a debt for a month; one already recorded for that month is replaced.
    RecordBalance {
        #[command(flatten)]
        at: Hh,
        /// The debt's id.
        #[arg(long, value_name = "ID")]
        liability: String,
        /// The month, as `YYYY-MM`.
        #[arg(long, value_name = "YYYY-MM", value_parser = month)]
        as_of: Month,
        /// What is owed.
        #[arg(long, value_name = "AMOUNT", allow_negative_numbers = true)]
        balance: f64,
    },
    /// A debt's month-by-month interest, payment and balance, and the month it is cleared.
    Schedule {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The debt's id.
        #[arg(long, value_name = "ID")]
        liability: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum PropertyCommand {
    /// Add a property: a home or other property.
    Add {
        #[command(flatten)]
        at: Hh,
        /// The property as stored: JSON, or `@file`.
        #[arg(value_name = "PROPERTY", value_parser = json_parser())]
        property: JsonArg,
    },
    /// Replace the property with the same id.
    Update {
        #[command(flatten)]
        at: Hh,
        /// The property as stored: JSON, or `@file`.
        #[arg(value_name = "PROPERTY", value_parser = json_parser())]
        property: JsonArg,
    },
    /// Remove a property and what refers to it. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// The property's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// Record a property's value for a month; one already recorded for that month is replaced.
    RecordValue {
        #[command(flatten)]
        at: Hh,
        /// The property's id.
        #[arg(long, value_name = "ID")]
        property: String,
        /// The month, as `YYYY-MM`.
        #[arg(long, value_name = "YYYY-MM", value_parser = month)]
        as_of: Month,
        /// The value.
        #[arg(long, value_name = "AMOUNT", allow_negative_numbers = true)]
        value: f64,
    },
}

/// Where an event lives.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Scope {
    /// Shared by every scenario.
    Household,
    /// In one scenario.
    Scenario,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Household => "household",
            Scope::Scenario => "scenario",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum EventCommand {
    /// List the household's shared events and, given `--scenario`, that scenario's own, with its overrides applied.
    List {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: Option<String>,
    },
    /// Add an event, shared by every scenario or in one.
    Add {
        #[command(flatten)]
        at: Hh,
        /// Whether the event is shared or in one scenario.
        #[arg(long, value_enum)]
        scope: Scope,
        /// The scenario's id, for `--scope scenario`.
        #[arg(long, value_name = "ID")]
        scenario: Option<String>,
        /// The event as stored: JSON, or `@file`.
        #[arg(value_name = "EVENT", value_parser = json_parser())]
        event: JsonArg,
    },
    /// Replace the event with the same id in the given scope.
    Update {
        #[command(flatten)]
        at: Hh,
        /// Whether the event is shared or in one scenario.
        #[arg(long, value_enum)]
        scope: Scope,
        /// The scenario's id, for `--scope scenario`.
        #[arg(long, value_name = "ID")]
        scenario: Option<String>,
        /// The event as stored: JSON, or `@file`.
        #[arg(value_name = "EVENT", value_parser = json_parser())]
        event: JsonArg,
    },
    /// Remove an event and what is anchored to it. Without `--confirm`, only shows what would change.
    Remove {
        #[command(flatten)]
        at: Hh,
        /// Whether the event is shared or in one scenario.
        #[arg(long, value_enum)]
        scope: Scope,
        /// The scenario's id, for `--scope scenario`.
        #[arg(long, value_name = "ID")]
        scenario: Option<String>,
        /// The event's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// Set one scenario's override of a shared event: switch it off, move it, or scale its amounts.
    SetOverride {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The shared event's id.
        #[arg(long, value_name = "ID")]
        event: String,
        /// The override (`enabled`, `start`, `end`, `scale`): JSON, or `@file`.
        #[arg(value_name = "OVERRIDE", value_parser = json_parser())]
        r#override: JsonArg,
    },
    /// Clear one scenario's override of a shared event.
    ClearOverride {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The shared event's id.
        #[arg(long, value_name = "ID")]
        event: String,
    },
    /// Copy a shared event into one scenario, with its override applied, and switch the shared one off there.
    Detach {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The shared event's id.
        #[arg(long, value_name = "ID")]
        event: String,
    },
    /// List the dated ages the household's pack sets for each person, such as the age a state pension can start.
    Milestones {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
    },
    /// List every dated entry of a scenario, and each event's span, resolved to months.
    Timeline {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
    },
}

/// Whose policy `scenario set-policy` replaces.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum PolicyKind {
    Person,
    Account,
    Entitlement,
}

impl PolicyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PolicyKind::Person => "person",
            PolicyKind::Account => "account",
            PolicyKind::Entitlement => "entitlement",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum ScenarioCommand {
    /// List a household's scenarios.
    List {
        #[command(flatten)]
        at: Hh,
    },
    /// Add a scenario, given whole, with a policy for every person, account and entitlement.
    Create {
        #[command(flatten)]
        at: Hh,
        /// The scenario as stored: JSON, or `@file`.
        #[arg(value_name = "SCENARIO", value_parser = json_parser())]
        scenario: JsonArg,
    },
    /// Copy a scenario under a new id and name.
    Clone {
        #[command(flatten)]
        at: Hh,
        /// The id of the scenario to copy.
        from: String,
        /// The new scenario's id.
        id: String,
        /// The new scenario's name.
        name: String,
    },
    /// Rename a scenario.
    Rename {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        id: String,
        /// The new name.
        name: String,
    },
    /// Delete a scenario with everything decided in it. Without `--confirm`, only shows what would change.
    Delete {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// Replace one scenario's policy for a person, an account or an entitlement.
    SetPolicy {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// Whose policy it is.
        #[arg(long, value_enum)]
        kind: PolicyKind,
        /// The person's, account's or entitlement's id.
        #[arg(long, value_name = "ID")]
        id: String,
        /// The whole policy as stored: JSON, or `@file`.
        #[arg(value_name = "POLICY", value_parser = json_parser())]
        policy: JsonArg,
    },
    /// Add an income or spending stream to a scenario.
    AddStream {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The stream as stored: JSON, or `@file`.
        #[arg(value_name = "STREAM", value_parser = json_parser())]
        stream: JsonArg,
    },
    /// Replace the stream with the same id in a scenario.
    UpdateStream {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The stream as stored: JSON, or `@file`.
        #[arg(value_name = "STREAM", value_parser = json_parser())]
        stream: JsonArg,
    },
    /// Remove a stream and what refers to it. Without `--confirm`, only shows what would change.
    RemoveStream {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The stream's id.
        id: String,
        #[command(flatten)]
        apply: Apply,
    },
    /// Replace a scenario's assumptions (inflation, returns, volatility and the rest).
    ///
    /// Inflation, each tier's return and volatility, and the correlation may be `null`: not entered, so a run that
    /// needs one is refused. Their sources are worked out, not taken: a value that changes becomes the user's own
    /// (`Entered`), one set to `null` becomes `NotEntered`, and one left as it was keeps its source.
    SetAssumptions {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The assumptions as stored: JSON, or `@file`.
        #[arg(value_name = "ASSUMPTIONS", value_parser = json_parser())]
        assumptions: JsonArg,
    },
    /// Replace a scenario's drawdown policy.
    SetDrawdown {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The drawdown policy as stored: JSON, or `@file`.
        #[arg(value_name = "DRAWDOWN", value_parser = json_parser())]
        drawdown: JsonArg,
    },
    /// Replace a scenario's conversions.
    SetConversions {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The whole list: JSON, or `@file`.
        #[arg(value_name = "CONVERSIONS", value_parser = json_parser())]
        conversions: JsonArg,
    },
    /// Replace a scenario's spending rule.
    SetSpendingRule {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The spending rule as stored: JSON, or `@file`.
        #[arg(value_name = "RULE", value_parser = json_parser())]
        spending_rule: JsonArg,
    },
    /// Replace a scenario's stress tests.
    SetStress {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The whole list: JSON, or `@file`.
        #[arg(value_name = "STRESS", value_parser = json_parser())]
        stress: JsonArg,
    },
    /// Replace a scenario's annuity purchases.
    SetAnnuityPurchases {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The whole list: JSON, or `@file`.
        #[arg(value_name = "ANNUITIES", value_parser = json_parser())]
        annuities: JsonArg,
    },
    /// Replace a scenario's moves between regions.
    SetMoves {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The whole list: JSON, or `@file`.
        #[arg(value_name = "MOVES", value_parser = json_parser())]
        moves: JsonArg,
    },
    /// Replace a scenario's pack decisions; refused if the pack's schema rejects them.
    SetPack {
        #[command(flatten)]
        at: Hh,
        /// The scenario's id.
        #[arg(long, value_name = "ID")]
        scenario: String,
        /// The pack's fields for the scenario: JSON, or `@file`. A field that names a person (type `Person`) takes the id
        /// of one of the household's people.
        #[arg(value_name = "PACK", value_parser = json_parser())]
        pack: JsonArg,
    },
    /// List the bands and allowances a drawdown phase or a conversion can fill.
    ///
    /// Give `--pack` for the pack's defaults, or `--household` and `--scenario` for that scenario's own list.
    Targets {
        #[command(flatten)]
        of: Pk,
        /// The scenario's id, with `--household`.
        #[arg(long, value_name = "ID", requires = "household")]
        scenario: Option<String>,
        /// The year the tax year starts in, with `--pack`. Without it, the pack's latest.
        #[arg(long, value_name = "YEAR")]
        tax_year: Option<i32>,
    },
    /// List the conversions a pack allows, from one account kind to another.
    ///
    /// Give `--pack` for the pack's defaults, or `--household` and `--scenario` for that scenario's own list.
    ConversionPairs {
        #[command(flatten)]
        of: Pk,
        /// The scenario's id, with `--household`.
        #[arg(long, value_name = "ID", requires = "household")]
        scenario: Option<String>,
        /// The year the tax year starts in, with `--pack`. Without it, the pack's latest.
        #[arg(long, value_name = "YEAR")]
        tax_year: Option<i32>,
    },
}

#[derive(Debug, Subcommand)]
pub enum FiguresCommand {
    /// A pack's figures for each tax year: built-in, the user's changes, the ones a run uses, and their sources.
    Get {
        #[command(flatten)]
        of: Pk,
        /// One tax year. Without it, every year with built-in figures.
        #[arg(long, value_name = "YEAR")]
        tax_year: Option<i32>,
    },
    /// Set the user's change to figures of one tax year.
    Set {
        #[command(flatten)]
        of: Pk,
        /// The year the tax year starts in.
        #[arg(long, value_name = "YEAR")]
        tax_year: i32,
        /// An object of figure id to value, or null for the built-in one: JSON, or `@file`.
        #[arg(value_name = "FIGURES", value_parser = json_parser())]
        figures: JsonArg,
    },
    /// A pack's tax years with the revision of each built-in year, and which years the user has changed.
    List {
        #[command(flatten)]
        of: Pk,
    },
    /// For each tax year the user has changed, whether any changed figure was made against an older revision.
    ///
    /// Given a figures file, checks that file instead, and its problems are named by its file name. `--pack` may be
    /// left out when the file is named `<pack>-<year>.yaml`.
    Check {
        #[command(flatten)]
        of: Pk,
        /// A figures file to check in place of the user's changes.
        #[arg(value_name = "FILE", conflicts_with = "household")]
        file: Option<PathBuf>,
    },
    /// Go back to the built-in values for named figures of one tax year, or all of its changes.
    ///
    /// Without `--confirm`, only shows what would be cleared.
    Reset {
        #[command(flatten)]
        of: Pk,
        /// The year the tax year starts in.
        #[arg(long, value_name = "YEAR")]
        tax_year: i32,
        /// The figures to reset, comma-separated. Without it, all of the year's changes.
        #[arg(long, value_name = "IDS", value_delimiter = ',')]
        figures: Option<Vec<String>>,
        #[command(flatten)]
        apply: Apply,
    },
}

#[derive(Debug, Subcommand)]
pub enum ImportCommand {
    /// Read a returns history from a CSV file (year, stocks, bonds, inflation) and give it back checked. Nothing is saved.
    History {
        #[command(flatten)]
        at: Data,
        /// The CSV file. Give this or `--csv`.
        #[arg(long, value_name = "FILE", conflicts_with = "csv", required_unless_present = "csv")]
        path: Option<PathBuf>,
        /// The CSV text itself.
        #[arg(long, value_name = "TEXT")]
        csv: Option<String>,
        /// What to call the history.
        #[arg(long, value_name = "NAME")]
        source: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ExportCommand {
    /// The projection table as CSV. Not available yet.
    Csv {
        #[command(flatten)]
        at: Data,
    },
    /// The printable report. Not available yet.
    Report {
        #[command(flatten)]
        at: Data,
    },
    /// A copy of the household file. Not available yet.
    Household {
        #[command(flatten)]
        at: Data,
    },
}

/// A month, as the operations take it.
#[derive(Debug, Clone, Copy)]
pub struct Month {
    pub year: i32,
    pub month: u8,
}

fn month(text: &str) -> Result<Month, String> {
    let bad = || format!("`{text}` is not a month: write it as YYYY-MM, such as 2031-04");
    let (year, month) = text.split_once('-').ok_or_else(bad)?;
    let year: i32 = year.parse().map_err(|_| bad())?;
    let month: u8 = month.parse().map_err(|_| bad())?;
    if !(1..=12).contains(&month) {
        return Err(bad());
    }
    Ok(Month { year, month })
}

/// Which household and scenario to project, and how.
#[derive(Debug, clap::Args)]
pub struct ProjectArgs {
    /// The household's id: its file name in the data folder, without `.yaml`.
    #[arg(long, value_name = "ID", env = "RETIRECRAFT_HOUSEHOLD")]
    pub household: String,
    /// The scenario's id.
    #[arg(long, value_name = "ID")]
    pub scenario: String,
    /// Amounts in today's money. Without `--real` or `--nominal`, the scenario's own setting.
    #[arg(long, conflicts_with = "nominal")]
    pub real: bool,
    /// Amounts in the money of each year.
    #[arg(long)]
    pub nominal: bool,
    /// The number of Monte Carlo paths, from 1 to 10,000. Without it, 1,000.
    #[arg(long, value_name = "N", allow_negative_numbers = true, conflicts_with = "deterministic")]
    pub paths: Option<i64>,
    /// The Monte Carlo seed, from 0 to 2^53 - 1. Without it, 0: the same input and seed always give the same result.
    #[arg(long, value_name = "N", allow_negative_numbers = true, conflicts_with = "deterministic")]
    pub seed: Option<i64>,
    /// Run the one deterministic path only, without Monte Carlo.
    #[arg(long)]
    pub deterministic: bool,
    /// Print the result as JSON, and nothing else.
    #[arg(long)]
    pub json: bool,
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
}

/// An operation by name, with its arguments.
#[derive(Debug, clap::Args)]
pub struct CallArgs {
    /// The operation's name, as `tools` lists it.
    pub op: String,
    /// The operation's arguments as a JSON object, or `@file`. Without it, none.
    #[arg(long, value_name = "JSON", value_parser = json_parser())]
    pub args: Option<JsonArg>,
    #[command(flatten)]
    pub apply: Apply,
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
    /// Accepted for scripts; the result is always JSON.
    #[arg(long)]
    pub json: bool,
}

/// What `tools` prints.
#[derive(Debug, clap::Args)]
pub struct ToolsArgs {
    /// Print a JSON array of each operation's name, description and argument schema, and nothing else.
    #[arg(long)]
    pub json: bool,
}

/// The folders an agent may read from and write to, and the data folder.
#[derive(Debug, clap::Args)]
pub struct McpArgs {
    /// The data folder that holds the households. Without it, the Documents folder's `RetireCraft`. It is chosen by
    /// whoever starts the server and is not an agent path (docs/07 §9.4): household tools work by id.
    #[arg(long, value_name = "DIR", env = "RETIRECRAFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,
    /// A folder the agent may read from. Repeatable. A write root can also be read.
    #[arg(long, value_name = "DIR", action = ArgAction::Append, required = true)]
    pub automation_read_root: Vec<PathBuf>,
    /// A folder the agent may write to. Repeatable.
    #[arg(long, value_name = "DIR", action = ArgAction::Append, required = true)]
    pub automation_write_root: Vec<PathBuf>,
}

/// The whole command, for the generators of completions and man pages.
pub fn command() -> clap::Command {
    Cli::command()
}
