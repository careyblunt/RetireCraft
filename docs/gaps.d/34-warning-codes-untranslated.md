---
issue: 34
title: Engine warnings show their code, not a translated sentence
headless: yes. `project --json` carries each warning's stable code, tax year, person, account and data.
---

docs/07 §7.6 has the interface translate each warning code through the catalogue. The projection screen translates `depleted` only; every other warning is shown as "Warning: {code}" with its tax year, and the CLI table prints the code the same way. A message per code, with its data filled in, comes with the warning catalogue.
