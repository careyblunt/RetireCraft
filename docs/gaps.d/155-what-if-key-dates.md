---
issue: 155
title: In the what-if mode, the Overview's key dates and assumptions card show less
headless: no gap since #189. `what_if` with `include: ["timeline", "milestones", "assumptions"]` gives them for the edited copy, for the CLI and MCP; the GUI does not show them yet.
---

- In the what-if mode the Overview shows the what-if's gauge, fan, warnings and first shortfall, but leaves out the dates read from the household's timeline and the pack's milestones, with a line saying so: those operations read the household as saved, not the copy with the held edits.
- The assumptions card shows the scenario's assumptions as saved, with a line saying so, since a held edit may change them.
- Reading the timeline and milestones of the copy would need `what_if` to give them, a schema change (R22).
- Since #189 ops gives the parts: `what_if` with `include: ["timeline", "milestones", "assumptions"]` returns the edited copy's timeline, milestones and assumptions, for the CLI and MCP. The Overview follows in the #189 UI change, which removes this file.
