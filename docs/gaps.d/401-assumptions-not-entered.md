---
issue: 401
title: No control in the window enters an assumption that is not entered
headless: yes. `set_assumptions` (the CLI's `scenario set-assumptions`, `call` and MCP) sets inflation, any tier's mean or spread and the correlation, including one that is not entered, and records it as the user's own (or as the pack's cited default again, when it is changed to exactly that, #401 part 2).
---

- The window's only control over the assumptions is the what-if slider that moves the mean returns against those saved. It moves each mean that is entered; a mean that is not entered stays not entered.
- So in the window, inflation, a mean, a spread or the correlation that is not entered can't yet be entered. That waits for an assumptions editor: the Create form (#391) and the screens that follow it.
- Until then, a run that needs one is refused, and the window says which assumption is missing and which run needs it. "Assumptions used" says "Not entered" for each one.
