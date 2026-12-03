//! `retirecraft-ops`: every operation, JSON in and JSON out (docs/07 §9.1, P7, R10).
//!
//! One registry of operations, each `fn(&Session, Value, Option<&RunControl>) -> Result<Value, OpError>` with a JSON
//! schema for its arguments. The desktop app, the CLI and the MCP server all call them through [`call`] or
//! [`call_with`], so a feature reached from one is reached from all three (rule 14). This is the only crate that knows every pack ([`packs`], §4.2): the interface
//! and the CLI reach the core and the packs only through it (R1).
//!
//! The thin slice (#34) brought `project`. The first write operations (#85) are the people, dependants, accounts and
//! entitlements of a household, with `undo`, `redo` and `save`; the rest of the catalogue (§9.2) comes in M2.

pub mod edit;
pub mod error;
pub mod history;
pub mod packs;
pub mod project;
#[cfg(feature = "flat")]
pub mod sample;
pub mod session;

use serde_json::Value;

pub use error::OpError;
pub use project::RunControl;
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

/// Every operation, in catalogue order (§9.2), then the session's own: `undo`, `redo` and `save`.
pub const OPERATIONS: &[Op] = &[
    Op { name: project::NAME, description: project::DESCRIPTION, schema: project::schema, run: project::run_json },
    Op {
        name: edit::ADD_PERSON,
        description: "Add a person (one or two planners) to a household. Pass `policy` (retirement month and life expectancy age) when the household has scenarios. Can be undone.",
        schema: edit::add_person_schema,
        run: edit::add_person,
    },
    Op {
        name: edit::UPDATE_PERSON,
        description: "Replace the person with the same id. Can be undone.",
        schema: edit::update_person_schema,
        run: edit::update_person,
    },
    Op {
        name: edit::REMOVE_PERSON,
        description: "Remove a person and their scenario policies. Destructive: ask the user first, then pass `confirm: true`. Refused, listing each reference, while an account, event or stream still refers to them.",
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
        description: "Remove a dependant. Destructive: ask the user first, then pass `confirm: true`. Refused while an event or stream still refers to them.",
        schema: edit::remove_dependant_schema,
        run: edit::remove_dependant,
    },
    Op {
        name: edit::ADD_ACCOUNT,
        description: "Add an account, owned by one person, of one of the pack's kinds. Every scenario gets an empty policy for it. Can be undone.",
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
        description: "Remove an account and its scenario policies. Destructive: ask the user first, then pass `confirm: true`. Refused while an event, stream or drawdown stack still refers to it.",
        schema: edit::remove_account_schema,
        run: edit::remove_account,
    },
    Op {
        name: edit::LIST_KINDS,
        description: "List the account and entitlement kinds the household's pack offers, with the fields each takes.",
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
        description: "Add an entitlement (a right to future income, such as a state pension), owned by one person, of one of the pack's kinds. Can be undone.",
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
        description: "Remove an entitlement and its scenario policies. Destructive: ask the user first, then pass `confirm: true`.",
        schema: edit::remove_entitlement_schema,
        run: edit::remove_entitlement,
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
