//! The pack registry (docs/07 §4.2): `ops` is the only crate that knows every pack.

use std::sync::LazyLock;

use retirecraft_core::{FiguresTimeline, Jurisdiction};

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

/// The figures a run uses: every built-in year of the pack, with its scheduled changes. The user's figures files come
/// with the figures operations (M2), so nothing is edited yet.
pub fn built_in_figures(pack: &dyn Jurisdiction) -> FiguresTimeline {
    let source = pack.figures();
    let known = source.built_in_years().iter().filter_map(|year| source.built_in(*year).map(|f| (*year, f))).collect();
    FiguresTimeline { known, scheduled: source.scheduled().to_vec(), edited: false }
}
