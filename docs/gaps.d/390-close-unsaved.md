---
issue: 390
title: Closing the window does not ask about unsaved households
headless: yes. The command-line tool saves a change when its command ends, and the MCP server reports what is unsaved through `session_status`.
---

- Closing the window closes it at once, without asking about unsaved changes: an open household's edits, a figures change, and now also a household renamed on Start while no household is open (#390). This was so before #390. The unsaved-changes question is asked only when another household is opened.
