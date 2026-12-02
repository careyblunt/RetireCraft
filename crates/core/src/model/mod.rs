//! The household model: facts on the [`household::Household`], decisions on the
//! [`household::Scenario`], and the flat [`plan::Plan`] that `compose` makes from the two (docs/07
//! §5, P3).

pub mod account;
pub mod assumptions;
pub mod dependant;
pub mod drawdown;
pub mod event;
pub mod household;
pub mod ids;
pub mod person;
pub mod plan;
pub mod policy;
pub mod price_level;
pub mod stream;
