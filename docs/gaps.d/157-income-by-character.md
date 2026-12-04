---
issue: 157
title: The Tax year inspector shows income by stream, not by character and person
headless: no. `explain_year` gives the same income by stream over the CLI and MCP, and no character or person there either.
---

docs/07 §11.2 asks the Tax year inspector for the year's income by character and person. `explain_year` gives the income of each stream by its id and name, and the total, but not each stream's character or whose income it is, and not the income the pack derives from accounts (such as interest). The core holds this per period as its `IncomeBreakdown` (by person, then character). The inspector shows the streams and says that income by character and person is not shown.

Showing it needs `explain_year` to give the breakdown, as `{person, character, amount}` rows. That changes the ops result schema (R22), so it waits on the contract change in #200.
