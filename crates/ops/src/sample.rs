//! The sample households built into the app (docs/07 §11.2, "Try a sample household"): invented, and labelled as
//! samples wherever they are shown. [`SAMPLES`] is the registry `create_sample` and `list_households` read, so a new
//! sample is one more entry there and neither operation changes.
//!
//! The flat pack's sample (`fixtures/households/flat-sample.yaml`) is in the registry while the flat pack is built in.
//! Screenshot mode draws it (§11.6), and the window shows it until a household is chosen.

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
];

/// The sample with id `id`.
pub fn sample(id: &str) -> Option<&'static Sample> {
    SAMPLES.iter().find(|s| s.id == id)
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
