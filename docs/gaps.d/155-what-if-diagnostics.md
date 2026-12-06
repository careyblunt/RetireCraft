---
issue: 155
title: In the what-if mode, Uncertainty shows no depletion histogram or failures
headless: no gap since #189. `what_if` with `include: ["diagnostics"]` gives the depletion diagnostics that `monte_carlo` gives, for the CLI and MCP; the GUI does not show them yet.
---

In the what-if mode the Uncertainty screen shows the what-if's success rate and its spread at key ages, and says that the depletion histogram and the early and late failures are not shown. `what_if` returns a projection's output, which has no diagnostics; adding them would change its schema (R22) and needs a contract-change issue. The screen shows none rather than the household's as saved.

- Since #189 ops gives the part: `what_if` with `include: ["diagnostics"]` returns the edited copy's depletion histogram and early and late failures, for the CLI and MCP. The Uncertainty screen follows in the #189 UI change, which removes this file.
