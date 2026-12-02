//! The command line as clap derive types (RFC-0018 §2.1). The help text is these doc comments.

use std::path::PathBuf;

use clap::{ArgAction, CommandFactory, Parser, Subcommand};

/// RetireCraft's command line and MCP server.
///
/// `project` projects a household's scenario. `mcp` serves MCP, which has no tools yet.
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
    /// Monte Carlo runs 1,000 simulated paths from a fixed seed unless asked otherwise; the table is the deterministic path.
    /// Results are projections of your own assumptions, not advice.
    Project(ProjectArgs),
    /// Serve MCP (JSON-RPC over stdio), confined to the given folders (RFC-0015).
    ///
    /// The server refuses to start unless at least one read root and one write root are given. A relative path is taken from the first write root.
    /// It starts no other program. No operations exist yet, so `tools/list` is empty.
    Mcp(McpArgs),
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
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=i64::from(retirecraft_ops::project::MAX_PATHS)), conflicts_with = "deterministic")]
    pub paths: Option<u32>,
    /// The Monte Carlo seed, from 0 to 2^53 - 1. Without it, 0: the same input and seed always give the same result.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(0..=retirecraft_ops::project::MAX_SEED), conflicts_with = "deterministic")]
    pub seed: Option<u64>,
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
