---
issue: 112
title: An annuity purchase capped by the lump sum allowances raises no warning
headless: yes. The CLI and MCP results show the same missing warning.
---

When the lump sum allowance or the lump sum and death benefit allowance is short, `annuity_purchase` pays less tax-free cash than a quarter of the uncrystallised part (uk.md §3.6), and a withdrawal says so with `uk.lump_sum_allowance_reached`. `AnnuityFunding` has no `warnings` field, so a purchase says nothing. Adding one is a seam change (R22); it needs a contract-change issue.
