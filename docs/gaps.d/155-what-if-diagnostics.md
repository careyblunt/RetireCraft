---
issue: 155
title: In the what-if mode, Uncertainty shows no depletion histogram or failures
headless: no. `what_if` gives the simulated paths' success rate and bands but not the depletion diagnostics that `monte_carlo` gives, for the CLI and MCP as for the GUI.
---

In the what-if mode the Uncertainty screen shows the what-if's success rate and its spread at key ages, and says that the depletion histogram and the early and late failures are not shown. `what_if` returns a projection's output, which has no diagnostics; adding them would change its schema (R22) and needs a contract-change issue. The screen shows none rather than the household's as saved.
