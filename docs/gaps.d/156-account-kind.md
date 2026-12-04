---
issue: 156
title: An account's kind can't be changed on the Accounts screen
headless: yes, in two steps and not in one. From retirecraft-cli and over MCP, `update_account` with the new kind and its pack facts, then `set_policy` in each scenario with the policy facts of the new kind, changes it. There is no one operation that changes the kind together with the facts that belong to it.
---

- The Accounts screen shows an existing account's kind as text, with "To change the kind, remove the account and add it again."
- An account's `pack` facts and every scenario's policy `pack` for it belong to its kind. A new kind with the old facts is refused (the UK workplace pension's `relief` is an unknown field for an ISA). Changing the kind on the screen would need both changed in one edit.
