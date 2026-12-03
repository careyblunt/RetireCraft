//! A user's returns history, read from a CSV file (docs/07 §7.5, §8.2, §14.5): the one import at 1.0.
//!
//! The first line names the columns `year`, `stocks`, `bonds` and `inflation`, in any order and with any case; each
//! further line is one calendar year, and the three rates are fractions (`0.07` for 7%). Blank lines are skipped. The
//! reader has the household reader's guards: the size cap, and a cap on the years, and an error names the row and the
//! column, never the value found (R16). It checks only what the file says; whether the years are consecutive and the
//! rates sensible is `History::new`'s check in the core.

use std::path::Path;

use retirecraft_core::historical::HistoricalYear;

use crate::error::StoreError;
use crate::format::MAX_FILE_BYTES;

/// The most years a history file may hold: more than any record of market returns has.
pub const MAX_HISTORY_YEARS: usize = 1000;

const COLUMNS: [&str; 4] = ["year", "stocks", "bonds", "inflation"];

fn refuse(file: &Path, line: usize, at: &str, message: &str) -> StoreError {
    StoreError::Parse {
        path: file.to_path_buf(),
        yaml_path: at.to_owned(),
        line: Some(line),
        column: None,
        message: message.to_owned(),
    }
}

fn field(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed.strip_prefix('"').and_then(|t| t.strip_suffix('"')).unwrap_or(trimmed)
}

/// Reads a returns history from CSV `text`, which came from `file` (named in errors).
///
/// # Errors
/// The text is larger than [`MAX_FILE_BYTES`] or holds more than [`MAX_HISTORY_YEARS`] years; the header does not name
/// exactly the four columns; a row has the wrong number of fields; a year is not a whole number or a rate is not a
/// number. Each error carries the line and the column.
pub fn decode_history(text: &str, file: &Path) -> Result<Vec<HistoricalYear>, StoreError> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: file.to_path_buf(), limit: MAX_FILE_BYTES });
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l)).filter(|(_, l)| !l.trim().is_empty());
    let Some((header_line, header)) = lines.next() else {
        return Err(refuse(file, 1, "header", "the file is empty; the first line names the columns"));
    };
    let names: Vec<String> = header.split(',').map(|f| field(f).to_ascii_lowercase()).collect();
    let mut index = [0usize; 4];
    for (slot, wanted) in index.iter_mut().zip(COLUMNS) {
        let mut found = names.iter().enumerate().filter(|(_, n)| n.as_str() == wanted).map(|(i, _)| i);
        match (found.next(), found.next()) {
            (Some(i), None) => *slot = i,
            (None, _) => {
                return Err(refuse(file, header_line, "header", &format!("there is no `{wanted}` column")));
            }
            (Some(_), Some(_)) => {
                return Err(refuse(file, header_line, "header", &format!("`{wanted}` is named twice")));
            }
        }
    }
    if names.len() != COLUMNS.len() {
        return Err(refuse(
            file,
            header_line,
            "header",
            "the columns are year, stocks, bonds and inflation, and no others",
        ));
    }
    let mut years = Vec::new();
    for (line, row) in lines {
        if years.len() >= MAX_HISTORY_YEARS {
            return Err(refuse(file, line, "rows", &format!("a history holds at most {MAX_HISTORY_YEARS} years")));
        }
        let cells: Vec<&str> = row.split(',').map(field).collect();
        if cells.len() != COLUMNS.len() {
            return Err(refuse(file, line, "row", "the row does not have one value for each column"));
        }
        let cell = |column: usize| cells.get(index.get(column).copied().unwrap_or(usize::MAX)).copied().unwrap_or("");
        let year = cell(0).parse::<i32>().map_err(|_| refuse(file, line, "year", "the year is not a whole number"))?;
        let rate = |column: usize| {
            let name = COLUMNS.get(column).copied().unwrap_or("rate");
            cell(column)
                .parse::<f64>()
                .map_err(|_| refuse(file, line, name, "the value is not a number; give a fraction such as 0.07"))
        };
        years.push(HistoricalYear { year, stocks: rate(1)?, bonds: rate(2)?, inflation: rate(3)? });
    }
    if years.is_empty() {
        return Err(refuse(file, header_line, "rows", "the file has a header and no years"));
    }
    Ok(years)
}
