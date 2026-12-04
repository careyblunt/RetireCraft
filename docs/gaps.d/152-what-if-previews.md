---
issue: 152
title: A removal's preview in the what-if mode reads the household, not the copy with the held edits
headless: yes. `what_if` refuses a removal without `confirm: true` as `not_an_edit`, so the CLI and MCP have no preview against the copy either; they preview with the removal operation itself, against the household.
---

- In the what-if mode, a removal sent without `confirm: true` only previews, so the shell runs it in the session (C5's preview pattern), not on the copy. The preview lists what the removal would take from the household as it is. It does not include what the held edits added or changed. Confirming it then holds the removal as an edit, and `what_if` applies it to the copy.
- `ShellModel::command` keeps its own copy of `what_if`'s private check for a removal (`remove_*` or `delete_scenario` without `confirm: true`). A test pins the two together. Making the ops check public would be an ops change (R22).
