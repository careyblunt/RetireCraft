//! What each subcommand asks of the registry: an operation's name and its JSON arguments (docs/07 §9.3).
//!
//! A subcommand only builds the arguments; it never runs anything itself, so its result and its errors are `call`'s.

use std::io::Read;
use std::path::{Path, PathBuf};

use retirecraft_store::MAX_FILE_BYTES;
use serde_json::{Map, Value, json};

use crate::cli::{
    AccountCommand, Apply, Basis, Command, DebtCommand, DependantCommand, EntitlementCommand, EventCommand,
    ExportCommand, FiguresCommand, Hh, ImportCommand, JsonArg, Month, PersonCommand, Pk, PropertyCommand,
    ScenarioCommand,
};
use crate::error::CliError;

/// The most a `@file` argument may hold, in bytes: the household reader's cap.
const MAX_JSON_FILE: u64 = 8 * 1024 * 1024;

/// One operation to run: where the data is, what to call, and whether the caller applies a destructive change.
#[derive(Debug)]
pub struct Request {
    pub op: String,
    pub args: Value,
    pub data_dir: Option<PathBuf>,
    pub apply: Apply,
}

/// The request a subcommand stands for, or `None` for `project`, `tools` and `mcp`, which run in their own way.
///
/// # Errors
/// An argument given as JSON is not JSON, or its `@file` cannot be read.
pub fn of(command: &Command) -> Result<Option<Request>, CliError> {
    let request = match command {
        Command::Project(_) | Command::Tools(_) | Command::Mcp(_) => return Ok(None),
        Command::ExplainYear { at, scenario, tax_year, basis } => {
            at.ask("explain_year", json!({"scenario": scenario, "tax_year": tax_year, "real": real(basis)}))
        }
        Command::MonteCarlo { at, scenario, basis, run } => at.ask(
            "monte_carlo",
            json!({"scenario": scenario, "real": real(basis), "paths": run.paths, "seed": run.seed}),
        ),
        Command::Backtest { at, scenario, history, stock_share } => at.ask(
            "backtest",
            json!({"scenario": scenario, "history": value(history)?, "stock_share": value(stock_share)?}),
        ),
        Command::Compare { at, scenarios, basis, method, run } => at.ask(
            "compare",
            json!({
                "scenarios": scenarios, "real": real(basis), "method": method, "paths": run.paths, "seed": run.seed
            }),
        ),
        Command::SustainableSpending { at, scenario, rate, band, scope, run } => at.ask(
            "sustainable_spending",
            json!({
                "scenario": scenario, "rate": rate, "band": band, "scope": scope, "paths": run.paths, "seed": run.seed
            }),
        ),
        Command::Person { command } => person(command)?,
        Command::Dependant { command } => dependant(command)?,
        Command::Account { command } => account(command)?,
        Command::Entitlement { command } => entitlement(command)?,
        Command::Debt { command } => debt(command)?,
        Command::Property { command } => property(command)?,
        Command::Event { command } => event(command)?,
        Command::Scenario { command } => scenario(command)?,
        Command::Figures { command } => figures(command)?,
        Command::Import { command } => match command {
            ImportCommand::History { at, path, csv, source } => {
                let path = match path {
                    Some(path) => Some(path.to_str().ok_or_else(|| {
                        CliError::Usage("the history file's name is not text that JSON can carry".to_owned())
                    })?),
                    None => None,
                };
                at.ask("import_history", json!({"path": path, "csv": csv, "source": source}))
            }
        },
        Command::Export { command } => match command {
            ExportCommand::Csv { at } => at.ask("export_csv", json!({})),
            ExportCommand::Report { at } => at.ask("export_report", json!({})),
            ExportCommand::Household { at } => at.ask("export_household", json!({})),
        },
        Command::About { at } => at.ask("about", json!({})),
        Command::DescribePack { pack, birth_years, at } => {
            at.ask("describe_pack", json!({"pack": pack, "birth_years": birth_years}))
        }
        Command::Updates { at } => at.ask("updates", json!({})),
        Command::Call(call) => {
            let args = match &call.args {
                Some(args) => value(args)?,
                None => json!({}),
            };
            Request { op: call.op.clone(), args, data_dir: call.data_dir.clone(), apply: call.apply.clone() }
        }
    };
    Ok(Some(request))
}

/// Where a command's data folder is given, and how to make a request from it.
trait Ask {
    fn ask(&self, op: &str, args: Value) -> Request;
}

impl Ask for Hh {
    fn ask(&self, op: &str, args: Value) -> Request {
        let mut args = args;
        if let Value::Object(map) = &mut args {
            map.insert("household".to_owned(), Value::String(self.household.clone()));
        }
        request(op, &self.data_dir, args)
    }
}

