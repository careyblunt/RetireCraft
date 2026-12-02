//! The pack registry (docs/07 §4.2): `ops` is the only crate that knows every pack.

use std::sync::LazyLock;

use retirecraft_core::{FiguresTimeline, Jurisdiction};
use serde::{Deserialize, Serialize};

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

/// How a pack fills the tax years after its last one with published figures (§6.4, R18).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaterYears {
    /// The last known year's figures, indexed for inflation: the rule of §6.4.
    Indexed,
    /// The last known year's figures, unchanged.
    Held,
}

/// The rule `pack` uses for tax years after its last known one. The core's seam does not carry it yet, so it is
/// kept here, where every pack is known; a pack whose rules hold figures flat is listed.
pub fn later_years(pack: &dyn Jurisdiction) -> LaterYears {
    if holds_figures(pack.id()) { LaterYears::Held } else { LaterYears::Indexed }
}

/// The flat test pack holds its last known zero-rate band for every later year (`FlatRules::band`).
#[cfg(feature = "flat")]
fn holds_figures(id: &str) -> bool {
    id == retirecraft_flat::PACK_ID
}

#[cfg(not(feature = "flat"))]
fn holds_figures(_id: &str) -> bool {
    false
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
