---
issue: 155
title: The Uncertainty screen has no stress-test editor
headless: partly. A stress test is an edit to a scenario's assumptions or streams, which `set_assumptions` and the stream operations make through the CLI and MCP, and `what_if` previews; there is no named stress-test set.
---

docs/07 §11.4 gives the Uncertainty screen an editor for stress tests (a bad sequence of returns, a high-inflation decade). The screen says it is not built. It needs its own design of what a stress test is and how it is kept.
