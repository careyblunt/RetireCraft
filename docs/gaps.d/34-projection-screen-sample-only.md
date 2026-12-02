---
issue: 34
title: The projection screen shows the sample household only, and saves nothing
headless: no. The CLI and MCP take any household id from the data folder; the gap is the GUI's.
---

The desktop app's projection screen shows the flat pack's sample household, held in memory. It can't open a household from the data folder, choose a scenario, or save an edited value: an edit is a draft passed to `project` as its `scenario_pack`. Choosing households and saving edits need the household operations (`list_households`, `set_*`, `what_if`) of docs/07 §9.2, due in M2. Pack fields that are choices, dates, text or groups show a line saying they can't be changed on the screen yet; the flat pack has none.
