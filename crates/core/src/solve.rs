//! The gross-up solver: how much to withdraw to meet a period's need after tax (docs/07 §6.3,
//! §7.1 step 9, §7.2). Ported from eelozano's `solve` / `gross_up` fixed-point solver with its
//! bisection fallback, which tolerates tapers.
//!
//! Issue #31 owns this file. Each trial starts from a scratch copy of pack state as it stood when
//! settle began, calls `characterise` for each withdrawal in a fixed order (the drawdown order,
//! then account id) applying each result's effects to the copy, then calls `tax` with the copy.
//! Only the final trial's copy is kept (C1, §6.1 "State within a period").