impl Ask for crate::cli::Data {
    fn ask(&self, op: &str, args: Value) -> Request {
        request(op, &self.data_dir, args)
    }
}

impl Ask for Pk {
    fn ask(&self, op: &str, args: Value) -> Request {
        let mut args = args;
        if let Value::Object(map) = &mut args {
            map.insert("pack".to_owned(), json!(self.pack));
            map.insert("household".to_owned(), json!(self.household));
        }
        request(op, &self.data_dir, args)
    }
}

/// A request for `op`. An argument left out is left out of the JSON, not given as `null`, so a subcommand's request is
/// the one `call --args` would make.
fn request(op: &str, data_dir: &Option<PathBuf>, args: Value) -> Request {
    let args = match args {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect::<Map<_, _>>()),
        other => other,
    };
    Request { op: op.to_owned(), args, data_dir: data_dir.clone(), apply: Apply::default() }
}

impl Request {
    fn with(mut self, key: &str, value: Value) -> Self {
        if let Value::Object(map) = &mut self.args {
            map.insert(key.to_owned(), value);
        }
        self
    }

    fn applying(mut self, apply: &Apply) -> Self {
        self.apply = apply.clone();
        self
    }
}

fn real(basis: &Basis) -> Option<bool> {
    if basis.real {
        Some(true)
    } else if basis.nominal {
        Some(false)
    } else {
        None
    }
}

fn month(m: Month) -> Value {
    json!({"year": m.year, "month": m.month})
}

/// The JSON an argument stands for: inline, or read from the file after `@`.
///
/// Constraint for the MCP server (#90): `@file` reads any path the process can, with no root check. MCP gets its
/// arguments as JSON directly and must never pass them through here; a path it reads goes through its confinement.
pub fn value(arg: &JsonArg) -> Result<Value, CliError> {
    let not_text = || CliError::Usage("a JSON argument must be UTF-8 text".to_owned());
    let text = arg.0.to_str().ok_or_else(not_text)?;
    let owned;
    let text = match text.strip_prefix('@') {
        Some(path) => {
            let mut buffer = Vec::new();
            let file = std::fs::File::open(path).map_err(|e| CliError::Usage(format!("cannot read {path}: {e}")))?;
            file.take(MAX_JSON_FILE + 1)
                .read_to_end(&mut buffer)
                .map_err(|e| CliError::Usage(format!("cannot read {path}: {e}")))?;
            if buffer.len() as u64 > MAX_JSON_FILE {
                return Err(CliError::Usage(format!("{path} is larger than {MAX_JSON_FILE} bytes")));
            }
            owned = String::from_utf8(buffer).map_err(|_| CliError::Usage(format!("{path} is not UTF-8 text")))?;
            owned.as_str()
        }
        None => text,
    };
    serde_json::from_str(text).map_err(|e| CliError::Usage(format!("the JSON argument is not valid JSON: {e}")))
}

/// The file at `path`, read as the user who runs the CLI can, at most one byte over [`MAX_FILE_BYTES`].
fn read_capped(path: &Path) -> Result<Vec<u8>, CliError> {
    let cannot = |e: std::io::Error| CliError::Usage(format!("cannot read {}: {e}", path.display()));
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(cannot)?;
    file.take(MAX_FILE_BYTES.saturating_add(1)).read_to_end(&mut bytes).map_err(cannot)?;
    Ok(bytes)
}

/// `check_figures`' `file` argument for the file at `path`, already read as `bytes` (by the CLI, or by the MCP server
/// through its confinement): its file name and its text. The operation is given no path (#135).
///
/// # Errors
/// The file is larger than [`MAX_FILE_BYTES`] or is not UTF-8 text.
pub fn figures_file(path: &Path, bytes: Vec<u8>) -> Result<Value, CliError> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
        return Err(CliError::Usage(format!("{} is larger than {MAX_FILE_BYTES} bytes", path.display())));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| CliError::Usage(format!("{} is not UTF-8 text, so it is not a figures file", path.display())))?;
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Ok(json!({"name": name, "text": text}))
}

fn person(command: &PersonCommand) -> Result<Request, CliError> {
    Ok(match command {
        PersonCommand::Add { at, person, policy } => {
            let policy = policy.as_ref().map(value).transpose()?;
            at.ask("add_person", json!({"person": value(person)?, "policy": policy}))
        }
        PersonCommand::Update { at, person } => at.ask("update_person", json!({"person": value(person)?})),
        PersonCommand::Remove { at, id, apply } => at.ask("remove_person", json!({"id": id})).applying(apply),
    })
}

