---
issue: 165
title: Warning codes the catalogue has no sentence for yet, and where a sentence is not used
headless: yes. The CLI and MCP give every warning as its stable code and its data, as before; the sentences are the window's words only.
---

The window shows these as their code and data, as it did before the catalogue (docs/07 §11.7 C8):

- The US pack's contribution limit warnings, whose data needs wording checked against us.md: `us.deferral_limit`, `us.roth_catch_up_required`, `us.simple_deferral_limit`, `us.ira_limit`, `us.roth_ira_income_limit`, `us.ira_not_deductible`, `us.hsa_limit`, `us.sep_member_contribution_not_modelled`, `us.match_follows_member`, `us.compensation_limit`, `us.employer_to_pre_tax`, `us.annual_additions_limit`, `us.sep_limit` and `us.employer_contribution_not_limited`.
- The operations' own warnings (`household_not_saved`, `figures_not_saved`, `unsaved_changes` and the rest) have no entry: each already carries an English message, which is its translation key, and the screens show that.

Where a sentence is not used:

- The Overview's top warnings stay a code with a count: a code's warnings differ in their amounts, so their sentences are in the panel.
- A sentence names an account by its id, as the panel's headings do, not by its name.
- The warnings an edit's result carries name no account and no currency, so on the screens a sentence that names the account (`uk.gia_basis_taken_as_nil`, `uk.annuity_fall_not_entered`) falls back to the English message, and an amount is written as a number without its currency.
