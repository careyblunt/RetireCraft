---
issue: 161
title: What the Spending screen can't change yet
headless: yes. `sustainable_spending` takes `band` from retirecraft-cli and over MCP, and `set_spending_rule` takes a whole rule, `until` included. Only the screen lacks the controls.
---

- The sustainable spending search uses the default band of shares beside the chosen one. The chosen share, the spending scaled and the paths are settings on the screen; the band's shares are not. The screen says so.
- A guardrail that measures the withdrawal rate can stop at a boundary (`until`). The "Set the spending rule" task (#502) shows the boundary in words and keeps it through a switch of measure and back, but can't set or change it. It says so. A rule saved under the portfolio against the plan has no end, so it drops the boundary; the task says so as soon as the measure is switched, before anything is saved.
- An expense's start or end set as months before a death, a pack milestone, a debt cleared or an event is shown in words and can't be changed to another such date on the Spending screen. The Income screen offers them (#297).