fn dependant(command: &DependantCommand) -> Result<Request, CliError> {
    Ok(match command {
        DependantCommand::Add { at, dependant } => at.ask("add_dependant", json!({"dependant": value(dependant)?})),
        DependantCommand::Update { at, dependant } => {
            at.ask("update_dependant", json!({"dependant": value(dependant)?}))
        }
        DependantCommand::Remove { at, id, apply } => at.ask("remove_dependant", json!({"id": id})).applying(apply),
    })
}

fn account(command: &AccountCommand) -> Result<Request, CliError> {
    Ok(match command {
        AccountCommand::Add { at, account } => at.ask("add_account", json!({"account": value(account)?})),
        AccountCommand::Update { at, account } => at.ask("update_account", json!({"account": value(account)?})),
        AccountCommand::Remove { at, id, apply } => at.ask("remove_account", json!({"id": id})).applying(apply),
        AccountCommand::Kinds { at } => at.ask("list_kinds", json!({})),
        AccountCommand::RecordBalance { at, account, as_of, balance, cost_basis } => at.ask(
            "record_balance",
            json!({"account": account, "as_of": month(*as_of), "balance": balance, "cost_basis": cost_basis}),
        ),
        AccountCommand::Balances { at, account } => at.ask("list_balances", json!({"account": account})),
    })
}

fn entitlement(command: &EntitlementCommand) -> Result<Request, CliError> {
    Ok(match command {
        EntitlementCommand::Add { at, entitlement, policy } => {
            let policy = policy.as_ref().map(value).transpose()?;
            at.ask("add_entitlement", json!({"entitlement": value(entitlement)?, "policy": policy}))
        }
        EntitlementCommand::Update { at, entitlement } => {
            at.ask("update_entitlement", json!({"entitlement": value(entitlement)?}))
        }
        EntitlementCommand::Remove { at, id, apply } => at.ask("remove_entitlement", json!({"id": id})).applying(apply),
    })
}

fn debt(command: &DebtCommand) -> Result<Request, CliError> {
    Ok(match command {
        DebtCommand::Add { at, liability } => at.ask("add_liability", json!({"liability": value(liability)?})),
        DebtCommand::Update { at, liability } => at.ask("update_liability", json!({"liability": value(liability)?})),
        DebtCommand::Remove { at, id, apply } => at.ask("remove_liability", json!({"id": id})).applying(apply),
        DebtCommand::RecordBalance { at, liability, as_of, balance } => {
            at.ask("record_debt_balance", json!({"liability": liability, "as_of": month(*as_of), "balance": balance}))
        }
        DebtCommand::Schedule { at, scenario, liability } => {
            at.ask("debt_schedule", json!({"scenario": scenario, "liability": liability}))
        }
    })
}

fn property(command: &PropertyCommand) -> Result<Request, CliError> {
    Ok(match command {
        PropertyCommand::Add { at, property } => at.ask("add_property", json!({"property": value(property)?})),
        PropertyCommand::Update { at, property } => at.ask("update_property", json!({"property": value(property)?})),
        PropertyCommand::Remove { at, id, apply } => at.ask("remove_property", json!({"id": id})).applying(apply),
        PropertyCommand::RecordValue { at, property, as_of, value } => {
            at.ask("record_property_value", json!({"property": property, "as_of": month(*as_of), "value": value}))
        }
    })
}

