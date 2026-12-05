---
issue: 162
title: The Figures screen doesn't check a figures file or change a figure that is not one number
headless: yes. `check_figures` takes a figures file (`retirecraft-cli figures check <file>`, and a path within the read root over MCP), and `set_figures` takes a value in the pack's own shape.
---

- The screen checks the user's own changes against the built-in revisions. Checking a figures file from elsewhere needs a file picker, which the window does not have yet.
- A figure whose value is not one number, such as a rate schedule or an age in years and months, is shown and can't be changed on the screen; the table says so in its row. A change made to one elsewhere can still be taken back to the built-in value there. The UK pack's figures are all one number.
