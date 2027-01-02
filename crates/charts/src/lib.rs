//! `retirecraft-charts`: chart widgets on egui, drawn in craft-theme's tokens (docs/07 §11.4).
//!
//! craft-libs has no charting crate, so RetireCraft keeps its own. It depends on egui and craft-theme only (§4.2), so
//! it can be offered to craft-libs unchanged: its types are generic, with no money, country or RetireCraft terms. The
//! charts are the [`Fan`], [`StackedArea`], [`StackedBar`], [`Line`], [`Paths`] (many thin paths, one of them read in full), [`Histogram`], [`BandBar`] (a horizontal bar of
//! tiers, such as tax bands, filled as far as an amount reaches) and [`Timeline`]. The series charts (stacked area,
//! stacked bar, line) take optional marks besides ([`marks`]): a line over the stacks, a divider between recorded and
//! projected periods, labelled marks at a period, stages that span periods, rows such as ages under the axis, and
//! periods spaced by date rather than evenly.
//!
//! A chart here paints and lays out; it has no focus, keys or accessibility node of its own. The app shows it inside a
//! craft-ui component that owns those, with the words the app translates. To serve that component each chart gives
//! back:
//! - a layout that maps a period (or tier, or time) to an x and back, for keyboard and pointer readouts;
//! - the values at a period, a table of all of them and a summary in numbers (no sentences: the chart has no
//!   translation, so the app writes the words from the numbers).
//!
//! Every colour, stroke width, size and font comes from theme tokens ([`ChartStyle`]). Series differ by pattern, dash
//! or marker shape as well as colour, and a legend names them; the caller may turn fill patterns off
//! ([`ChartStyle::with_patterns`]). Input that is empty, has one point, or holds NaN or
//! infinite values draws without panicking: such values count as missing ([`drawable`]).
#![warn(missing_docs)]

pub mod band_bar;
pub mod data;
pub mod fan;
pub mod frame;
pub mod histogram;
pub mod line;
pub mod marks;
pub mod paths;
pub mod stacked;
pub mod style;
pub mod ticks;
pub mod timeline;

pub use band_bar::{BandBar, BandBarLayout, BandBarSummary, Tier, TierReading};
pub use data::{DataTable, Extreme, Readout, Series, SeriesSummary, SeriesValue, Stats, Summary, TableRow};
pub use fan::{
    Band, BandSummary, BandValues, Fan, FanColours, FanReadout, FanSummary, FanTable, LINE_CONTRAST, TEXT_CONTRAST,
    backdrops, least_contrast,
};
pub use frame::{LegendSwatch, PlotLayout, paint_swatch, swatch_size};
pub use histogram::{Bin, Binned, Histogram, HistogramSummary, bin_values};
pub use line::Line;
pub use marks::{AxisRow, Divider, EventMark, MoreMarks, Overlay, Overline, Stage};
pub use paths::{PathColours, PathLine, PathStroke, Paths};
pub use stacked::{Slice, StackedArea, StackedBar, column_span, columns, stack_at};
pub use style::{ChartStyle, Dash, Marker, Palette, Pattern, accent_tones, drawable, fill_backdrops, paint_bar};
pub use ticks::nice_ticks;
pub use timeline::{Entry, Item, LabelPlace, Row, RowSummary, Timeline, TimelineLayout, TimelineSummary};
