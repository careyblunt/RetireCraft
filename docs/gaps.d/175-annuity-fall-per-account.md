---
issue: 175
title: UK pack: how far a price-linked annuity can fall is one setting per pension account
headless: yes. The CLI and MCP read and write the same account policy field, `annuity_fall`, and their results carry the same `uk.annuity_fall_not_entered` warning.
---

- Whether a price-linked annuity triggers the MPAA turns on how far its contract lets it fall (uk.md §3.6). The pack reads this from the pension account's `annuity_fall`, so all the annuities bought from one account share it: an RPI-linked and a CPI-linked annuity from the same pot can't be told apart.
- Per-annuity facts would need `AnnuityEvent.pack`, a change to a core type (a contract change under R22). The Orchestrator ruled (on #175) to keep the setting per account for 1.0.
