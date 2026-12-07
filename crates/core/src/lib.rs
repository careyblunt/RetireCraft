//! RetireCraft's engine (docs/07 §4, §5–§7).
//!
//! This crate holds the household model, the fiscal-year period grid, the period pipeline, the
//! gross-up solver, phased drawdown, Monte Carlo and the traits a jurisdiction pack implements.
//! It depends on no other RetireCraft crate and names no country (P2, R1): everything that
//! depends on the law comes through [`Jurisdiction`] and [`Rules`], and pack-specific facts and
//! decisions travel as [`PackData`]. A test in `tests/it/neutrality.rs` scans this crate's source
//! for country terms (§14.6).
//!
//! **Seams.** The public types and traits here are the contract the parallel M1 work builds on.
//! They change only through an approved contract-change issue (R22, §16.3). Each module names the
//! issue that brings its behaviour.
//!
//! Money is `f64` throughout and is never rounded here (P8).
#![warn(missing_docs)]

pub mod debt;
pub mod drawdown;
pub mod figures;
pub mod grid;
pub mod historical;
pub mod income;
pub mod issue;
pub mod juris;
pub mod model;
pub mod monte_carlo;
pub mod pack_data;
pub mod property;
pub mod returns;
pub mod schema;
pub mod sim;
pub mod solve;
pub mod spending;
pub mod time;
pub mod timeline;
pub mod validation;
pub mod warning_text;

pub use debt::{DebtObservation, Liability, LiabilityKind, RateStep, Repayment};
pub use figures::{
    Citation, CitedDefault, DefaultAssumptions, DefaultSource, FigureId, FigureIndexing, FigureInfo, FigureOverrides,
    FigureUnit, FigureValue, Figures, FiguresSource, FiguresTimeline, LaterYears, LifeExpectancyDefault,
    ScheduledChange, figures_timeline,
};
pub use grid::Period;
pub use income::{Character, IncomeBreakdown, Margin, TaxLine, TaxResult};
pub use issue::{Issue, Warning};
pub use juris::{
    Access, AccountView, AnnuityFunding, ContributionRequest, ContributionResult, ConversionSpec, EntitlementLump,
    EntitlementOutput, Growth, IncomeParts, Jurisdiction, Label, LabelArg, Milestone, MilestoneChange, PeriodCtx,
    PeriodEnd, PropertySale, RegionSpec, Rules, StateLine, Succession, SurvivorChanges, TargetScope, TargetSpec,
};
pub use model::ids::{
    AccountId, ContributionId, CurrencyCode, DependantId, EntitlementId, EntitlementKindId, EventId, HouseholdId,
    KindId, LiabilityId, MilestoneCode, PersonId, PhaseId, PropertyId, RegionId, ScenarioId, StreamId, TargetId,
};
pub use pack_data::{PackData, PackEffects, PackState};
pub use property::{Property, PropertyUse, ValueObservation};
pub use returns::ReturnModel;
pub use schema::{ChoiceSpec, CmpOp, Condition, EntitlementSpec, FieldSet, FieldSpec, FieldType, FieldValue, KindSpec};
pub use time::{Date, FiscalYear, YearMonth};
pub use warning_text::{CORE_WARNING_TEXTS, TextArg, WarningText};

/// The engine version a [`sim::projection::Projection`] carries (docs/07 §8.4). It is separate
/// from the app's version and is raised only when a change can alter results.
pub const ENGINE_VERSION: &str = "0.1.0";
