---
issue: 457
title: The focus returns to the household's row, not to its Change part, when the task closes
headless: no gap. It is the keyboard focus in the GUI; the CLI and MCP change people through the same operations and have no focus.
---

- A row's trailing parts have no id the app can give the focus to (CL-32 in docs/craft-libs-requests.md), so when "Change the household" closes, the focus goes back to the open household's row on Start, one arrow key from the Change part.
