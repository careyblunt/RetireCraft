---
issue: 608
title: Tax on pay is not taken off in a projection
headless: yes. The run's warnings carry `uk.pay_tax_not_modelled` or `us.pay_tax_not_modelled`, with their text, through `project`, `explain_year`, the CLI and the MCP server.
---

A projection does not take National Insurance (UK) or Social Security and Medicare tax (US) off pay, so take-home pay in working years is overstated. Each pack raises one warning once a run when anyone in the plan has pay (an earnings stream, or an event's earnings flow or lump sum of income), and Results' assumptions and Cash and tax say it too. Modelling the tax is #609.
