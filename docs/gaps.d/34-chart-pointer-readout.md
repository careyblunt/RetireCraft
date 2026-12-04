---
issue: 34
title: The fan chart and the depletion histogram have no pointer readout
headless: yes. The charts are GUI only; `project --json` carries every value the fan draws, and the `monte_carlo` operation's diagnostics every count the histogram draws.
---

The slider under each chart (the Overview's "Tax year", Uncertainty's "Tax year of the first shortfall") moves the marker and speaks each point's values, by keyboard and to a screen reader. Hovering or clicking the chart itself does nothing: the charts only paint (they may depend on egui and craft-theme only, docs/07 §4.2), and craft-ui counts raw pointer handling around its runtime as a bypass. A pointer readout needs a craft-ui chart component or a sensing wrapper that the charts can sit in.

Since #157 the charts the screens draw through `series_chart` (Accounts, Home and debts, Cash flow) take a click: it moves the slider to the period clicked, and on Cash flow it opens the Tax year inspector on that year. The click is read from the pointer over the picture, which senses hover only, so no widget is added and craft-ui's bypass check finds nothing. Hovering still gives no readout.
