//! Problems with an input ([`Issue`]) and things a run reports ([`Warning`]) (docs/07 §5.6, §7.6).
//! Seam-owned.

use serde::Serialize;

use crate::figures::Citation;
use crate::model::ids::{AccountId, PersonId};

/// A problem with an input: a household, a scenario, a figures file or a pack's data (§5.6). It
/// carries a stable code and the path of the value at fault, so the CLI, MCP and the forms can
/// point at it. Defined in the seam PR (#23).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Issue {
    /// A stable code; a pack prefixes its own (`"<pack>.<code>"`).
    pub code: String,
    /// The path of the value at fault, such as `accounts[2].pack.relief`; empty if none.
    pub path: String,
    /// What is wrong, in English, which is also the translation key (rule 16).
    pub message: String,
    /// The rule a refusal applies, where one does.
    pub citation: Option<Box<Citation>>,
}

/// Something a run reports (§7.6). The code is how CLI and MCP output identifies it, and the
/// interface translates it through the catalogue.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Warning {
    /// A stable code; a pack prefixes its own (`"<pack>.<code>"`).
    pub code: &'static str,
    /// The period it arose in, if any.
    pub period: Option<usize>,
    /// The person it concerns, if any.
    pub person: Option<PersonId>,
    /// The account it concerns, if any.
    pub account: Option<AccountId>,
    /// Amounts and names the message needs.
    pub data: serde_json::Value,
}
