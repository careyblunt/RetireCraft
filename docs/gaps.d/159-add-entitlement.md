---
issue: 198
title: A UK entitlement can't be added through ops
headless: no. The GUI, the CLI and MCP all call `add_entitlement`, which is refused for both UK kinds.
---

- `add_entitlement` gives the new entitlement an empty policy in every scenario. Both UK kinds have a required policy field, so the pack refuses the edit (#198). The Income screen offers the form and shows the refusal with its code. It does not hide the button, since another pack's kinds may have no required policy field.
