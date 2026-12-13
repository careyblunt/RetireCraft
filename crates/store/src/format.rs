//! The household file's text: writing it, and reading it with caps, paths in errors and migrations
//! (docs/07 §8.2).

use std::path::Path;

use retirecraft_core::model::household::Household;
use saphyr_parser::{Event, Parser};
use serde::Deserialize;
use serde_yaml_ng::with::singleton_map_recursive;
use serde_yaml_ng::{Deserializer, Value};
use sha2::{Digest, Sha256};

use crate::error::StoreError;

/// The schema version this build writes, and the newest it reads. A file with a higher one is refused (R7).
///
/// Version 2 (#401) records where each assumption came from (`assumptions.sources`), and lets inflation, a tier's
/// return or volatility and the correlation be `null`, not entered. Version 3 (#431) does the same for the survivor
/// expense factor. Version 1 is migrated by [`v1_to_v2`], version 2 by [`v2_to_v3`].
pub const CURRENT_SCHEMA_VERSION: u32 = 3;

/// The schema version of figures files this build writes, and the newest it reads (docs/07 §8.2). It is kept apart
/// from [`CURRENT_SCHEMA_VERSION`], so a household migration never refuses a figures file. Version 2 records the
/// built-in revision each figure was changed against (#118); version 1, one per year, is migrated as it is read.
pub const FIGURES_SCHEMA_VERSION: u32 = 2;

/// The largest household file read, in bytes. A household with years of scenarios is far smaller.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// One step of migration: brings a file of version `n` to version `n + 1`, working on the YAML value before it is read
/// as a household. The reader sets `schema_version` after each step.
pub type Migration = fn(&mut Value) -> Result<(), String>;

/// The migrations of this build: entry `i` takes version `i + 1` to `i + 2`. Each one comes with a test that opens a
/// file of the old version (docs/07 §8.2, `tests/migrations/`).
pub const MIGRATIONS: &[Migration] = &[v1_to_v2, v2_to_v3];

/// Version 1 to 2 (#401): every scenario's assumptions get `sources`, each `Entered`, since a version 1 file holds
/// the user's own figures and none is missing. Assumptions that already have `sources`, or that are not a mapping, are
/// left as they are for the typed reading to judge. It adds the same small block to each scenario, so a file grows by
/// at most a small multiple of its scenario count.
fn v1_to_v2(value: &mut Value) -> Result<(), String> {
    let Some(scenarios) = value.get_mut("scenarios").and_then(Value::as_sequence_mut) else { return Ok(()) };
    for scenario in scenarios {
        let Some(assumptions) = scenario.get_mut("assumptions").and_then(Value::as_mapping_mut) else { continue };
        if assumptions.contains_key("sources") {
            continue;
        }
        assumptions.insert(Value::from("sources"), entered_sources());
    }
    Ok(())
}

/// Version 2 to 3 (#431): every scenario's assumption sources get `survivor_expense_factor: Entered`, since a version 2
/// file always gives the factor. Sources that already have it, or that are not a mapping, are left as they are for the
/// typed reading to judge.
fn v2_to_v3(value: &mut Value) -> Result<(), String> {
    let Some(scenarios) = value.get_mut("scenarios").and_then(Value::as_sequence_mut) else { return Ok(()) };
    for scenario in scenarios {
        let Some(sources) =
            scenario.get_mut("assumptions").and_then(|a| a.get_mut("sources")).and_then(Value::as_mapping_mut)
        else {
            continue;
        };
        let key = Value::from("survivor_expense_factor");
        if !sources.contains_key(&key) {
            sources.insert(key, Value::from("Entered"));
        }
    }
    Ok(())
}

/// `sources` with every assumption `Entered`, as the file writes it.
fn entered_sources() -> Value {
    let entered = || Value::from("Entered");
    let tiers = || {
        let mut map = serde_yaml_ng::Mapping::new();
        for tier in ["very_aggressive", "aggressive", "moderate", "conservative", "very_conservative"] {
            map.insert(Value::from(tier), entered());
        }
        Value::Mapping(map)
    };
    let mut map = serde_yaml_ng::Mapping::new();
    map.insert(Value::from("inflation"), entered());
    map.insert(Value::from("returns"), tiers());
    map.insert(Value::from("volatility"), tiers());
    map.insert(Value::from("correlation"), entered());
    Value::Mapping(map)
}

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
    let text = write_yaml(household).map_err(|e| StoreError::NotRepresentable(describe(&e).0))?;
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
    refuse_anchors(text, file)?;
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

