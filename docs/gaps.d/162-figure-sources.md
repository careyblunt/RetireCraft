---
issue: 162
title: The Figures screen can't say which source gives each figure
headless: no. `get_figures` gives each tax year's sources as one list, with nothing that ties a source to a figure, for the CLI and MCP as for the GUI.
---

Each row of the Figures screen says whether its value is built in (with the year's revision) or the user's change (with the built-in value), and the year's sources are listed under the table. A source for each figure would need `get_figures` to give one, a schema change (R22) that needs a contract-change issue. The UK pack names the figure in each citation's section, but that is the pack's own wording, not the contract, so the screen does not read it.
