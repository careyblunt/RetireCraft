---
issue: 90
title: A long run can't be cancelled over MCP
headless: yes. This gap is in the headless interface itself: an agent cannot stop a long run it started over MCP. The desktop app can cancel one.
---

`monte_carlo`, `backtest`, `compare` and `sustainable_spending` can be cancelled through `RunControl`, but the MCP server answers one call at a time and does not take MCP's `notifications/cancelled`, so a run it has started goes on to the end. Their tool descriptions say so in place of "Can be cancelled.". An agent that needs a shorter run asks for fewer `paths`.
