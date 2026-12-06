---
issue: 307
title: A content-wide table column cuts its numbers short when they are tabular
headless: no. Only the desktop window draws tables; the CLI and the MCP server print rows as text.
---

A `numeric()` column of a craft-ui table paints its cells in tabular figures (`ListRow::cell_run` sets `span.tabular`), but the row reports each text cell's width laid out in proportional figures (`ListRow::report_cell_widths` in `list/row/show.rs`). A `ColumnWidth::Content` column is sized from that report, so its widest numbers are painted wider than the column and are cut with "…": the Figures table showed "2026/…" and amounts such as "£125,1…" this way.

Until craft-ui measures what it paints, RetireCraft's content-wide columns (`Widths::Amounts` and `Widths::Text` in `crates/ui-egui/src/chart.rs`) end-align without tabular figures (`ColumnAlign::End`), so their digits are proportional. Once craft-ui is fixed they can go back to `numeric()`. The lead raises it with craft-libs.
