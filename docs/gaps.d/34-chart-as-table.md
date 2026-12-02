---
issue: 34
title: The projection screen has no "show as table" view of the chart
headless: yes. `project --json` carries every value the chart draws, and the CLI prints the year-by-year table.
---

docs/07 §11.4 gives every chart a toggle that shows its data as a table. The projection screen has the chart, the year slider that speaks each year's values, and the chart's name in words, but no table toggle yet. It needs a craft-ui table that a screen reader can walk by row and column; it comes with the projection screen's next round.
