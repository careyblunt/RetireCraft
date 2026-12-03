//! `import_history` (docs/07 §9.2, §7.5): the one import at 1.0, a returns history from a CSV file for back-testing.
//!
//! The file is read by the store's decoder, with its size cap and its errors that name a line and a column and never
//! the value found, and the series is checked as the core checks one (`History::new`). The result is
//! `{history: {source, years}, first_year, last_year, count}`: `history` is what `backtest` takes as its `history`,
//! passed on as it is; nothing is saved, and the household is not touched. The path is the
//! caller's to resolve and to check against its roots (§9.4): this operation reads the one it is given.

use std::path::{Path, PathBuf};

use retirecraft_core::historical::{HistoricalYear, History};
use retirecraft_store::{Store, StoreError, decode_history};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::parse;
use crate::error::OpError;
use crate::project::RunControl;
use crate::session::Session;

/// `import_history`.
pub const IMPORT_HISTORY: &str = "import_history";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    csv: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

/// A refusal of the file's content is the import's own; a file that cannot be opened is the store's.
fn import_error(error: StoreError) -> OpError {
    match error {
        StoreError::Parse { .. } | StoreError::TooLarge { .. } | StoreError::NotRegular { .. } => {
            OpError::BadImport(error)
        }
        other => OpError::Store(other),
    }
}

/// `import_history`: reads a returns history, from the file at `path` or from `csv` text, and gives it back checked.
pub fn import_history(_: &Session, args: Value, _: Option<&RunControl>) -> Result<Value, OpError> {
    let Args { path, csv, source } = parse(args)?;
    let (years, named): (Vec<HistoricalYear>, String) = match (path, csv) {
        (Some(path), None) => {
            let years = Store::read_history(&path).map_err(import_error)?;
            let name = path.file_name().map_or_else(|| "history".to_owned(), |n| n.to_string_lossy().into_owned());
            (years, name)
        }
        (None, Some(text)) => {
            (decode_history(&text, Path::new("history.csv")).map_err(import_error)?, "pasted CSV".to_owned())
        }
        _ => return Err(OpError::BadArgs("give `path` or `csv`, one of them".to_owned())),
    };
    let history = History::new(source.unwrap_or(named), years).map_err(|issue| OpError::Invalid(vec![issue]))?;
    let first = history.years().first().map(|y| y.year);
    let last = history.years().last().map(|y| y.year);
    // `history` is what `backtest` takes as its `history`, as it is: the summary sits beside it, not in it.
    Ok(json!({
        "history": {"source": history.source(), "years": history.years()},
        "first_year": first,
        "last_year": last,
        "count": history.years().len(),
    }))
}

/// The schema of `import_history`.
pub fn import_history_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "properties": {
            "path": {"type": "string", "description": "A CSV file with the columns year, stocks, bonds and inflation, and one calendar year in each row, the rates as fractions (0.07 for 7%); give this or `csv`."},
            "csv": {"type": "string", "description": "The same text, given directly."},
            "source": {"type": "string", "description": "Where the series comes from, shown with every back-test result; the file's name when left out."}
        }
    })
}
