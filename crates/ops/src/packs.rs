//! The pack registry (docs/07 §4.2): `ops` is the only crate that knows every pack.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use retirecraft_core::validation::validate_pack_schemas;
use retirecraft_core::{FigureOverrides, FiguresTimeline, Issue, Jurisdiction, Warning, figures_timeline};
use retirecraft_store::FiguresFile;

use crate::error::OpError;

/// A pack this build has but whose own schemas the core refused (`validate_pack_schemas`, such as a field both
/// required and advanced, #428): it is kept by id with its problems, so a call that names it says why it can't be used
/// (`pack_refused`) rather than that the build lacks it.
#[derive(Clone, Debug)]
pub struct Refused {
    /// The pack's id.
    pub id: &'static str,
    /// What the core found, each with its code and the field's path.
    pub issues: Vec<Issue>,
}

/// A set of packs, each one checked by the core as it registers: those it accepts, and those it refuses with why.
pub struct Registry {
    accepted: Vec<Box<dyn Jurisdiction>>,
    refused: Vec<Refused>,
}

impl Registry {
    /// Registers each of `candidates`: accepted when the core finds nothing wrong with its schemas, else refused.
    pub fn new(candidates: Vec<Box<dyn Jurisdiction>>) -> Self {
        let mut registry = Registry { accepted: Vec::new(), refused: Vec::new() };
        for pack in candidates {
            let issues = validate_pack_schemas(pack.as_ref());
            if issues.is_empty() {
                registry.accepted.push(pack);
            } else {
                registry.refused.push(Refused { id: pack.id(), issues });
            }
        }
        registry
    }

    /// The packs it accepted.
    pub fn packs(&self) -> impl Iterator<Item = &dyn Jurisdiction> {
        self.accepted.iter().map(|pack| pack.as_ref())
    }

    /// The packs it refused, with why.
    pub fn refused(&self) -> &[Refused] {
        &self.refused
    }

    /// The accepted pack with id `id`.
    pub fn pack(&self, id: &str) -> Option<&dyn Jurisdiction> {
        self.packs().find(|pack| pack.id() == id)
    }

    /// The accepted pack with id `id`.
    ///
    /// # Errors
    /// `pack_refused`, with the core's problems, for a pack it refused; `unknown_pack` for one it does not have.
    pub fn find(&self, id: &str) -> Result<&dyn Jurisdiction, OpError> {
        if let Some(found) = self.pack(id) {
            return Ok(found);
        }
        match self.refused.iter().find(|r| r.id == id) {
            Some(refused) => Err(OpError::PackRefused { pack: id.to_owned(), issues: refused.issues.clone() }),
            None => Err(OpError::UnknownPack(id.to_owned())),
        }
    }
}

/// Every pack built in: the UK and US packs, and the flat test pack behind the `flat` feature (§12.7), before the core
/// has checked them.
pub fn built_in() -> Vec<Box<dyn Jurisdiction>> {
    let uk: Box<dyn Jurisdiction> = Box::new(retirecraft_juris_uk::UkPack::new());
    let us: Box<dyn Jurisdiction> = Box::new(retirecraft_juris_us::UsPack::new());
    [uk, us].into_iter().chain(flat()).collect()
}

/// This build's registry of the packs [`built_in`].
static PACKS: LazyLock<Registry> = LazyLock::new(|| Registry::new(built_in()));

#[cfg(feature = "flat")]
fn flat() -> Option<Box<dyn Jurisdiction>> {
    Some(Box::new(retirecraft_flat::FlatPack::new()))
}

#[cfg(not(feature = "flat"))]
fn flat() -> Option<Box<dyn Jurisdiction>> {
    None
}

/// Every pack this build has and can use.
pub fn packs() -> impl Iterator<Item = &'static dyn Jurisdiction> {
    PACKS.packs()
}

/// The packs this build has but refused, with why (`about` lists them).
pub fn refused() -> &'static [Refused] {
    PACKS.refused()
}

/// The usable pack with id `id`.
pub fn pack(id: &str) -> Option<&'static dyn Jurisdiction> {
    PACKS.pack(id)
}

/// The usable pack with id `id`.
///
/// # Errors
/// `pack_refused` for a pack this build has but refused, `unknown_pack` for one it does not have.
pub fn find(id: &str) -> Result<&'static dyn Jurisdiction, OpError> {
    PACKS.find(id)
}

/// The figures a run uses (§6.4): every built-in year of the pack with the user's changes from `files` applied by the
/// pack (#55), its scheduled changes, and how later years are filled (#57). The warnings are the pack's, such as a
/// change made against an older revision of a built-in year, which keeps the user's value (§8.2). Every issue's path
/// names the file it comes from, as `figures/<file>:<path in it>`.
///
/// # Errors
/// Every problem in the files: one the pack can't read, two files for one year, a file that changes a year other than
/// the one its name gives, a figure the pack doesn't have, or a year with no built-in figures.
pub fn figures(pack: &dyn Jurisdiction, files: &[FiguresFile]) -> Result<(FiguresTimeline, Vec<Warning>), Vec<Issue>> {
    let source = pack.figures();
    let mut overrides = FigureOverrides::default();
    let mut issues = Vec::new();
    // The file each year's changes come from, to name it on the issues the pack and the core find later.
    let mut file_of: BTreeMap<i32, String> = BTreeMap::new();
    for file in files {
        let name = file.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if let Some(first) = file_of.get(&file.tax_year) {
            issues.push(Issue {
                code: "figures_file_duplicate".to_owned(),
                path: located(&name, ""),
                message: format!(
                    "Two figures files change the tax year starting in {}: {first} and this one",
                    file.tax_year
                ),
                citation: None,
            });
            continue;
        }
        file_of.insert(file.tax_year, name.clone());
        match source.parse_overrides(&file.text) {
            Ok(parsed) => {
                for (year, changes) in parsed.years {
                    if year == file.tax_year {
                        overrides.years.insert(year, changes);
                    } else {
                        issues.push(Issue {
                            code: "figures_file_year".to_owned(),
                            path: located(&name, &format!("years.{year}")),
                            message: format!(
                                "A figures file changes only the tax year its name gives ({}), not {year}",
                                file.tax_year
                            ),
                            citation: None,
                        });
                    }
                }
            }
            Err(found) => {
                issues.extend(found.into_iter().map(|issue| Issue { path: located(&name, &issue.path), ..issue }))
            }
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    figures_timeline(source, &overrides).map_err(|found| {
        found
            .into_iter()
            .map(|issue| match year_of(&issue.path).and_then(|year| file_of.get(&year)) {
                Some(name) => Issue { path: located(name, &issue.path), ..issue },
                None => issue,
            })
            .collect()
    })
}

/// An issue's path inside the figures file `name`.
pub(crate) fn located(name: &str, path: &str) -> String {
    if path.is_empty() { format!("figures/{name}") } else { format!("figures/{name}:{path}") }
}

/// The tax year a path into the overrides names: `years.<year>` or `years.<year>.<figure>`.
fn year_of(path: &str) -> Option<i32> {
    path.strip_prefix("years.")?.split('.').next()?.parse().ok()
}
