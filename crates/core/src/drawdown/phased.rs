//! The phased drawdown waterfall, ported from eelozano's `strategies/phased.rs` with its
//! country-specific parts removed (docs/07 §7.2, §7.4). Fill-to-target is generic: the core asks
//! the pack how far a target is (`Rules::target_room`). Issue #31 owns this file.
