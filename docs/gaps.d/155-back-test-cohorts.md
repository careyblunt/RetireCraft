---
issue: 155
title: The Uncertainty screen has no back-test cohorts
headless: yes. The `backtest` operation runs the plan through each historical cohort of a history file loaded with `import_history`; the CLI and MCP reach both.
---

docs/07 §11.4 puts the historical back-test beside the simulated paths on the Uncertainty screen. The screen says it is not built. Back-tests need a history file, and the app has no file picker or importer view for one yet; the operations exist and are not changed.
