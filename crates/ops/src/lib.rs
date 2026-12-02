//! `retirecraft-ops`: every operation, JSON in and JSON out (docs/07 §9.1, P7, R10).
//!
//! One registry of operations, each `fn(&Session, Value, Option<&RunControl>) -> Result<Value, OpError>` with a JSON
//! schema for its arguments. The desktop app, the CLI and the MCP server all call them through [`call`] or
//! [`call_with`], so a feature reached from one is reached from all three (rule 14). This is the only crate that knows every pack ([`packs`], §4.2): the interface
//! and the CLI reach the core and the packs only through it (R1).
//!
//! The thin slice (#34) brings one operation, `project`; the rest of the catalogue (§9.2) comes in M2.

pub mod error;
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
    /// operation only reads, so it takes the session shared; operations that write come with M2.
    pub run: fn(&Session, Value, Option<&RunControl>) -> Result<Value, OpError>,
}

impl std::fmt::Debug for Op {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Op").field("name", &self.name).finish_non_exhaustive()
    }
}

/// Every operation, in catalogue order (§9.2).
pub const OPERATIONS: &[Op] =
    &[Op { name: project::NAME, description: project::DESCRIPTION, schema: project::schema, run: project::run_json }];

/// The operation named `name`.
pub fn find(name: &str) -> Option<&'static Op> {
    OPERATIONS.iter().find(|op| op.name == name)
}

/// Runs the operation `name` with `args` in `session`.
///
/// # Errors
/// An unknown name, arguments that do not match the schema, or the operation's own failure, each with a stable code
/// ([`OpError::code`]).
pub fn call(session: &mut Session, name: &str, args: Value) -> Result<Value, OpError> {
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
