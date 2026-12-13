//! Start's list of the saved households (docs/07 §11.2, §9.2; #389): a row for each household `list_households` gives,
//! and one for each file it names in a `household_unreadable` warning, which is never left out (rule 15). Plain Rust: no
//! egui. The rows say in words what they are: the household's country and region, whether it is open, whether it has
//! unsaved changes, and why one can't be opened (§11.7 C9: never colour alone).

use super::results::{HouseholdItem, Households};
use crate::i18n::{tr, tr_text, trf};
use craft::behavior::{DisplayOrder, ItemSource};
use serde_json::Value;
use std::borrow::Cow;

/// The code of the warning `list_households` gives for a file that does not read.
pub const UNREADABLE: &str = "household_unreadable";

/// Why Start shows no list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotListed {
    /// The window reads no data folder on purpose, as screenshot mode does unless one is named: said plainly.
    Unread(String),
    /// The list could not be read: why, as a problem (rule 15).
    Failed(String),
}

/// One row of Start's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartRow {
    /// The household's id, which `Source::Stored` opens.
    pub id: String,
    /// The household's name; for a file that does not read, the file's name.
    pub name: String,
    /// What the row says after the name: the country and region, and the row's state, in words.
    pub details: String,
    /// Why the household can't be opened here; `None` for one that opens.
    pub reason: Option<String>,
    /// It is the household open now.
    pub open: bool,
    /// It has changes in this session that are not saved.
    pub unsaved: bool,
}

impl StartRow {
    /// Whether the household can be opened in this window.
    pub fn opens(&self) -> bool {
        self.reason.is_none()
    }

    /// Whether Start offers Rename and Duplicate on the row (§11.8): only for a household that opens here. A file that
    /// does not read, and a household of a pack this build hides, offer Delete alone.
    pub fn renames(&self) -> bool {
        self.opens()
    }

    /// Whether Start offers Delete on the row: for every row that names a file in the data folder.
    pub fn deletes(&self) -> bool {
        !self.id.is_empty()
    }
}

/// The rows in the order Start's list shows them, each keyed by its household's id, its name the text type-ahead reads.
pub struct StartList<'a>(pub &'a [StartRow]);

impl DisplayOrder<String> for StartList<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> String {
        self.0.get(at).map(|row| row.id.clone()).unwrap_or_default()
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|row| Cow::Borrowed(row.name.as_str()))
    }
}

impl ItemSource<String> for StartList<'_> {}

/// The rows of `found`, in id order, with `open` the id of the household open now, and `offered` whether this build's
/// window offers a pack (#164).
pub fn rows(found: &Households, open: Option<&str>, offered: impl Fn(&str) -> bool) -> Vec<StartRow> {
    let mut rows: Vec<StartRow> = found
        .households
        .iter()
        .map(|household| readable(household, open == Some(household.id.as_str()), &offered))
        .collect();
    for warning in &found.warnings {
        rows.push(unreadable(&warning.code, &warning.message, warning.data.as_ref()));
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows
}

/// What Start says in its Open panel when the data folder holds no household.
pub fn empty_line() -> &'static str {
    tr("There are no households yet. Create one, or open a sample household.")
}

fn readable(household: &HouseholdItem, open: bool, offered: impl Fn(&str) -> bool) -> StartRow {
    // Ops has no display name for a pack, nor for a region (gap 160-pack-regions): the pack's id in capitals, as "UK"
    // and "US" are written, and the region's code as the pack gives it.
    let country = household.pack.to_uppercase();
    let mut said = vec![match &household.region {
        Some(region) => trf("{country}, region {region}", &[("country", &country), ("region", region)]),
        None => country.clone(),
    }];
    if household.sample {
        said.push(tr("sample household").to_owned());
    }
    if open {
        said.push(tr("open now").to_owned());
    }
    if household.unsaved {
        said.push(tr("unsaved changes").to_owned());
    }
    let reason = (!offered(&household.pack)).then(|| {
        said.push(tr("can't be opened here").to_owned());
        trf(
            "This build of the app does not offer the {pack} pack, so it can't open this household. The command-line tool and the MCP server open it.",
            &[("pack", &country)],
        )
    });
    StartRow {
        id: household.id.clone(),
        name: household.name.clone(),
        details: said.join(", "),
        reason,
        open,
        unsaved: household.unsaved,
    }
}

/// The row of a file that does not read: named by its file, with the reason its error's code gives.
fn unreadable(code: &str, message: &str, data: Option<&Value>) -> StartRow {
    let field = |name: &str| data.and_then(|data| data.get(name)).and_then(Value::as_str);
    let reason = match (code, field("code")) {
        (UNREADABLE, Some(code)) => trf("{message} ({code})", &[("message", why(code)), ("code", code)]),
        // A warning of another kind, or one without its error's code: its own words, so nothing it says is lost.
        _ => trf("{message} ({code})", &[("message", &tr_text(message)), ("code", code)]),
    };
    let (id, name) = match field("household") {
        Some(id) => (id.to_owned(), trf("{household}.yaml", &[("household", id)])),
        None => (String::new(), tr_text(message)),
    };
    StartRow { id, name, details: tr("can't be opened").to_owned(), reason: Some(reason), open: false, unsaved: false }
}

/// Why a file whose read failed with `code` does not open.
pub(crate) fn why(code: &str) -> &'static str {
    match code {
        "newer_schema" => tr("It was saved by a newer version of RetireCraft. Update RetireCraft to open it."),
        "store" => tr(
            "It could not be read as a household: the file may be damaged, too large, or not a RetireCraft household file.",
        ),
        "household_not_found" => tr("It was removed while the list was being read."),
        _ => tr("It could not be read."),
    }
}
