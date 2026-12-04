---
issue: 161
title: The Spending screen can't chart how often each tax year was cut across the simulated paths
headless: no. `monte_carlo` gives only `cut_share` (the share of paths cut at least once) and `periods_cut` (how many tax years a path was cut, at the 10th, 50th and 90th percentiles); the CLI and MCP have no per-tax-year figure either.
---

The issue asks for a chart of the spending cuts applied, on the planned path and how often across the Monte Carlo paths. The screen charts the planned path's cut in each tax year (from `explain_year`) and gives the simulated paths' cut share and the spread of tax years cut in words. A chart of the share of paths cut in each tax year needs a new field in the `monte_carlo` result, which is an ops schema change (R22) and needs a contract-change issue. The screen says that the per-year figure is not reported.
