//! The sample households built into the app (docs/07 §11.2, "Open a sample household"): invented, and labelled as
//! samples wherever they are shown. [`SAMPLES`] is the registry `create_sample` and `list_households` read, so a new
//! sample is one more entry there and neither operation changes.
//!
//! The flat pack's sample (`fixtures/households/flat-sample.yaml`) is in the registry while the flat pack is built in.
//! Screenshot mode draws it (§11.6), and the window shows it until a household is chosen.
//!
//! The two UK samples (#163) are always in the registry, because the UK pack is always built in. They are
//! `fixtures/households/uk-england-couple.yaml` and `uk-scotland-single.yaml`: invented demo households, written for
//! this repository (AGENTS.md rule 24; `ATTRIBUTION.md` has their rows). Every person, balance and forecast in them is
//! made up. No tax figure is in them: the UK pack's built-in figures supply every rate, band and allowance.
//!
//! The two US samples (#552) are in the registry too, because the US pack is built into this crate; the window offers
//! them only where it offers the US pack (#164). They are `fixtures/households/us-illinois-couple.yaml` and
//! `us-texas-single.yaml`, invented and written for this repository in the same way, with `ATTRIBUTION.md` rows.

use std::path::Path;

use retirecraft_core::model::household::Household;

use crate::error::OpError;

/// One sample household built into the app.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Its id: what `create_sample` takes, and the id the household gets in the data folder unless that is taken.
    pub id: &'static str,
    /// The pack it plans under.
    pub pack: &'static str,
    /// Its file, built in.
    text: &'static str,
}

impl Sample {
    /// The sample household, read as the store reads a file.
    ///
    /// # Errors
    /// The built-in file does not read as a household; a test keeps each one readable.
    pub fn household(&self) -> Result<Household, OpError> {
        let file = format!("{}.yaml", self.id);
        Ok(retirecraft_store::format::decode(self.text, Path::new(&file))?.household)
    }
}

/// Every sample this build has, each under a pack it has.
pub const SAMPLES: &[Sample] = &[
    #[cfg(feature = "flat")]
    Sample { id: ID, pack: "flat", text: include_str!("../../../fixtures/households/flat-sample.yaml") },
    Sample {
        id: UK_ENGLAND_COUPLE,
        pack: "uk",
        text: include_str!("../../../fixtures/households/uk-england-couple.yaml"),
    },
    Sample {
        id: UK_SCOTLAND_SINGLE,
        pack: "uk",
        text: include_str!("../../../fixtures/households/uk-scotland-single.yaml"),
    },
    Sample {
        id: US_ILLINOIS_COUPLE,
        pack: "us",
        text: include_str!("../../../fixtures/households/us-illinois-couple.yaml"),
    },
    Sample { id: US_TEXAS_SINGLE, pack: "us", text: include_str!("../../../fixtures/households/us-texas-single.yaml") },
];

/// The England sample's id: a couple near retirement, with a scenario that retires at 60 and one at 67.
pub const UK_ENGLAND_COUPLE: &str = "uk-england-couple";

/// The Scotland sample's id: one Scottish taxpayer.
pub const UK_SCOTLAND_SINGLE: &str = "uk-scotland-single";

/// The Illinois sample's id: a married couple filing jointly, in a state with an income tax.
pub const US_ILLINOIS_COUPLE: &str = "us-illinois-couple";

/// The Texas sample's id: one person filing single, in a state with no income tax.
pub const US_TEXAS_SINGLE: &str = "us-texas-single";

/// The sample with id `id`.
pub fn sample(id: &str) -> Option<&'static Sample> {
    SAMPLES.iter().find(|s| s.id == id)
}

/// The household of the sample with id `id`, read as the store reads a file.
///
/// # Errors
/// No sample has that id in this build, or its built-in file does not read as a household.
pub fn household_of(id: &str) -> Result<Household, OpError> {
    let known = || SAMPLES.iter().map(|s| s.id).collect::<Vec<_>>().join(", ");
    sample(id).ok_or_else(|| OpError::UnknownSample { sample: id.to_owned(), known: known() })?.household()
}

/// The flat sample household's id.
#[cfg(feature = "flat")]
pub const ID: &str = "flat-sample";

/// The flat sample's one scenario.
#[cfg(feature = "flat")]
pub const SCENARIO: &str = "base";

/// The flat sample household, read as the store reads a file.
///
/// # Errors
/// The built-in file does not read as a household; a test keeps it readable.
#[cfg(feature = "flat")]
pub fn household() -> Result<Household, OpError> {
    sample(ID).ok_or_else(|| OpError::Internal("the flat sample is not in the registry".to_owned()))?.household()
}
