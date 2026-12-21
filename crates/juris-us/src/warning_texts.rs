//! The English texts of the US pack's warnings (docs/07 §7.6, #110, #334), worded from docs/rules/us.md. Each code the
//! pack raises has one; ops renders a warning's message from it and the interface its sentence.

use retirecraft_core::TextArg::{Count, Exact, Money, TaxYear, Text};
use retirecraft_core::WarningText;

/// Every text, by code. A code may have several, told apart by `when`; the first that fits is used.
pub const WARNING_TEXTS: &[WarningText] = &[
    WarningText::new("us.state_tax_not_computed", "State income tax is not computed for a state in this plan.", &[]),
    WarningText::new(
        "us.ga_2027_step_undetermined",
        "Whether Georgia's 2027 rate and standard deduction steps are made is not known, so 2026's carry on.",
        &[],
    ),
    WarningText::new(
        "us.nc_rate_after_2026_unsettled",
        "North Carolina's income tax rate from 2027 is not settled, so 2026's rate carries on.",
        &[],
    ),
    WarningText::new(
        "us.nj_basis_not_tracked",
        "New Jersey taxed some retirement contributions when they were made, but withdrawals are taxed here at the \
         federal amounts.",
        &[],
    ),
    WarningText::new(
        "us.nj_exclusion_statute_unread",
        "New Jersey's other retirement income exclusion is worked out as the Division's worksheet gives it; the \
         statute was not read.",
        &[],
    ),
    WarningText::new(
        "us.nj_conversion_excluded",
        "A Roth conversion of someone 62 or over is left out of New Jersey income by the pension exclusion, as the \
         forms allow; no Division statement says so.",
        &[],
    ),
    WarningText::new(
        "us.pay_tax_not_modelled",
        "Social Security and Medicare tax on pay is not taken off in this projection.",
        &[],
    ),
    WarningText::new("us.state_rate_user_entered", "State income tax is worked out at the rate entered.", &[]),
    WarningText::new(
        "us.state_rate_not_entered",
        "No state income tax rate was entered, so state income tax is nil.",
        &[],
    ),
    WarningText::new(
        "us.state_rate_shared_by_states",
        "The one state income tax rate entered is used for every state in the plan that needs one.",
        &[],
    ),
    WarningText::new(
        "us.figure_derived",
        "A figure not yet published for the year was derived, and the run uses the derived value.",
        &[],
    ),
    WarningText::new(
        "us.stub_year_prorated",
        "The plan starts after January, so the first tax year's bands, deductions, thresholds and contribution \
         limits are scaled to the part of the year it covers.",
        &[],
    ),
    WarningText::new(
        "us.year_to_date_ignored",
        "The plan starts in January, so the year-to-date figures entered are not used.",
        &[],
    ),
    WarningText::new("us.year_to_date_over_limit", "Contributions so far this year are over a limit.", &[]),
    WarningText::new(
        "us.year_to_date_contributions_not_asked",
        "Contributions so far this year to a SIMPLE IRA or governmental 457(b) are not asked for, so those limits \
         start the year unused.",
        &[],
    ),
    WarningText::new(
        "us.capital_loss_carry_halved",
        "At the death the survivor keeps half of the capital loss carried forward, and the other half is lost.",
        &[],
    ),
    WarningText::new(
        "us.property_basis_not_stepped_up",
        "At the death the basis of the deceased's share of a property is not reset to its value then, so a later \
         sale's gain may be overstated.",
        &[],
    ),
    WarningText::new(
        "us.dividends_not_modelled",
        "No dividend yield was entered for this brokerage account, so its dividends are taken as nil.",
        &[],
    ),
    WarningText::new(
        "us.rmd_age_1959_unsettled",
        "The age at which required minimum distributions start for someone born in 1959 is unsettled in law.",
        &[],
    ),
    WarningText::new(
        "us.roth_basis_unknown",
        "No basis was entered for this Roth account, so an early withdrawal was treated as earnings.",
        &[],
    ),
    WarningText::new("us.no_survivor", "Someone died with no one left to inherit.", &[]),
    WarningText::new(
        "us.no_cost_basis",
        "No cost basis was entered for a property sold, so its basis was taken as zero, which overstates the gain.",
        &[],
    ),
    WarningText::new(
        "us.rmd_prior_balance_estimated",
        "No balance at 31 December was entered for this account, so its first required distribution is worked out \
         from the balance entered.",
        &[],
    ),
    WarningText::new(
        "us.rmd_joint_table_not_used",
        "The Uniform Lifetime Table is used for this owner, not the Joint and Last Survivor Table for a spouse more \
         than 10 years younger, which gives a smaller distribution.",
        &[],
    ),
    WarningText::new("us.roth_five_year_periods_assumed_met", "The Roth five-year periods are assumed met.", &[]),
    WarningText::new(
        "us.roth_401k_ordering_assumed",
        "This Roth 401(k) withdrawal before 59½ takes basis out first, as for a Roth IRA; the rule for a designated \
         Roth account was not read.",
        &[],
    ),
    WarningText::new(
        "us.hsa_withdrawals_assumed_medical",
        "Every HSA withdrawal is assumed to pay qualified medical expenses, so none is taxed.",
        &[],
    ),
    WarningText::new(
        "us.simple_ira_first_two_years_not_modelled",
        "The higher additional tax in a SIMPLE IRA's first two years of participation, and the bar on converting in \
         them, are not applied.",
        &[],
    ),
    WarningText::new(
        "us.simple_employer_above_statute",
        "This SIMPLE IRA's employer contribution is above the 3% match or 2% non-elective contribution in the \
         statute; it is credited as entered.",
        &[],
    ),
    WarningText::new(
        "us.inherited_as_own_under_59_half",
        "The survivor, under 59½, treats this inherited retirement account as their own, so its withdrawals before \
         59½ bear the 10% additional tax.",
        &[],
    ),
    WarningText::new(
        "us.ira_limit_after_withdrawals",
        "The year's settled income allows less IRA contribution than was made at its start; the contribution is not \
         unwound.",
        &[],
    ),
    WarningText::new(
        "us.pack_maximum_estimated",
        "This account's maximum contribution is estimated without some other planned contributions that share its \
         limit.",
        &[],
    ),
    WarningText::new(
        "us.active_participant_overridden",
        "Money goes into this person's workplace plan this year, so they are taken as an active participant, whatever \
         was entered.",
        &[],
    ),
    // The contribution limits (us.md §11). The amounts are the period's: in a plan's first, part year the limits are
    // scaled to the part it covers.
    WarningText::when(
        "us.deferral_limit",
        &[("limit", "elective_deferral_limit"), ("has_catch_up", "true")],
        "{refused} of this deferral was refused: it would take the year's 401(k), 403(b) and SIMPLE IRA deferrals over \
         the elective deferral limit, {amount}, and the catch-up allowed at this age, {catch_up}.",
        &[("refused", Money), ("amount", Money), ("catch_up", Money)],
    ),
    WarningText::when(
        "us.deferral_limit",
        &[("limit", "elective_deferral_limit"), ("has_catch_up", "false")],
        "{refused} of this deferral was refused: it would take the year's 401(k), 403(b) and SIMPLE IRA deferrals over \
         the elective deferral limit, {amount}.",
        &[("refused", Money), ("amount", Money)],
    ),
    WarningText::when(
        "us.deferral_limit",
        &[("limit", "deferral_limit_457b"), ("has_catch_up", "true")],
        "{refused} of this deferral was refused: it would take the year's governmental 457(b) deferrals over their \
         limit, {amount}, and the catch-up allowed at this age, {catch_up}.",
        &[("refused", Money), ("amount", Money), ("catch_up", Money)],
    ),
    WarningText::when(
        "us.deferral_limit",
        &[("limit", "deferral_limit_457b"), ("has_catch_up", "false")],
        "{refused} of this deferral was refused: it would take the year's governmental 457(b) deferrals over their \
         limit, {amount}.",
        &[("refused", Money), ("amount", Money)],
    ),
    WarningText::when(
        "us.deferral_limit",
        &[("limit", "compensation")],
        "{refused} of this deferral was refused: with the year's other deferrals it is more than the pay it can come \
         from, {amount}.",
        &[("refused", Money), ("amount", Money)],
    ),
    WarningText::new(
        "us.roth_catch_up_required",
        "{refused} of catch-up to this pre-tax account was refused: the previous year's wages were over the threshold, \
         so catch-ups must be Roth contributions, and the run does not move them to a Roth account.",
        &[("refused", Money)],
    ),
    WarningText::when(
        "us.simple_deferral_limit",
        &[("outcome", "refused"), ("has_catch_up", "true")],
        "{refused} for this SIMPLE IRA was refused: it is over what the year's limits leave, with a deferral limit of \
         {limit}, a catch-up of {catch_up} and pay of {compensation}.",
        &[("refused", Money), ("limit", Money), ("catch_up", Money), ("compensation", Money)],
    ),
    WarningText::when(
        "us.simple_deferral_limit",
        &[("outcome", "refused"), ("has_catch_up", "false")],
        "{refused} for this SIMPLE IRA was refused: it is over what the year's limits leave, with a deferral limit of \
         {limit} and pay of {compensation}.",
        &[("refused", Money), ("limit", Money), ("compensation", Money)],
    ),
    WarningText::when(
        "us.simple_deferral_limit",
        &[("outcome", "credited"), ("has_catch_up", "true")],
        "{credited} paid into this SIMPLE IRA is over what the year's limits leave, with a deferral limit of {limit}, a \
         catch-up of {catch_up} and pay of {compensation}; it was credited as asked and not taken off income.",
        &[("credited", Money), ("limit", Money), ("catch_up", Money), ("compensation", Money)],
    ),
    WarningText::when(
        "us.simple_deferral_limit",
        &[("outcome", "credited"), ("has_catch_up", "false")],
        "{credited} paid into this SIMPLE IRA is over what the year's limits leave, with a deferral limit of {limit} \
         and pay of {compensation}; it was credited as asked and not taken off income.",
        &[("credited", Money), ("limit", Money), ("compensation", Money)],
    ),
    WarningText::new(
        "us.ira_limit",
        "{refused} for this IRA was refused: it would take the year's traditional and Roth IRA contributions over \
         their limit, {limit}, or over the pay they can come from.",
        &[("refused", Money), ("limit", Money)],
    ),
    WarningText::new(
        "us.roth_ira_income_limit",
        "{refused} for this Roth IRA was refused: the Roth IRA limit phases out as income rises, and at this income it \
         allows no more.",
        &[("refused", Money)],
    ),
    WarningText::new(
        "us.ira_not_deductible",
        "{refused} for this traditional IRA was refused: the deduction phases out as income rises, so it would not be \
         deductible, and non-deductible contributions are not modelled.",
        &[("refused", Money)],
    ),
    WarningText::when(
        "us.hsa_limit",
        &[("outcome", "refused")],
        "{refused} for this HSA was refused: it is over the {room} left under the year's HSA limit.",
        &[("refused", Money), ("room", Money)],
    ),
    WarningText::when(
        "us.hsa_limit",
        &[("outcome", "credited")],
        "{credited} paid into this HSA is over the {room} left under the year's HSA limit; it was credited as asked.",
        &[("credited", Money), ("room", Money)],
    ),
    WarningText::new(
        "us.sep_member_contribution_not_modelled",
        "{credited} paid into this SEP IRA by its owner was credited as asked, and the run applies no limit and no \
         deduction to it: only the employer's contributions to a SEP are modelled.",
        &[("credited", Money)],
    ),
    WarningText::new(
        "us.match_follows_member",
        "{refused} of the employer's contribution was refused: the match is worked out on what was paid in for the \
         member, not on what was asked.",
        &[("refused", Money)],
    ),
    WarningText::new(
        "us.compensation_limit",
        "{refused} of the employer's contribution was refused: a plan counts no more than {limit} of pay.",
        &[("refused", Money), ("limit", Money)],
    ),
    WarningText::new(
        "us.employer_to_pre_tax",
        "{refused} of employer money for this Roth 401(k) or 403(b) was refused: in this model employer contributions \
         go to the pre-tax side, and the run does not move them to a pre-tax account.",
        &[("refused", Money)],
    ),
    WarningText::new(
        "us.annual_additions_limit",
        "{refused} of the employer's contribution was refused: it is over the {room} left under the year's limit on \
         annual additions, which this person's 401(k), 403(b) and SEP accounts share.",
        &[("refused", Money), ("room", Money)],
    ),
    WarningText::new(
        "us.sep_limit",
        "{credited} of the employer's contribution to this SEP IRA is over the {limit} left under the limit of 25% of \
         pay; it was credited as asked.",
        &[("credited", Money), ("limit", Money)],
    ),
    WarningText::new(
        "us.employer_contribution_not_limited",
        "{credited} of employer money for this account was credited as asked: no limit on employer contributions to \
         this kind of account is modelled.",
        &[("credited", Money)],
    ),
    WarningText::new(
        "us.social_security_simplified",
        "Social Security is simplified: some of its rules are not modelled.",
        &[],
    ),
    WarningText::new(
        "us.claim_month_assumed",
        "No Social Security claim month was entered, so the claim is taken as made at full retirement age.",
        &[],
    ),
    WarningText::new(
        "us.delayed_credit_rate_assumed",
        "Delayed retirement credits use the rate for people who reached 62 after 2004; the earlier rates were not \
         read.",
        &[],
    ),
    WarningText::new(
        "us.figures_revised",
        "Your value of the figure {figure} for tax year {tax_year} is {yours}. You changed it when the built-in figures \
         were at revision {changed_from_revision}; they are now at revision {revision} and differ from yours.",
        &[
            ("figure", Text),
            ("tax_year", TaxYear),
            ("yours", Exact),
            ("changed_from_revision", Count),
            ("revision", Count),
        ],
    ),
];
