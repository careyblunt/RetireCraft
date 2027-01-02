//! `retirecraft-ops`: every operation, JSON in and JSON out (docs/07 §9.1, P7, R10).
//!
//! One registry of operations, each `fn(&Session, Value, Option<&RunControl>) -> Result<Value, OpError>` with a JSON
//! schema for its arguments. The desktop app, the CLI and the MCP server all call them through [`call`] or
//! [`call_with`], so a feature reached from one is reached from all three (rule 14). This is the only crate that knows every pack ([`packs`], §4.2): the interface
//! and the CLI reach the core and the packs only through it (R1).
//!
//! The thin slice (#34) brought `project`. The first write operations (#85) are the people, dependants, accounts and
//! entitlements of a household, with `undo`, `redo` and `save`; scenarios, streams, policies, events, debts and
//! property (#86) follow, and the rest of the catalogue (§9.2) comes in M2.

pub mod analysis;
pub mod app;
pub mod cascade;
pub mod describe;
pub mod edit;
pub mod error;
pub mod events;
pub mod facts;
pub mod figures;
pub mod history;
pub mod households;
pub mod import;
mod key_figures;
pub mod pack_lists;
pub mod packs;
pub mod project;
pub mod queries;
pub mod sample;
pub mod scenarios;
pub mod session;
pub mod warning;
pub mod what_if;

use serde_json::Value;

pub use error::{OpError, SaveFailure};
pub use project::RunControl;
/// What [`OpError::NotEntered`] names: the assumption not entered and the run that needs it (#401).
pub use retirecraft_core::model::assumptions::{Assumption, RunKind, Tier};
pub use session::Session;

/// One operation of the registry.
#[derive(Clone, Copy)]
pub struct Op {
    /// Its name, as the CLI's `call` and an MCP client give it.
    pub name: &'static str,
    /// What it does, in English, for `tools` and MCP (§9.4).
    pub description: &'static str,
    /// The JSON schema of its arguments.
    pub schema: fn() -> Value,
    /// Runs it, reporting progress to and stopping on the run control when there is one. The thin slice's one
    /// operation reads and a write goes through `Session::edit`, so every operation takes the session shared.
    pub run: fn(&Session, Value, Option<&RunControl>) -> Result<Value, OpError>,
}

impl std::fmt::Debug for Op {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Op").field("name", &self.name).finish_non_exhaustive()
    }
}

