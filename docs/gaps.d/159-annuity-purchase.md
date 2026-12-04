---
issue: 203
title: An annuity purchase's pot and income bought are not reported, and the pack is not told which annuity it prices
headless: no. No operation reports what a purchase did, so neither the GUI nor the CLI nor MCP can show it. The pack's approximation (#129) is the same for every caller.
---

- docs/07 §11.2 asks the Income screen for the pot before and after each annuity purchase and the income it buys. The projection works these out (`crates/core/src/sim/period.rs`), but neither `project` nor `explain_year` reports them. The screen shows the pot's latest recorded balance and says that the rest is not shown yet. Reporting them is an addition to an ops result schema (R22), asked for in the contract-change issue #203.
- `Rules::annuity_purchase` isn't told which annuity it prices (#129). Rules that turn on the annuity bought, such as how its income rises, use the pension account's settings instead. The screen says so on each purchase. It goes once #129 lands.
- Annuity purchases are edited in a small form on the Income screen. The general event editor (#158) does not edit them.
