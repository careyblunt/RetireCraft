---
issue: 157
title: The Tax year inspector shows no bands used and remaining
headless: no. `explain_year` gives the same tax lines and margins over the CLI and MCP, and no band sizes there either.
---

docs/07 §11.2 asks the Tax year inspector for the bands used and remaining, as a horizontal band bar (`retirecraft-charts` has the `BandBar` widget). `explain_year` gives each tax line's label, person, amount charged on and tax, and each person's marginal rate and next threshold. It does not give the size of the band a line fills, or which lines are bands at all, so the remaining part of each band can't be worked out without the screen knowing a pack's rules (P2). The inspector says that the bands are not shown and points to the lines' "Charged on" and the next threshold.

Showing them needs `explain_year` to give, for each person, the pack's bands with their start, their end (or none) and the amount in them. That changes the ops result schema and the core's `TaxResult` (R22), so it waits on the contract change in #200.

`explain_year`'s `pack_state` lines, such as an allowance remaining, are not shown either: their values carry no unit, and some are money and some are shares, so the screen can't write them honestly. A unit on each line would be part of the same contract change.
