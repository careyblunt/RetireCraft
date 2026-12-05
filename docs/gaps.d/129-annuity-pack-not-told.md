---
issue: 129
title: The pack is not told which annuity is bought
headless: no. The pack's approximation is the same for the GUI, the CLI and MCP.
---

- `Rules::annuity_purchase` isn't told which annuity is being bought. The core does apply each annuity's own escalation, so the income rises as set. Only a rule that depends on the annuity bought is decided from the pension account's settings and its other purchases instead. The Income screen says so on each purchase. This gap closes once #129 lands.
