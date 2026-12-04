---
issue: 155
title: In the what-if mode, the Overview's key dates and assumptions card show less
headless: no. `list_timeline`, `list_milestones` and `get_household` read the household as saved, for the CLI and MCP too; `what_if` gives a projection's output only.
---

- In the what-if mode the Overview shows the what-if's gauge, fan, warnings and first shortfall, but leaves out the dates read from the household's timeline and the pack's milestones, with a line saying so: those operations read the household as saved, not the copy with the held edits.
- The assumptions card shows the scenario's assumptions as saved, with a line saying so, since a held edit may change them.
- Reading the timeline and milestones of the copy would need `what_if` to give them, a schema change (R22).
