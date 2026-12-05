---
issue: 165
title: Warning codes the catalogue has no sentence for yet, and where a sentence is not used
headless: yes. The CLI and MCP give every warning as its stable code and its data, as before; the sentences are the window's words only.
---

The window shows these as their code and data, as it did before the catalogue (docs/07 §11.7 C8):

- The US pack's contribution limit warnings, whose data needs wording checked against us.md: `us.deferral_limit`, `us.roth_catch_up_required`, `us.simple_deferral_limit`, `us.ira_limit`, `us.roth_ira_income_limit`, `us.ira_not_deductible`, `us.hsa_limit`, `us.sep_member_contribution_not_modelled`, `us.match_follows_member`, `us.compensation_limit`, `us.employer_to_pre_tax`, `us.annual_additions_limit`, `us.sep_limit` and `us.employer_contribution_not_limited`.
- The operations' own warnings (`household_not_saved`, `figures_not_saved`, `unsaved_changes` and the rest) have no entry: each already carries an English message, which is its translation key, and the screens show that.

What the sentences can't name yet:

- `uk.figures_revised`, `us.figures_revised` and `flat.figures_revised` name the figure by its id, and write its value in full as a plain number: the warning's data says neither the figure's label nor whether it is a rate or an amount. Figure labels come with #236.
- `drawdown.access_never_opens` and `on_death_unknown_kind` don't name the account kind, and `lump_into_wrapper` doesn't name the contribution: the window reads no list of kind labels or contribution names for the panel.
- `unknown_account`, `unknown_property` and `on_death_unknown_account` show the id the plan names, since no item has it.

Where a sentence is not used:

- The Overview's top warnings stay a code with a count: a code's warnings differ in their amounts, so their sentences are in the panel.
- The panel reads names, tax-year labels and targets when the projection lands; a sentence that needs one it lacks is not used.
- The screens' warning lines have the household's currency and names but no tax-year labels or targets, and the warnings an edit's result carries name no account. There a sentence that needs a tax year, a target or the account (`uk.gia_basis_taken_as_nil`, `uk.annuity_fall_not_entered`) falls back to the English message.
- A removal's preview warns in the operations' own words, which have no sentences.

Issues whose English message is built with `format!`, so it is not a fixed translation key and shows in English whatever the language:

- core: `figures_year_unknown` (`figures.rs`), `missing_policy` (`validation.rs`), `unknown_reference` (`timeline.rs`);
- juris-uk: `uk.tax_free_cash_above_limit` (`rules.rs`) and the field checks of `data.rs` (`missing_field`, `wrong_type`, `out_of_range`, `wrong_choice`);
- ops: `scenario_not_found` and the owned-item refusal (`cascade.rs`), `figures_file_duplicate` and `figures_file_year` (`packs.rs`).
