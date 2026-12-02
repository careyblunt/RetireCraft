//! The flat pack's sample household (`fixtures/households/flat-sample.yaml`): invented, and labelled as a sample
//! wherever it is shown. Screenshot mode draws it (docs/07 §11.6), and the window shows it until a household is chosen.

use std::path::Path;

use retirecraft_core::model::household::Household;

use crate::error::OpError;

/// The sample's file, built in.
const TEXT: &str = include_str!("../../../fixtures/households/flat-sample.yaml");

/// The sample household's id.
pub const ID: &str = "flat-sample";

/// The sample's one scenario.
pub const SCENARIO: &str = "base";

/// The sample household, read as the store reads a file.
///
/// # Errors
/// The built-in file does not read as a household; a test keeps it readable.
pub fn household() -> Result<Household, OpError> {
    Ok(retirecraft_store::format::decode(TEXT, Path::new("flat-sample.yaml"))?.household)
}
