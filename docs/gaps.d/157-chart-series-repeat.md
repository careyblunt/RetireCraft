---
issue: 157
title: A stacked chart with many series repeats a fill and a pattern
headless: yes. The amounts are the same in the chart's table, in its slider's readout and over the CLI and MCP (`explain_year`).
---

`retirecraft-charts` gives series `i` its fill and its pattern from two lists that are the same length, so after the last entry both start again together, and series `i` and `i + n` look the same. The England sample's Cash flow chart has ten series (seven income streams, withdrawals, spending and tax), so spending is drawn as the first income stream is, and tax as the second. Spending and tax are drawn below zero and the streams above, and the legend names each, so the chart can still be read; but two series that look the same break "colour is never the only signal" (docs/07 §11.4) for a chart with more series and the same sign.

The fix is in `retirecraft-charts` (`ChartStyle::fill` and `ChartStyle::pattern`), for example lists of lengths with no common factor, as the line charts' dashes and markers already do. It is tracked in #201.