/// Reads a user's figures file (docs/07 §8.1, §8.2) with the household reader's guards: the size cap, the refusal of
/// anchors and aliases, one document, and a `schema_version` that must be there and must not be newer than
/// [`FIGURES_SCHEMA_VERSION`]. A version 1 file is migrated as it is read ([`figures_v1_to_v2`]) and is not written
/// back: it becomes version 2 on the next write (#118). Returns the rest of the file as JSON text, `schema_version`
/// left out, for the pack's `parse_overrides`: the store knows no pack's figures.
pub fn decode_figures(text: &str, file: &Path) -> Result<String, StoreError> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge { path: file.to_path_buf(), limit: MAX_FILE_BYTES });
    }
    refuse_anchors(text, file)?;
    let found = peek_version(text, file)?;
    if found > FIGURES_SCHEMA_VERSION {
        return Err(StoreError::NewerSchema { path: file.to_path_buf(), found, supported: FIGURES_SCHEMA_VERSION });
    }
    if found < 1 {
        return Err(StoreError::Migration {
            path: file.to_path_buf(),
            from: found,
            to: FIGURES_SCHEMA_VERSION,
            message: format!("there is no figures file of version {found}"),
        });
    }
    let value: Value = read_one(text, file, |de| typed(de, file))?;
    let mut json = serde_json::to_value(&value).map_err(|_| {
        parse_error(file, ".", None, "the file holds a key or value JSON cannot hold, such as a decimal key".to_owned())
    })?;
    if found == 1 {
        figures_v1_to_v2(&mut json);
    }
    if let Some(map) = json.as_object_mut() {
        map.remove("schema_version");
    }
    serde_json::to_string(&json).map_err(|_| parse_error(file, ".", None, "the file cannot be read".to_owned()))
}

/// Brings a version 1 figures file to version 2 (#118). Version 1 gave each year one `revision`, the built-in revision
/// all of its changes were made against; version 2 gives each changed figure its own, in `revisions`. Every figure of a
/// version 1 year gets the year's revision. It knows no pack's figures: every key of a year but `revision` is a
/// figure.
///
/// Only a number is copied to each figure, so the output stays within a small multiple of the input: a long string
/// `revision` copied once per key could grow an 8 MiB file to far more memory than there is. A year whose `revision`
/// is not a number, that already has `revisions`, or that is not a set of named fields is left as it is for the pack
/// to refuse. A year with no `revision` gets an empty `revisions`, so the pack names each figure that lacks one.
fn figures_v1_to_v2(json: &mut serde_json::Value) {
    let Some(years) = json.get_mut("years").and_then(serde_json::Value::as_object_mut) else { return };
    for year in years.values_mut() {
        let Some(year) = year.as_object_mut() else { continue };
        if year.contains_key("revisions") {
            continue;
        }
        let revisions: serde_json::Map<String, serde_json::Value> = match year.get("revision") {
            None => serde_json::Map::new(),
            Some(revision) if revision.is_number() => {
                let revision = revision.clone();
                year.remove("revision");
                year.keys().map(|id| (id.clone(), revision.clone())).collect()
            }
            Some(_) => continue,
        };
        year.insert("revisions".to_owned(), serde_json::Value::Object(revisions));
    }
}

/// A figures file's text: `schema_version` and then `changes`, the JSON the pack reads (`{"years": {...}}`). The text
/// is read back and compared before it is returned, so what is written is what `decode_figures` gives the pack.
pub fn encode_figures(changes: &serde_json::Value) -> Result<String, StoreError> {
    let not = |why: &str| StoreError::NotRepresentable(why.to_owned());
    let serde_json::Value::Object(body) = changes else {
        return Err(not("a figures file holds a set of named fields"));
    };
    let mut map = serde_json::Map::new();
    map.insert("schema_version".to_owned(), serde_json::Value::from(FIGURES_SCHEMA_VERSION));
    map.extend(body.iter().map(|(k, v)| (k.clone(), v.clone())));
    let text =
        serde_yaml_ng::to_string(&serde_json::Value::Object(map)).map_err(|_| not("the figures cannot be written"))?;
    let back = decode_figures(&text, Path::new("figures")).map_err(|e| StoreError::NotRepresentable(e.to_string()))?;
    let back: serde_json::Value =
        serde_json::from_str(&back).map_err(|_| not("the figures do not read back as themselves"))?;
    if back != *changes {
        return Err(not("the figures do not read back as themselves (is a number NaN?)"));
    }
    Ok(text)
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
    schema_version: u64,
}

/// The file's `schema_version`. One too large for a `u32` can only come from a much newer file, so it reads as the
/// largest version, which is newer than any this build reads.
fn peek_version(text: &str, file: &Path) -> Result<u32, StoreError> {
    let peek = read_one(text, file, |de| typed::<Peek, _>(de, file))?;
    Ok(u32::try_from(peek.schema_version).unwrap_or(u32::MAX))
}

