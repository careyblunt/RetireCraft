---
issue: 158
title: What the Timeline doesn't show or do yet
headless: yes. `list_timeline` and `list_milestones` give every dated entry, `project --json` the first shortfall, and `update_event` moves an event. Only the screen lacks these.
---

- **Dragging an event** on the timeline to change its date, and rerunning the projection, is not built: the timeline paints only, and craft-ui counts raw pointer handling around its runtime as a bypass (see gap 34, the chart pointer readout). An event's dates are changed in the event editor. The screen says so.
- **The first shortfall** after a projection is not marked on the timeline. The screen says so; the Uncertainty screen shows when the simulated paths first fall short.
- **Entry names are not painted** on the chart (#141): each entry is named by the readout under it, the table and the chart's summary. The screen says so.
- **Selecting an entry** is by the readout slider only; clicking an entry on the chart does nothing, as with every chart (gap 34).
- **Entries before the plan's start**, such as a milestone already reached, are left off the timeline and listed in words above it.
- **Annuity purchases and moves** are named by their place in the scenario's list ("Annuity purchase 1", "Move 1"), since the screen does not read the scenario's annuities and moves yet.
