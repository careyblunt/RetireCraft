---
issue: 156
title: What the Accounts and Home and debts screens can't change yet
headless: yes. Every item below can be changed through ops from retirecraft-cli and over MCP: a contribution's rise with `set_policy`, and the rest by sending the whole item to `update_account`, `update_property` or `update_liability`. Only the screens lack the controls.
---

- A recurring contribution's yearly rise (a share's step-up, an amount's growth) and a one-time contribution's growth are kept as they are, not changed, on the Accounts screen. A new one, or one whose amount is changed to another kind, grows with prices and has no step-up.
- A property's owners, growth and cost basis, and a debt's owners and its rate steps after the first, are shown, not changed. A debt with no rate step says so, and none can be set. A new property grows with inflation. The screens say so beside each.
- A pack field of type Group in an account kind or the property schema says it can't be changed on the screen. No built-in pack has one yet.
- Months are shown and typed as `YYYY-MM`, not in the locale's own form.
- The warnings a change or a debt schedule carries are kept in the shell's warnings store under their own keys (C8) and shown on the screen, but the warnings panel lists only the current scenario's projection run, so it does not show them.
