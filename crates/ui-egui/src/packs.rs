//! The packs the window offers (#164). The first tester build is UK-only: the window offers the UK pack and the flat
//! test pack, whose sample it shows, and no other. Start lists only the samples of an offered pack, and the window
//! refuses, with a message, to open a household of any other pack. The CLI and the MCP server are not limited: they
//! offer every pack `retirecraft-ops` has.
//!
//! The limit is a build feature, not a setting, so a tester cannot lift it: a build with the `all-packs` feature offers
//! every pack. Pack ids are compared as `retirecraft-ops` reports them, on a sample or a household (R1).

/// The packs a build without `all-packs` offers.
const TESTER_PACKS: &[&str] = &["uk", "flat"];

/// Whether the window offers the pack with id `id`: its samples on Start, and its households to open.
pub fn offered(id: &str) -> bool {
    cfg!(feature = "all-packs") || TESTER_PACKS.contains(&id)
}
