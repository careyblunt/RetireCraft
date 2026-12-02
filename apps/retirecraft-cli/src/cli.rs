//! The command line as clap derive types (RFC-0018 §2.1). The help text is these doc comments.

use std::path::PathBuf;

use clap::{ArgAction, CommandFactory, Parser, Subcommand};

/// RetireCraft's command line and MCP server.
///
/// No operations exist yet, so the only subcommand is `mcp`, which serves an empty tool list.
#[derive(Debug, Parser)]
#[command(name = "retirecraft-cli", version, propagate_version = true, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Serve MCP (JSON-RPC over stdio), confined to the given folders (RFC-0015).
    ///
    /// The server refuses to start unless at least one read root and one write root are given. A relative path is taken from the first write root.
    /// It starts no other program. No operations exist yet, so `tools/list` is empty.
    Mcp(McpArgs),
}

/// The folders an agent may read from and write to.
#[derive(Debug, clap::Args)]
pub struct McpArgs {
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
