//! The household file's text: writing it, and reading it with caps, paths in errors and migrations
//! (docs/07 §8.2).

use std::path::Path;

use retirecraft_core::model::household::Household;
use serde::Deserialize;
use serde_yaml_ng::with::singleton_map_recursive;
use serde_yaml_ng::{Deserializer, Value};
use sha2::{Digest, Sha256};

use crate::error::StoreError;

/// The schema version this build writes, and the newest it reads. A file with a higher one is refused (R7).
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// The largest household file read, in bytes. A household with years of scenarios is far smaller.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// One step of migration: brings a file of version `n` to version `n + 1`, working on the YAML value before it is read
/// as a household. The reader sets `schema_version` after each step.
pub type Migration = fn(&mut Value) -> Result<(), String>;

/// The migrations of this build: entry `i` takes version `i + 1` to `i + 2`. None exist yet; each one comes with a test
/// that opens a file of the old version (docs/07 §8.2, `tests/migrations/`).
pub const MIGRATIONS: &[Migration] = &[];

/// The hash of a file's bytes, which a session keeps to notice that the file changed under it (R8).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileHash(String);

impl FileHash {
    /// The hash of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        let digest = Sha256::digest(bytes);
        FileHash(digest.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// The hash as 64 hexadecimal digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for FileHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A household read from text.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// The household, at the current schema version.
    pub household: Household,
    /// The version the file had, when it was older and was migrated in memory. It is written back only after the user
    /// changes something.
    pub migrated_from: Option<u32>,
}

/// The household's file text. Floats are written shortest round trip, so writing the same household twice gives the
/// same bytes. The text is read back and compared before it is returned, so a value YAML cannot hold (NaN) is refused
/// here and never reaches the disk.
pub fn encode(household: &Household) -> Result<String, StoreError> {
    let text = write_yaml(household).map_err(|e| StoreError::NotRepresentable(e.to_string()))?;
    let back = decode(&text, Path::new("household")).map_err(|e| StoreError::NotRepresentable(e.to_string()))?;
    if back.household != *household {
        return Err(StoreError::NotRepresentable("it does not read back as itself (is a number NaN?)".to_owned()));
    }
    Ok(text)
}

/// Enums are written as one-key maps (`Variant: value`, or a bare name for a variant with no data), the form the JSON
/// of the model already has. YAML tags (`!Variant`) cannot nest, and the model's enums do.
fn write_yaml(household: &Household) -> Result<String, serde_yaml_ng::Error> {
    let mut bytes = Vec::new();
    {
        let mut serializer = serde_yaml_ng::Serializer::new(&mut bytes);
        singleton_map_recursive::serialize(household, &mut serializer)?;
    }
    String::from_utf8(bytes).map_err(serde::ser::Error::custom)
}

/// Reads a household from `text`, which came from `file` (named in errors).
pub fn decode(text: &str, file: &Path) -> Result<Decoded, StoreError> {
    decode_with(text, file, CURRENT_SCHEMA_VERSION, MIGRATIONS)
}

/// [`decode`] for a given current version and migration chain, so the migration harness can be tested before any real
/// migration exists.
pub fn decode_with(text: &str, file: &Path, current: u32, chain: &[Migration]) -> Result<Decoded, StoreError> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: file.to_path_buf(), limit: MAX_FILE_BYTES });
    }
    let found = peek_version(text, file)?;
    if found > current {
        return Err(StoreError::NewerSchema { path: file.to_path_buf(), found, supported: current });
    }
    if found == current {
        let household = read_one(text, file, |de| typed(de, file))?;
        return Ok(Decoded { household, migrated_from: None });
    }
    let mut value: Value = read_one(text, file, |de| typed(de, file))?;
    migrate_value(&mut value, found, current, chain).map_err(|message| StoreError::Migration {
        path: file.to_path_buf(),
        from: found,
        to: current,
        message,
    })?;
    let household = typed(value, file)?;
    Ok(Decoded { household, migrated_from: Some(found) })
}

/// Runs the migrations from version `from` up to `to` on `value`, setting `schema_version` after each.
pub fn migrate_value(value: &mut Value, from: u32, to: u32, chain: &[Migration]) -> Result<(), String> {
    for version in from..to {
        let step = usize::try_from(version).ok().and_then(|v| v.checked_sub(1)).and_then(|i| chain.get(i));
        let Some(step) = step else {
            return Err(format!("there is no migration from version {version}"));
        };
        step(value)?;
        let Some(map) = value.as_mapping_mut() else {
            return Err("the document is not a mapping".to_owned());
        };
        map.insert(Value::from("schema_version"), Value::from(u64::from(version) + 1));
    }
    Ok(())
}

#[derive(Deserialize)]
struct Peek {
    schema_version: u32,
}

fn peek_version(text: &str, file: &Path) -> Result<u32, StoreError> {
    read_one(text, file, |de| typed::<Peek, _>(de, file)).map(|p| p.schema_version)
}

/// Reads exactly one YAML document with `read`.
fn read_one<T>(
    text: &str,
    file: &Path,
    read: impl FnOnce(Deserializer<'_>) -> Result<T, StoreError>,
) -> Result<T, StoreError> {
    let mut docs = Deserializer::from_str(text);
    let first = docs.next();
    let more = docs.next().is_some();
    let Some(first) = first else {
        return Err(parse_error(file, ".", None, "the file is empty".to_owned()));
    };
    let value = read(first)?;
    if more {
        return Err(parse_error(file, ".", None, "the file holds more than one YAML document".to_owned()));
    }
    Ok(value)
}

fn typed<'de, T, D>(de: D, file: &Path) -> Result<T, StoreError>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de, Error = serde_yaml_ng::Error>,
{
    let mut track = serde_path_to_error::Track::new();
    let tracked = serde_path_to_error::Deserializer::new(de, &mut track);
    singleton_map_recursive::deserialize(tracked).map_err(|inner: serde_yaml_ng::Error| {
        let location = inner.location();
        StoreError::Parse {
            path: file.to_path_buf(),
            yaml_path: track.path().to_string(),
            line: location.as_ref().map(|l| l.line()),
            column: location.as_ref().map(|l| l.column()),
            message: inner.to_string(),
        }
    })
}

fn parse_error(file: &Path, yaml_path: &str, line: Option<usize>, message: String) -> StoreError {
    StoreError::Parse { path: file.to_path_buf(), yaml_path: yaml_path.to_owned(), line, column: None, message }
}
