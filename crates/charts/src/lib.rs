//! `retirecraft-charts`: chart widgets on egui, drawn in craft-theme's tokens (docs/07 §11.4).
//!
//! craft-libs has no charting crate, so RetireCraft keeps its own. It depends on egui and craft-theme only (§4.2), so
//! it can be offered to craft-libs unchanged. At this stage it has one chart, the [`Fan`].
//!
//! A chart here paints and lays out; it has no focus, keys or accessibility node of its own. The app shows it inside a
//! craft-ui component that owns those, with the words the app translates.
#![warn(missing_docs)]

pub mod fan;
pub mod ticks;

pub use fan::{Band, Fan, FanLayout, FanStyle, LINE_CONTRAST, TEXT_CONTRAST, backdrops, least_contrast};
pub use ticks::nice_ticks;