/// Every operation, in catalogue order (§9.2), then the session's own: `undo`, `redo`, `save` and `session_status`.
/// The Households group (#148) comes first, as in the catalogue.
pub const OPERATIONS: &[Op] = &[
    Op {
        name: households::LIST_HOUSEHOLDS,
        description: "List the households in the data folder, each with its pack, region, currency and whether it has unsaved changes in this session, and the sample households this build can create.",
        schema: households::list_households_schema,
        run: households::list_households,
    },
    Op {
        name: households::GET_HOUSEHOLD,
        description: "Give one household whole, as this session has it, unsaved changes included.",
        schema: households::of_household_schema,
        run: households::get_household,
    },
    Op {
        name: households::CREATE_HOUSEHOLD,
        description: "Create a household with its pack, region, currency, people and dependants and, optionally, its first plan (`scenario`: a name, each person's retirement month and life expectancy age, a couple's survivor factor if it is not to be the pack's cited default, the pack's scenario fields and the assumptions with their sources; see `describe_pack`). Without `scenario` it has no scenario yet. Both are checked as an edit is, the people's and the plan's pack fields included, and written to the data folder at once, or nothing is written; each problem names the input's path, such as `people[1].pack.<field>` or `scenario.people.<id>.retirement`. A pack or region this build does not have is refused.",
        schema: households::create_household_schema,
        run: households::create_household,
    },
    Op {
        name: households::CREATE_SAMPLE,
        description: "Create one of the sample households this build has (see `list_households`) as a household of its own in the data folder, written at once and still marked as a sample, under an id made from its name (a sample's own id is reserved). Sample households are invented, not anyone's real plan.",
        schema: households::create_sample_schema,
        run: households::create_sample,
    },
    Op {
        name: households::RENAME_HOUSEHOLD,
        description: "Give a household a new name; its id stays. Can be undone.",
        schema: households::rename_household_schema,
        run: households::rename_household,
    },
    Op {
        name: households::DUPLICATE_HOUSEHOLD,
        description: "Copy a household, as this session has it, under a new id and name. The copy is written to the data folder at once.",
        schema: households::duplicate_household_schema,
        run: households::duplicate_household,
    },
    Op {
        name: households::DELETE_HOUSEHOLD,
        description: "Move a household's file and its earlier copies to the trash folder; a file that no longer reads as a household can be deleted too. Preview first: without `confirm` nothing is changed. Destructive: ask the user, then call again with `confirm: true`. Written at once, and `undo` does not bring it back. Refused with `unsaved_changes` while the household has changes in this session that are not saved, unless `discard_unsaved: true` is given too.",
        schema: households::delete_household_schema,
        run: households::delete_household,
    },
    Op {
        name: households::LIST_SNAPSHOTS,
        description: "List the earlier copies of a household kept each time it was saved, oldest first.",
        schema: households::of_household_schema,
        run: households::list_snapshots,
    },
    Op {
        name: households::RESTORE_SNAPSHOT,
        description: "Replace a household's file with one of its earlier copies (see `list_snapshots`); the file it replaces is kept as the newest copy. This also recovers a file that no longer reads as a household. When two copies share a number, as in a folder synced from two machines, `saved_ms` says which. Preview first: without `confirm` nothing is changed and the result lists what would change. Destructive: ask the user, then call again with `confirm: true`. Written at once, and `undo` does not reach across it. Refused with `unsaved_changes` while the household has changes in this session that are not saved, unless `discard_unsaved: true` is given too.",
        schema: households::restore_snapshot_schema,
        run: households::restore_snapshot,
    },
    Op { name: project::NAME, description: project::DESCRIPTION, schema: project::schema, run: project::run_json },
    Op {
        name: analysis::EXPLAIN_YEAR,
        description: "Explain one tax year of a scenario's projection: income and spending by stream, the tax lines, withdrawals by account, any conversion, net worth with each account's balance, property's value and debt's balance at the year's end (`accounts`, `properties` and `debts`, each by id and name), and the warnings, on the deterministic path. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::explain_year_schema,
        run: analysis::explain_year,
    },
    Op {
        name: analysis::EXPLAIN_PURCHASES,
        description: "Explain each annuity purchase of a scenario on the deterministic path: the month, the pension pot before it, the amount used (the premium and any tax-free cash), the pot after it and the income per year it buys, all in nominal money. A purchase that is refused has no row and is named in the warnings; one whose amount comes to nothing has no row and no warning. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::explain_purchases_schema,
        run: analysis::explain_purchases,
    },
    Op {
        name: analysis::MONTE_CARLO,
        description: "Run Monte Carlo on one scenario from a seed: the share of simulated paths that last to the end of the plan, net-worth percentiles for each tax year (each with `cut_share`, the share of all paths in which the scenario's spending rule cut spending that tax year, present only when a rule acts), and what the failed paths had in common. Each tax year's band also has `accounts`, the 2nd, 10th, 25th, 50th, 75th, 90th and 98th percentiles of the accounts' balance at the year's end (net worth without property and debts), `at_zero`, how many paths have accounts below half a unit of money (what rounds to 0), and `deflator_end`, prices at the year's end relative to the plan start (a real figure times it is nominal). With `sample: true` it also gives `result.sample`: up to 100 whole paths spread evenly from the lowest end balance to the highest and up to 100 of the paths that ran short, each with its `rank`, the tax year it first ran short in (`ran_short`, null if never), its `accounts` balance and its `withdrawn_so_far` (the running sum of the projection's gross withdrawals, including required withdrawals that are reinvested and one-time outflows) for every band; `sample.rule` says how they were chosen. Can be cancelled. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::monte_carlo_schema,
        run: analysis::monte_carlo,
    },
    Op {
        name: analysis::BACKTEST,
        description: "Run a scenario from each start year of the user's own returns history and say how each turned out. Needs the history, read from the user's file. Can be cancelled. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::backtest_schema,
        run: analysis::backtest,
    },
    Op {
        name: analysis::COMPARE,
        description: "Put several scenarios of one household side by side: key results, including lifetime tax and conversion totals, and each one's difference from the first. It reports differences and does not say which scenario is better. Can be cancelled. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::compare_schema,
        run: analysis::compare,
    },
    Op { name: what_if::NAME, description: what_if::DESCRIPTION, schema: what_if::schema, run: what_if::run },
    Op {
        name: analysis::SUSTAINABLE_SPENDING,
        description: "Find the yearly spending at which a chosen share of simulated paths last to the end of the plan, with the levels at other shares beside it and the plan's own spending. The share and band are settings, not recommendations. Can be cancelled. Refused with `assumption_not_entered` (its data names the `assumption` and the `run`) when an assumption the run needs is not entered. Results are projections of the user's own assumptions, not advice; present them as such and do not recommend products or actions.",
        schema: analysis::sustainable_spending_schema,
        run: analysis::sustainable_spending,
    },
    Op {
        name: edit::ADD_PERSON,
        description: "Add a person (one or two planners) to a household. Pass `policy` (retirement month and life expectancy age) when the household has scenarios. A second person makes a couple: each scenario that holds the one-person survivor factor (1, `Entered`, or not entered) gets the pack's cited default (`Cited`), or not entered when the pack has none, to be set with `set_assumptions`; a factor the user entered otherwise is kept. Can be undone.",
        schema: edit::add_person_schema,
        run: edit::add_person,
    },
    Op {
        name: edit::UPDATE_PERSON,
        description: "Replace the person with the same id, with their pack facts (the fields `list_kinds` gives in `person_fields`), checked by the pack once the household has a scenario (§9.2 Pack fields). Can be undone.",
        schema: edit::update_person_schema,
        run: edit::update_person,
    },
    Op {
        name: edit::REMOVE_PERSON,
        description: "Remove a person, their scenario policies and what refers to them in streams, events and drawdown stacks. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone. Refused while an account or an entitlement is still owned by them.",
        schema: edit::remove_person_schema,
        run: edit::remove_person,
    },
    Op {
        name: edit::ADD_DEPENDANT,
        description: "Add a dependant (someone the household supports who is not a planner). Can be undone.",
        schema: edit::add_dependant_schema,
        run: edit::add_dependant,
    },
    Op {
        name: edit::UPDATE_DEPENDANT,
        description: "Replace the dependant with the same id. Can be undone.",
        schema: edit::update_dependant_schema,
        run: edit::update_dependant,
    },
    Op {
        name: edit::REMOVE_DEPENDANT,
        description: "Remove a dependant and what refers to them in events. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: edit::remove_dependant_schema,
        run: edit::remove_dependant,
    },
    Op {
        name: edit::ADD_ACCOUNT,
        description: "Add an account, owned by one person, of one of the pack's kinds. Pass `policy` (the kind's policy fields, in `pack`) to give each scenario its policy for it; without it every scenario gets an empty policy. Can be undone.",
        schema: edit::add_account_schema,
        run: edit::add_account,
    },
    Op {
        name: edit::UPDATE_ACCOUNT,
        description: "Replace the account with the same id. Can be undone.",
        schema: edit::update_account_schema,
        run: edit::update_account,
    },
    Op {
        name: edit::REMOVE_ACCOUNT,
        description: "Remove an account, its scenario policies and what refers to it in events, drawdown stacks, conversions and annuity purchases. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: edit::remove_account_schema,
        run: edit::remove_account,
    },
    Op {
        name: edit::LIST_KINDS,
        description: "List the account and entitlement kinds the household's pack offers, with the fields each takes, and the fields of a property's and a person's pack facts. Each field says whether it is `required` and whether it is `advanced`: a technical fact most people won't know offhand, which a form creating a household leaves out and other forms fold away; a field is never both. A field of type `Person` takes, as text, the id of one of the household's people.",
        schema: edit::list_kinds_schema,
        run: edit::list_kinds,
    },
    Op {
        name: edit::RECORD_BALANCE,
        description: "Record one balance (an observation) on an account for a month; one already recorded for that month is replaced. Can be undone.",
        schema: edit::record_balance_schema,
        run: edit::record_balance,
    },
    Op {
        name: edit::LIST_BALANCES,
        description: "List the recorded balances of one account, or of every account, oldest first.",
        schema: edit::list_balances_schema,
        run: edit::list_balances,
    },
    Op {
        name: edit::ADD_ENTITLEMENT,
        description: "Add an entitlement (a right to future income, such as a state pension), owned by one person, of one of the pack's kinds. Pass `policy` (the kind's decision fields, in `pack`) to give each scenario its decisions. Can be undone.",
        schema: edit::add_entitlement_schema,
        run: edit::add_entitlement,
    },
    Op {
        name: edit::UPDATE_ENTITLEMENT,
        description: "Replace the entitlement with the same id. Can be undone.",
        schema: edit::update_entitlement_schema,
        run: edit::update_entitlement,
    },
    Op {
        name: edit::REMOVE_ENTITLEMENT,
        description: "Remove an entitlement and its scenario policies. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: edit::remove_entitlement_schema,
        run: edit::remove_entitlement,
    },
    Op {
        name: facts::ADD_LIABILITY,
        description: "Add a debt (a mortgage, a loan or another debt). Can be undone.",
        schema: facts::add_liability_schema,
        run: facts::add_liability,
    },
    Op {
        name: facts::UPDATE_LIABILITY,
        description: "Replace the debt with the same id. Can be undone.",
        schema: facts::update_liability_schema,
        run: facts::update_liability,
    },
    Op {
        name: facts::REMOVE_LIABILITY,
        description: "Remove a debt and what refers to it in events. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: facts::remove_liability_schema,
        run: facts::remove_liability,
    },
    Op {
        name: facts::RECORD_DEBT_BALANCE,
        description: "Record what is owed on a debt for a month; one already recorded for that month is replaced. Can be undone.",
        schema: facts::record_debt_balance_schema,
        run: facts::record_debt_balance,
    },
    Op {
        name: facts::ADD_PROPERTY,
        description: "Add a property (a home or other property). Can be undone.",
        schema: facts::add_property_schema,
        run: facts::add_property,
    },
    Op {
        name: facts::UPDATE_PROPERTY,
        description: "Replace the property with the same id. Can be undone.",
        schema: facts::update_property_schema,
        run: facts::update_property,
    },
    Op {
        name: facts::REMOVE_PROPERTY,
        description: "Remove a property and what refers to it in events and debts. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: facts::remove_property_schema,
        run: facts::remove_property,
    },
    Op {
        name: facts::RECORD_PROPERTY_VALUE,
        description: "Record a property's value for a month; one already recorded for that month is replaced. Can be undone.",
        schema: facts::record_property_value_schema,
        run: facts::record_property_value,
    },
    Op {
        name: events::LIST_EVENTS,
        description: "List the household's shared events and, given `scenario`, that scenario's own events, with its overrides applied.",
        schema: events::list_events_schema,
        run: events::list_events,
    },
    Op {
        name: events::ADD_EVENT,
        description: "Add an event: shared by every scenario (`scope: household`) or in one scenario (`scope: scenario`). Can be undone.",
        schema: events::put_event_schema,
        run: events::add_event,
    },
    Op {
        name: events::UPDATE_EVENT,
        description: "Replace the event with the same id in the given scope. Can be undone.",
        schema: events::put_event_schema,
        run: events::update_event,
    },
    Op {
        name: events::REMOVE_EVENT,
        description: "Remove an event and what is anchored to it. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: events::remove_event_schema,
        run: events::remove_event,
    },
    Op {
        name: events::SET_EVENT_OVERRIDE,
        description: "Set one scenario's override of a shared event: switch it off, move it, or scale its amounts. Can be undone.",
        schema: events::set_event_override_schema,
        run: events::set_event_override,
    },
    Op {
        name: events::CLEAR_EVENT_OVERRIDE,
        description: "Clear one scenario's override of a shared event. Can be undone.",
        schema: events::of_event_schema,
        run: events::clear_event_override,
    },
    Op {
        name: events::DETACH_EVENT,
        description: "Copy a shared event into one scenario, with that scenario's override applied, and switch the shared one off there. Can be undone.",
        schema: events::of_event_schema,
        run: events::detach_event,
    },
    Op {
        name: scenarios::LIST_SCENARIOS,
        description: "List a household's scenarios.",
        schema: scenarios::list_scenarios_schema,
        run: scenarios::list_scenarios,
    },
    Op {
        name: scenarios::CREATE_SCENARIO,
        description: "Add a scenario, given whole, with a policy for every person, account and entitlement. Can be undone.",
        schema: scenarios::create_scenario_schema,
        run: scenarios::create_scenario,
    },
    Op {
        name: scenarios::CLONE_SCENARIO,
        description: "Copy a scenario under a new id and name. Can be undone.",
        schema: scenarios::clone_scenario_schema,
        run: scenarios::clone_scenario,
    },
    Op {
        name: scenarios::RENAME_SCENARIO,
        description: "Rename a scenario. Can be undone.",
        schema: scenarios::rename_scenario_schema,
        run: scenarios::rename_scenario,
    },
    Op {
        name: scenarios::DELETE_SCENARIO,
        description: "Delete a scenario with everything decided in it. Preview first: without `confirm` nothing is changed. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: scenarios::delete_scenario_schema,
        run: scenarios::delete_scenario,
    },
    Op {
        name: scenarios::SET_POLICY,
        description: "Replace one scenario's policy for a person (retirement month, life expectancy age), an account (contributions, employer rule) or an entitlement (claiming). Can be undone.",
        schema: scenarios::set_policy_schema,
        run: scenarios::set_policy,
    },
    Op {
        name: scenarios::ADD_STREAM,
        description: "Add an income or spending stream to a scenario. Can be undone.",
        schema: scenarios::put_stream_schema,
        run: scenarios::add_stream,
    },
    Op {
        name: scenarios::UPDATE_STREAM,
        description: "Replace the stream with the same id in a scenario. Can be undone.",
        schema: scenarios::put_stream_schema,
        run: scenarios::update_stream,
    },
    Op {
        name: scenarios::REMOVE_STREAM,
        description: "Remove a stream and what refers to it. Preview first: without `confirm` nothing is changed and the result lists everything the removal would change. Destructive: ask the user, then call again with `confirm: true`. Can be undone.",
        schema: scenarios::remove_stream_schema,
        run: scenarios::remove_stream,
    },
    Op {
        name: scenarios::SET_ASSUMPTIONS,
        description: "Replace a scenario's assumptions (inflation, returns, volatility and the rest). Inflation, each tier's return and volatility, the correlation and the survivor expense factor may be null, meaning not entered; a key left out, at any level (`inflation`, `correlation`, `survivor_expense_factor`, or a tier under `returns` or `volatility`), is read as null. Each records its source: a value that changes becomes `Entered`, one that changes to the pack's cited default takes back its `Cited` source, and one that does not change keeps its source, except that a value at the pack's default recorded `Entered` takes back the `Cited` source when `sources` gives it a `Cited` one. Can be undone.",
        schema: scenarios::set_assumptions_schema,
        run: scenarios::set_assumptions,
    },
    Op {
        name: scenarios::SET_DRAWDOWN,
        description: "Replace a scenario's drawdown policy. Can be undone.",
        schema: scenarios::set_drawdown_schema,
        run: scenarios::set_drawdown,
    },
    Op {
        name: pack_lists::LIST_TARGETS,
        description: "List the bands and allowances a pack lets a drawdown phase or a conversion fill. With `pack` (and an optional `tax_year`) it needs no household and gives the pack's defaults, which a plan may change, such as a target's scope; with the optional `household` and `scenario` it gives that scenario's own list.",
        schema: pack_lists::of_pack_schema,
        run: pack_lists::list_targets,
    },
    Op {
        name: scenarios::SET_CONVERSIONS,
        description: "Replace a scenario's conversions. Can be undone.",
        schema: scenarios::set_conversions_schema,
        run: scenarios::set_conversions,
    },
    Op {
        name: pack_lists::LIST_CONVERSION_PAIRS,
        description: "List the conversions a pack allows, from one account kind to another. With `pack` (and an optional `tax_year`) it needs no household and gives the pack's defaults; with the optional `household` and `scenario` it gives that scenario's own list.",
        schema: pack_lists::of_pack_schema,
        run: pack_lists::list_conversion_pairs,
    },
    Op {
        name: pack_lists::LIST_WARNING_TEXTS,
        description: "List the English text of every warning the core and a pack can raise: for each, its code, the data values it is for (`when`), the English with a `{name}` for each argument, and how each argument is written. Each warning's `message` is this English with its arguments filled in; a code with no text has a message that says so.",
        schema: pack_lists::warning_texts_schema,
        run: pack_lists::list_warning_texts,
    },
    Op {
        name: scenarios::SET_SPENDING_RULE,
        description: "Replace a scenario's spending rule. Can be undone.",
        schema: scenarios::set_spending_rule_schema,
        run: scenarios::set_spending_rule,
    },
    Op {
        name: scenarios::SET_STRESS,
        description: "Replace a scenario's stress tests. Can be undone.",
        schema: scenarios::set_stress_schema,
        run: scenarios::set_stress,
    },
    Op {
        name: scenarios::SET_ANNUITY_PURCHASES,
        description: "Replace a scenario's annuity purchases. Can be undone.",
        schema: scenarios::set_annuity_purchases_schema,
        run: scenarios::set_annuity_purchases,
    },
    Op {
        name: scenarios::SET_MOVES,
        description: "Replace a scenario's moves between regions. Can be undone.",
        schema: scenarios::set_moves_schema,
        run: scenarios::set_moves,
    },
    Op {
        name: queries::LIST_MILESTONES,
        description: "List the dated ages the household's pack sets for each person, such as the age a state pension can start.",
        schema: queries::of_scenario_schema,
        run: queries::list_milestones,
    },
    Op {
        name: queries::LIST_TIMELINE,
        description: "List every dated entry of a scenario, and each event's span, resolved to months.",
        schema: queries::of_scenario_schema,
        run: queries::list_timeline,
    },
    Op {
        name: queries::DEBT_SCHEDULE,
        description: "A debt's month-by-month interest, payment and balance, and the month it is cleared, as its own terms give them. Overpayments made by events are not included.",
        schema: queries::debt_schedule_schema,
        run: queries::debt_schedule,
    },
    Op {
        name: scenarios::SET_SCENARIO_PACK,
        description: "Replace a scenario's pack decisions (the country pack's fields for the scenario). Refused if the pack's schema rejects them. Can be undone.",
        schema: scenarios::set_scenario_pack_schema,
        run: scenarios::set_scenario_pack,
    },
    Op {
        name: figures::GET_FIGURES,
        description: "A pack's figures for each tax year: the built-in ones, the user's changes, the ones a run uses, their sources, for each figure, including each one a scheduled change names, its label and unit, how it moves in later years and whether it can be changed (`info`), and how years after the last are filled. Give `pack` or `household`.",
        schema: figures::get_figures_schema,
        run: figures::get_figures,
    },
    Op {
        name: figures::SET_FIGURES,
        description: "Set, or with null clear, the user's change to figures of one tax year. Kept until saved, can be undone. A figure whose `info` in get_figures is not editable, such as one the pack derives from others, is refused with `figure_not_editable`; the pack refuses a figure it does not have and a value out of range.",
        schema: figures::set_figures_schema,
        run: figures::set_figures,
    },
    Op {
        name: figures::LIST_FIGURES,
        description: "A pack's tax years with the revision of each built-in year, which years the user has changed, and for each changed year `changes_revision`: the oldest built-in revision any of its changed figures was changed against. Give `pack` or `household`.",
        schema: figures::of_pack_schema,
        run: figures::list_figures,
    },
    Op {
        name: figures::CHECK_FIGURES,
        description: "For each tax year the user has changed figures for: `changes_revision`, the oldest built-in revision any of its changed figures was changed against, and `older`, true when any changed figure's revision is older than the built-in year's. The pack's warnings name each such figure. Give `pack` or `household`. Or check a figures file instead: give `file` (its name and text) and `pack`, which may be left out when the name is `<pack>-<year>.yaml`; its problems come back as `invalid_plan` issues named by the file's name.",
        schema: figures::check_figures_schema,
        run: figures::check_figures,
    },
    Op {
        name: figures::RESET_FIGURES,
        description: "Go back to the built-in values for the named figures of one tax year, or all of its changes. Can be undone.",
        schema: figures::reset_figures_schema,
        run: figures::reset_figures,
    },
    Op {
        name: import::IMPORT_HISTORY,
        description: "Read a returns history from a CSV file (year, stocks, bonds, inflation; rates as fractions) and give it back checked: `{history: {source, years}, first_year, last_year, count}`, where `history` is passed to `backtest` as its `history` unchanged. Nothing is saved.",
        schema: import::import_history_schema,
        run: import::import_history,
    },
    Op {
        name: app::EXPORT_CSV,
        description: "Not available yet: the projection table as CSV arrives in milestone M4. Always answers `not_yet`.",
        schema: app::not_yet_schema,
        run: app::export_csv,
    },
    Op {
        name: app::EXPORT_REPORT,
        description: "Not available yet: the printable report arrives in milestone M4. Always answers `not_yet`.",
        schema: app::not_yet_schema,
        run: app::export_report,
    },
    Op {
        name: app::EXPORT_HOUSEHOLD,
        description: "Not available yet: a copy of the household file arrives in milestone M4. Always answers `not_yet`.",
        schema: app::not_yet_schema,
        run: app::export_household,
    },
    Op {
        name: app::ABOUT,
        description: "This build's version and engine version, and each pack with the tax years it has figures for. `refused_packs` lists each pack the build has but can't use, because the core refused its field schemas, with each problem's `code`, `path` and `message`; any call that names such a pack fails with `pack_refused` and the same problems.",
        schema: history::empty_schema,
        run: app::about,
    },
    Op {
        name: describe::DESCRIBE_PACK,
        description: "Describe a pack before any household exists, for a form that creates one: its regions (`id`, and `label_key`, the English name the interface translates), its own currency, `person_fields` and `scenario_fields` (as `list_kinds` gives them, each field with `required` and `advanced`; a form creating a household asks no `advanced` field; a field of type `Person` takes, as text, the id of one of the household's people), and its cited default assumptions for its latest figures year, `figures_year`. `defaults` has `inflation`, `returns` and `volatility` by tier, `correlation`, `survivor_expense_factor` (the share of a couple's spending that continues after the first death) and `deterministic_rate` (`Arithmetic` when a cited return is given), each `{value, source: {id, title, figures_year}}` and absent where the pack has no default; an assumption with no default starts not entered. For each of `birth_years`, `life_expectancy` gives `{birth_year, default}`, where `default` is `{age, source}` or null where the pack has none. The defaults are the cited sources' figures, starting values the user can change, not advice. Changes nothing.",
        schema: describe::describe_pack_schema,
        run: describe::describe_pack,
    },
    Op {
        name: app::UPDATES,
        description: "Not available yet: the update check is not built. Always answers `not_yet`.",
        schema: app::not_yet_schema,
        run: app::updates,
    },
    Op {
        name: history::UNDO,
        description: "Undo the latest change made in this session.",
        schema: history::empty_schema,
        run: history::undo,
    },
    Op {
        name: history::REDO,
        description: "Redo the change last undone. A new change clears what could be redone.",
        schema: history::empty_schema,
        run: history::redo,
    },
    Op {
        name: history::SAVE,
        description: "Write the household, or every household with unsaved changes, to the data folder.",
        schema: history::save_schema,
        run: history::save,
    },
    Op {
        name: history::SESSION_STATUS,
        description: "Say what this session holds unsaved and what can be undone and redone: `dirty.households` (ids) and `dirty.figures` (`{pack, tax_year}`), `can_undo` and `can_redo`, and, only when each is true, `undo_label` or `redo_label`, naming the change as `undo` or `redo` would: `{operation, household}`, or `{operation, figures: {pack, tax_year}}` for a change to figures. Changes nothing.",
        schema: history::empty_schema,
        run: history::session_status,
    },
];

/// The operation named `name`.
pub fn find(name: &str) -> Option<&'static Op> {
    OPERATIONS.iter().find(|op| op.name == name)
}

/// Runs the operation `name` with `args` in `session`.
///
/// # Errors
/// An unknown name, arguments that do not match the schema, or the operation's own failure, each with a stable code
/// ([`OpError::code`]).
pub fn call(session: &Session, name: &str, args: Value) -> Result<Value, OpError> {
    call_with(session, name, args, None)
}

/// Runs the operation `name` with `args` in `session`, as [`call`] does, reporting a long run's progress to `control`
/// and stopping when it is cancelled. The desktop app runs a projection on a worker thread through this.
///
/// # Errors
/// As [`call`], and [`OpError::Cancelled`] when `control` is cancelled before the run ends.
pub fn call_with(session: &Session, name: &str, args: Value, control: Option<&RunControl>) -> Result<Value, OpError> {
    let op = find(name).ok_or_else(|| OpError::UnknownOp(name.to_owned()))?;
    (op.run)(session, args, control)
}