fn event(command: &EventCommand) -> Result<Request, CliError> {
    Ok(match command {
        EventCommand::List { at, scenario } => at.ask("list_events", json!({"scenario": scenario})),
        EventCommand::Add { at, scope, scenario, event } => {
            at.ask("add_event", json!({"scope": scope.as_str(), "scenario": scenario, "event": value(event)?}))
        }
        EventCommand::Update { at, scope, scenario, event } => {
            at.ask("update_event", json!({"scope": scope.as_str(), "scenario": scenario, "event": value(event)?}))
        }
        EventCommand::Remove { at, scope, scenario, id, apply } => {
            at.ask("remove_event", json!({"scope": scope.as_str(), "scenario": scenario, "id": id})).applying(apply)
        }
        EventCommand::SetOverride { at, scenario, event, r#override } => {
            at.ask("set_event_override", json!({"scenario": scenario, "event": event, "override": value(r#override)?}))
        }
        EventCommand::ClearOverride { at, scenario, event } => {
            at.ask("clear_event_override", json!({"scenario": scenario, "event": event}))
        }
        EventCommand::Detach { at, scenario, event } => {
            at.ask("detach_event", json!({"scenario": scenario, "event": event}))
        }
        EventCommand::Milestones { at, scenario } => at.ask("list_milestones", json!({"scenario": scenario})),
        EventCommand::Timeline { at, scenario } => at.ask("list_timeline", json!({"scenario": scenario})),
    })
}

fn scenario(command: &ScenarioCommand) -> Result<Request, CliError> {
    Ok(match command {
        ScenarioCommand::List { at } => at.ask("list_scenarios", json!({})),
        ScenarioCommand::Create { at, scenario } => at.ask("create_scenario", json!({"scenario": value(scenario)?})),
        ScenarioCommand::Clone { at, from, id, name } => {
            at.ask("clone_scenario", json!({"from": from, "id": id, "name": name}))
        }
        ScenarioCommand::Rename { at, id, name } => at.ask("rename_scenario", json!({"id": id, "name": name})),
        ScenarioCommand::Delete { at, id, apply } => at.ask("delete_scenario", json!({"id": id})).applying(apply),
        ScenarioCommand::SetPolicy { at, scenario, kind, id, policy } => at.ask(
            "set_policy",
            json!({"scenario": scenario, "kind": kind.as_str(), "id": id, "policy": value(policy)?}),
        ),
        ScenarioCommand::AddStream { at, scenario, stream } => {
            at.ask("add_stream", json!({"scenario": scenario, "stream": value(stream)?}))
        }
        ScenarioCommand::UpdateStream { at, scenario, stream } => {
            at.ask("update_stream", json!({"scenario": scenario, "stream": value(stream)?}))
        }
        ScenarioCommand::RemoveStream { at, scenario, id, apply } => {
            at.ask("remove_stream", json!({"scenario": scenario, "id": id})).applying(apply)
        }
        ScenarioCommand::SetAssumptions { at, scenario, assumptions } => {
            at.ask("set_assumptions", json!({"scenario": scenario, "assumptions": value(assumptions)?}))
        }
        ScenarioCommand::SetDrawdown { at, scenario, drawdown } => {
            at.ask("set_drawdown", json!({"scenario": scenario, "drawdown": value(drawdown)?}))
        }
        ScenarioCommand::SetConversions { at, scenario, conversions } => {
            at.ask("set_conversions", json!({"scenario": scenario, "conversions": value(conversions)?}))
        }
        ScenarioCommand::SetSpendingRule { at, scenario, spending_rule } => {
            at.ask("set_spending_rule", json!({"scenario": scenario, "spending_rule": value(spending_rule)?}))
        }
        ScenarioCommand::SetStress { at, scenario, stress } => {
            at.ask("set_stress", json!({"scenario": scenario, "stress": value(stress)?}))
        }
        ScenarioCommand::SetAnnuityPurchases { at, scenario, annuities } => {
            at.ask("set_annuity_purchases", json!({"scenario": scenario, "annuities": value(annuities)?}))
        }
        ScenarioCommand::SetMoves { at, scenario, moves } => {
            at.ask("set_moves", json!({"scenario": scenario, "moves": value(moves)?}))
        }
        ScenarioCommand::SetPack { at, scenario, pack } => {
            at.ask("set_scenario_pack", json!({"scenario": scenario, "pack": value(pack)?}))
        }
        ScenarioCommand::Targets { of, scenario, tax_year } => {
            of.ask("list_targets", json!({"scenario": scenario, "tax_year": tax_year}))
        }
        ScenarioCommand::ConversionPairs { of, scenario, tax_year } => {
            of.ask("list_conversion_pairs", json!({"scenario": scenario, "tax_year": tax_year}))
        }
    })
}

fn figures(command: &FiguresCommand) -> Result<Request, CliError> {
    Ok(match command {
        FiguresCommand::Get { of, tax_year } => of.ask("get_figures", json!({"tax_year": tax_year})),
        // `null` is a value here (it clears the year's change), so it is added after the left-out arguments are dropped.
        FiguresCommand::Set { of, tax_year, figures } => {
            of.ask("set_figures", json!({"tax_year": tax_year})).with("figures", value(figures)?)
        }
        FiguresCommand::List { of } => of.ask("list_figures", json!({})),
        FiguresCommand::Check { of, file: None } => of.ask("check_figures", json!({})),
        FiguresCommand::Check { of, file: Some(path) } => {
            let bytes = read_capped(path)?;
            of.ask("check_figures", json!({"file": figures_file(path, bytes)?}))
        }
        FiguresCommand::Reset { of, tax_year, figures, apply } => {
            of.ask("reset_figures", json!({"tax_year": tax_year, "figures": figures})).applying(apply)
        }
    })
}
