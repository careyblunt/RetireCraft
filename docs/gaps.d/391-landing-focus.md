---
issue: 391
title: After Create, the focus isn't on the landing screen's heading in the running app
headless: yes. The CLI and MCP create a household with `create_household` and have no keyboard focus, so nothing headless is affected; the gap is the desktop app's alone.
---

After the Create form makes a household, the app lands on Income and asks for the focus for Income's heading, for ten frames at most. In the test window the heading takes it; in the running app egui's focus stays empty and the window keeps the focus, so a keyboard user starts again from the top bar. The step headings inside the form do take the focus in the running app. craft-ui has no focusable heading (docs/craft-libs-requests.md CL-27); one would settle it.
