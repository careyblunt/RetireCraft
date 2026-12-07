---
issue: 421
title: An existing account's policy fields can't be seen or changed on Accounts
headless: yes. `set_policy` (kind `account`) reads and replaces an account's whole policy in one scenario, `pack` included, from retirecraft-cli and over MCP.
---

- The add-account form asks the kind's policy fields, such as `access_method` on a UK workplace pension or SIPP, and gives the answers to every scenario. Once the account is added, the Accounts screen shows and changes only its contributions in the current scenario: the policy fields can't be seen there, or changed for one scenario.
