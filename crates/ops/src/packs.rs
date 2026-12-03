//! The pack registry (docs/07 §4.2): `ops` is the only crate that knows every pack.

use std::sync::LazyLock;

use retirecraft_core::{FigureOverrides, FiguresTimeline, Issue, Jurisdiction, Warning, figures_timeline};
use retirecraft_store::FiguresFile;

/// Every pack this build has. Until M2 the flat test pack is the only one, behind the `flat` feature (§12.7).
static PACKS: LazyLock<Vec<Box<dyn Jurisdiction>>> = LazyLock::new(|| flat().into_iter().collect());

#[cfg(feature = "flat")]
fn flat() -> Option<Box<dyn Jurisdiction>> {
    Some(Box::new(retirecraft_flat::FlatPack::new()))
}

#[cfg(not(feature = "flat"))]
fn flat() -> Option<Box<dyn Jurisdiction>> {
    None
}

/// Every pack this build has.
pub fn packs() -> impl Iterator<Item = &'static dyn Jurisdiction> {
    PACKS.iter().map(|pack| pack.as_ref())
}

/// The pack with id `id`.
pub fn pack(id: &str) -> Option<&'static dyn Jurisdiction> {
    packs().find(|pack| pack.id() == id)
}

/// The figures a run uses (§6.4): every built-in year of the pack with the user's changes from `files` applied by the
/// pack (#55), its scheduled changes, and how later years are filled (#57). The warnings are the pack's, such as a
/// change made against an older revision of a built-in year, which keeps the user's value (§8.2).
///
/// # Errors
/// Every problem in the files: one the pack can't read, a file that changes a year other than the one its name gives,
/// a figure the pack doesn't have, or a year with no built-in figures.
pub fn figures(pack: &dyn Jurisdiction, files: &[FiguresFile]) -> Result<(FiguresTimeline, Vec<Warning>), Vec<Issue>> {
    let source = pack.figures();
    let mut overrides = FigureOverrides::default();
    let mut issues = Vec::new();
    for file in files {
        let name = file.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let at =
            |path: &str| if path.is_empty() { format!("figures/{name}") } else { format!("figures/{name}:{path}") };
        match source.parse_overrides(&file.text) {
            Ok(parsed) => {
                for (year, changes) in parsed.years {
                    if year == file.tax_year {
                        overrides.years.insert(year, changes);
                    } else {
                        issues.push(Issue {
                            code: "figures_file_year".to_owned(),
                            path: at(&format!("years.{year}")),
                            message: format!(
                                "A figures file changes only the tax year its name gives ({}), not {year}",
                                file.tax_year
                            ),
                            citation: None,
                        });
                    }
                }
            }
            Err(found) => issues.extend(found.into_iter().map(|issue| Issue { path: at(&issue.path), ..issue })),
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    figures_timeline(source, &overrides)
}
