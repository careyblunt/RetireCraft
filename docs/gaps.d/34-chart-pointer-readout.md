---
issue: 34
title: The fan chart has no pointer readout
headless: yes. The chart is GUI only; `project --json` carries every value it draws.
---

The year slider under the chart moves the marker and speaks each year's values, by keyboard and to a screen reader. Hovering or clicking the chart itself does nothing: the chart only paints (it may depend on egui and craft-theme only, docs/07 §4.2), and craft-ui counts raw pointer handling around its runtime as a bypass. A pointer readout needs a craft-ui chart component or a sensing wrapper that the chart can sit in.
