//! Identifiers (docs/07 §5). Every id is a string, so household files stay readable and a pack
//! can namespace its own codes (`"<pack>.<name>"`). Seam-owned: no later issue changes this file.

/// A household (§5.2).
pub type HouseholdId = String;
/// A scenario of a household (§5.3).
pub type ScenarioId = String;
/// One of the household's one or two planners (§5.2).
pub type PersonId = String;
/// A dependant (§5.8).
pub type DependantId = String;
/// An account (§5.2).
pub type AccountId = String;
/// A cash-flow stream (§5.4).
pub type StreamId = String;
/// A recurring or one-time contribution on an account policy (§5.3).
pub type ContributionId = String;
/// An event (§5.9).
pub type EventId = String;
/// A debt (§5.7).
pub type LiabilityId = String;
/// A property (§5.7).
pub type PropertyId = String;
/// An entitlement held by a person (§5.5).
pub type EntitlementId = String;
/// A drawdown phase (§7.4).
pub type PhaseId = String;
/// A pack-namespaced account kind, such as `"<pack>.<kind>"` (§5.2).
pub type KindId = String;
/// A pack-namespaced entitlement kind (§5.5).
pub type EntitlementKindId = String;
/// A pack-namespaced fill target (§7.4).
pub type TargetId = String;
/// A pack-namespaced milestone code (§5.4, §5.9). Data, like a [`KindId`], so the core names no
/// country (P2).
pub type MilestoneCode = String;
/// A region the pack lists (§6.1), such as a state or a nation within a country.
pub type RegionId = String;
/// An ISO 4217 currency code (§5.2). The core holds the code only; formatting is
/// `retirecraft-money`'s (§12.4), which the core does not depend on (R1).
pub type CurrencyCode = String;