/// Refuses a file that holds a YAML anchor or alias. The store never writes either, and an alias lets a small file
/// expand into a huge value (a "billion laughs" file) under any free-form `pack` field, so none is read. The file is
/// walked as YAML events, which expand nothing. A file this reader cannot follow is refused too, so the two readers
/// cannot disagree about whether an alias is there.
fn refuse_anchors(text: &str, file: &Path) -> Result<(), StoreError> {
    for event in Parser::new_from_str(text) {
        match event {
            Ok((Event::Alias(_), span)) => return Err(anchor_error(file, span.start.line())),
            Ok((
                Event::Scalar(_, _, anchor, _) | Event::SequenceStart(anchor, _) | Event::MappingStart(anchor, _),
                span,
            )) if anchor != 0 => {
                return Err(anchor_error(file, span.start.line()));
            }
            Ok(_) => {}
            Err(e) => {
                return Err(StoreError::Parse {
                    path: file.to_path_buf(),
                    yaml_path: ".".to_owned(),
                    line: Some(e.marker().line()),
                    column: None,
                    message: "the file is not valid YAML".to_owned(),
                });
            }
        }
    }
    Ok(())
}

fn anchor_error(file: &Path, line: usize) -> StoreError {
    StoreError::Parse {
        path: file.to_path_buf(),
        yaml_path: ".".to_owned(),
        line: Some(line),
        column: None,
        message: "YAML anchors and aliases are not accepted in household files".to_owned(),
    }
}

/// What a reader error says, without the value that caused it: serde quotes the offending text, which can be a name or
/// an amount, and these errors reach logs and agents (R16). What stays is the kind of problem and the type expected.
/// The position is not repeated here: [`StoreError::Parse`] prints it. The flag says the last step of the YAML path is
/// a key taken from the file (an unknown field), which the path must not repeat.
fn describe(error: &serde_yaml_ng::Error) -> (String, bool) {
    let text = error.to_string();
    let text = text.split(" at line ").next().unwrap_or(&text);
    let text = text.split(" at position ").next().unwrap_or(text);
    // serde_yaml_ng puts the path in front ("people[0]: unknown field ..."), and the path can hold file text: find
    // where the message itself starts.
    const LEADS: [(&str, &str, bool); 8] = [
        ("invalid type:", "the value has the wrong type", false),
        ("invalid value:", "the value is not allowed", false),
        ("invalid length", "the list has the wrong length", false),
        ("unknown variant", "not one of the allowed choices", false),
        ("unknown field", "unknown field", true),
        ("duplicate field", "duplicate field", true),
        ("missing field", "missing field", false),
        ("invalid unicode", "invalid unicode", false),
    ];
    let found = LEADS.iter().filter_map(|(lead, say, key)| text.find(lead).map(|i| (i, *lead, *say, *key))).min();
    let Some((at, lead, say, key)) = found else {
        let plain = !(text.contains('"') || text.contains('`') || text.contains(": "));
        return (if plain { text.to_owned() } else { "the value is not valid".to_owned() }, false);
    };
    let message = match text.get(at..).and_then(|m| m.rsplit_once(", expected ")) {
        Some((_, tail)) if lead != "duplicate field" => format!("{say}, expected {tail}"),
        _ if lead == "missing field" => text.get(at..).unwrap_or(say).to_owned(),
        _ => say.to_owned(),
    };
    (message, key)
}

/// The YAML path as `accounts[1].fee`, without its last step when that is a key read from the file.
fn path_text(path: &serde_path_to_error::Path, drop_last: bool) -> String {
    use serde_path_to_error::Segment;
    let mut segments: Vec<&Segment> = path.iter().collect();
    if drop_last {
        segments.pop();
    }
    let mut text = String::new();
    for segment in segments {
        match segment {
            Segment::Seq { index } => text.push_str(&format!("[{index}]")),
            Segment::Map { key } | Segment::Enum { variant: key } => {
                if !text.is_empty() {
                    text.push('.');
                }
                text.push_str(key);
            }
            Segment::Unknown => text.push_str(".?"),
        }
    }
    if text.is_empty() { ".".to_owned() } else { text }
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
        let (message, drop_last) = describe(&inner);
        StoreError::Parse {
            path: file.to_path_buf(),
            yaml_path: path_text(&track.path(), drop_last),
            line: location.as_ref().map(|l| l.line()),
            column: location.as_ref().map(|l| l.column()),
            message,
        }
    })
}

fn parse_error(file: &Path, yaml_path: &str, line: Option<usize>, message: String) -> StoreError {
    StoreError::Parse { path: file.to_path_buf(), yaml_path: yaml_path.to_owned(), line, column: None, message }
}
