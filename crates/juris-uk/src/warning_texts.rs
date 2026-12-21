//! The English texts of the UK pack's warnings (docs/07 §7.6, #110), worded from docs/rules/uk.md. Each code the pack raises
//! has one; ops renders a warning's message from it and the interface its sentence.

use retirecraft_core::TextArg::{Account, Count, Exact, Money, Month, Name, Target, TaxYear, Text};
use retirecraft_core::WarningText;

/// Every text, by code. A code may have several, told apart by `when`; the first that fits is used.
pub const WARNING_TEXTS: &[WarningText] = &[
    WarningText::new("uk.pay_tax_not_modelled", "National Insurance on pay is not taken off in this projection.", &[]),
    WarningText::new(
        "uk.state_pension_too_few_years",
        "This State Pension has {qualifying_years} qualifying years, fewer than the {minimum} needed for any new State \
         Pension, so the new State Pension is nil; a protected payment entered is still paid.",
        &[("qualifying_years", Count), ("minimum", Count)],
    ),
    WarningText::new(
        "uk.state_pension_claim_ignored",
        "A claim date was entered for a State Pension already in payment, so it was not used.",
        &[],
    ),
    WarningText::new(
        "uk.state_pension_deferral_not_computed",
        "The increase for claiming this State Pension late was not worked out: State Pension age for someone born \
         before 6 October 1954 is not modelled.",
        &[],
    ),
    WarningText::new(
        "uk.db_retirement_factor_not_applied",
        "This defined benefit pension starts in {start}, not at its normal pension age of {normal_pension_age}, and the \
         scheme's early or late retirement factor is not applied.",
        &[("start", Month), ("normal_pension_age", Count)],
    ),
    WarningText::new(
        "uk.db_lump_sum_already_paid",
        "A lump sum was asked for from a defined benefit pension already in payment, so none was taken.",
        &[],
    ),
    WarningText::new(
        "uk.db_lump_sum_above_maximum",
        "The lump sum asked for from this defined benefit pension, {asked}, is more than the most allowed, so \
         {maximum} was taken.",
        &[("asked", Money), ("maximum", Money)],
    ),
    WarningText::new(
        "uk.figures_revised",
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
    WarningText::when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "dividend_yield"), ("not_entered", "interest_yield")],
        "No dividend yield or interest yield was entered for this account, so its dividends and interest are taken \
         as nil.",
        &[],
    ),
    WarningText::when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "dividend_yield")],
        "No dividend yield was entered for this account, so its dividends are taken as nil.",
        &[],
    ),
    WarningText::when(
        "uk.gia_yield_not_entered",
        &[("not_entered", "interest_yield")],
        "No interest yield was entered for this account, so its interest is taken as nil.",
        &[],
    ),
    WarningText::new(
        "uk.property_basis_at_death_not_split",
        "After a death, a property that is not the main home keeps one cost basis, so the survivor's inherited share \
         is not valued at the death and a later sale's gain may be overstated.",
        &[],
    ),
    WarningText::new(
        "uk.stub_year_prorated",
        "The plan starts in {start}, part way through a tax year, so that year's bands, allowances and limits are \
         scaled to the part of the year it covers.",
        &[("start", Month)],
    ),
    WarningText::new(
        "uk.scottish_bands_not_published",
        "Scottish income tax bands are not published from tax year {from_tax_year}; the bands used for those years \
         are estimates.",
        &[("from_tax_year", TaxYear)],
    ),
    WarningText::new(
        "uk.scottish_property_rates_unsettled",
        "From tax year {from_tax_year} a Scottish taxpayer's rental income is taxed at Scottish rates, which \
         commencement regulations may change.",
        &[("from_tax_year", TaxYear)],
    ),
    WarningText::new(
        "uk.annuity_fall_not_entered",
        "How far a price-linked annuity from {account} can fall was not entered, so buying it was taken to start the \
         money purchase annual allowance.",
        &[("account", Account)],
    ),
    // uk.md §23.1–§23.4: the stated defaults for a pension question left unanswered, in §23's words.
    WarningText::new(
        "uk.access_method_not_entered",
        "How money is taken out of this pension isn't entered, so the plan assumes flexi-access drawdown: tax-free \
         cash comes first, up to a third of what is moved into drawdown (a quarter of the total taken from the pot), \
         and later withdrawals are taxed in full. If you take lump sums instead (uncrystallised funds pension lump \
         sums), a quarter of each one is tax-free, the tax falls in different years, and the lower limit on paying \
         into pensions (the money purchase annual allowance) starts with your first lump sum.",
        &[],
    ),
    WarningText::new(
        "uk.relief_not_entered",
        "How tax relief is given on this pension isn't entered, so the plan assumes relief at source: you pay in \
         after tax, and the scheme adds basic-rate relief. If your scheme uses net pay, this can show more relief \
         than you get if you pay no income tax, pay Scottish tax at the starter rate, or earn under £3,600 a year. \
         The plan doesn't include the Low Earner's Pension Payment, which HMRC may pay to some people in net pay \
         schemes. Your payslip or scheme can tell you which method it uses.",
        &[],
    ),
    WarningText::new(
        "uk.uprating_not_entered",
        "How this State Pension rises each year isn't entered, so the plan assumes it rises with inflation, keeping \
         its value in today's money. The law requires it to rise at least as fast as average earnings, and \
         government policy (the triple lock) can raise it by more, so it may rise faster than the plan shows.",
        &[],
    ),
    WarningText::new(
        "uk.revaluation_not_entered",
        "How this pension grows before it is paid isn't entered, so the plan assumes it grows with inflation. For \
         many private-sector schemes the law only requires growth with prices capped at 5% a year for pension built \
         up before 6 April 2009, and 2.5% a year after. If inflation is above the cap, or your scheme gives less, it \
         grows more slowly than the plan shows. Your scheme can tell you which applies.",
        &[],
    ),
    WarningText::new(
        "uk.indexation_not_entered",
        "How this pension rises once paid isn't entered, so the plan assumes it rises with inflation each year. For \
         many private-sector schemes the law only requires rises with prices capped at 5% a year for pension built \
         up from 6 April 1997 to 5 April 2005, and 2.5% a year after that, and none for pension built up before 6 \
         April 1997. If your scheme gives less, your pension rises more slowly than the plan shows. Your scheme can \
         tell you which applies.",
        &[],
    ),
    WarningText::new(
        "uk.thresholds_held_after_freeze",
        "This scenario keeps tax thresholds frozen after the freeze in law ends.",
        &[],
    ),
    WarningText::new(
        "uk.lifetime_isa_first_payment_unknown",
        "When the first payment into this Lifetime ISA is made is not known, so neither is whether it comes before \
         its holder turns 40.",
        &[],
    ),
    WarningText::new(
        "uk.nmpa_transition_unsettled",
        "The minimum pension age rises to 57 in {closes}. Funds already in drawdown before then are taken to keep \
         paying, which the law has not settled.",
        &[("closes", Month)],
    ),
    WarningText::when(
        "uk.lump_sum_allowance_reached",
        &[("allowance", "lump_sum_allowance")],
        "The lump sum allowance is used up, so {withheld} that would have been tax-free was taxed.",
        &[("withheld", Money)],
    ),
    WarningText::when(
        "uk.lump_sum_allowance_reached",
        &[("allowance", "lump_sum_and_death_benefit_allowance")],
        "The lump sum and death benefit allowance is used up, so {withheld} that would have been tax-free was taxed.",
        &[("withheld", Money)],
    ),
    WarningText::new(
        "uk.withdrawal_beyond_drawdown_fund",
        "{beyond} was withdrawn from this pension beyond the funds already in drawdown, before the minimum pension \
         age, which the law would not allow; the run taxes it as income.",
        &[("beyond", Money)],
    ),
    WarningText::new(
        "uk.mpaa_exceeded",
        "Pension inputs of {inputs_after_trigger} since the money purchase annual allowance applied are over that \
         allowance of {allowance} by {over_by}.",
        &[("inputs_after_trigger", Money), ("allowance", Money), ("over_by", Money)],
    ),
    WarningText::new(
        "uk.no_relief_after_75",
        "{unrelieved} paid into this pension after its holder turned 75 gets no tax relief.",
        &[("unrelieved", Money)],
    ),
    WarningText::new(
        "uk.relief_limit_exceeded",
        "Only {relievable} more could get tax relief this tax year, with earnings of {earnings}; {unrelieved} above \
         that was credited without relief.",
        &[("relievable", Money), ("earnings", Money), ("unrelieved", Money)],
    ),
    WarningText::new(
        "uk.mpaa_triggered",
        "The money purchase annual allowance applies from {month}, after a pension was first taken flexibly.",
        &[("month", Month)],
    ),
    WarningText::when(
        "uk.annual_allowance_exceeded",
        &[("tapered", "true"), ("defined_benefit_inputs_ignored", "true")],
        "Pension inputs of {inputs} are over the tapered annual allowance of {allowance} by {over_by}. Defined benefit \
         pension inputs are not counted in this test. Unused allowance carried forward from earlier years is not \
         modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    WarningText::when(
        "uk.annual_allowance_exceeded",
        &[("defined_benefit_inputs_ignored", "true")],
        "Pension inputs of {inputs} are over the annual allowance of {allowance} by {over_by}. Defined benefit pension \
         inputs are not counted in this test. Unused allowance carried forward from earlier years is not modelled, so \
         some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    WarningText::when(
        "uk.annual_allowance_exceeded",
        &[("tapered", "true")],
        "Pension inputs of {inputs} are over the tapered annual allowance of {allowance} by {over_by}. Unused \
         allowance carried forward from earlier years is not modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    WarningText::new(
        "uk.annual_allowance_exceeded",
        "Pension inputs of {inputs} are over the annual allowance of {allowance} by {over_by}. Unused allowance \
         carried forward from earlier years is not modelled, so some of this may still be allowed.",
        &[("inputs", Money), ("allowance", Money), ("over_by", Money)],
    ),
    WarningText::new(
        "uk.lifetime_isa_after_50",
        "{refused} for this Lifetime ISA was refused: it takes no payments from its holder's 50th birthday.",
        &[("refused", Money)],
    ),
    WarningText::new(
        "uk.isa_subscription_limit_exceeded",
        "{asked} was to be paid into this ISA and {accepted} fitted within this tax year's limits, so {refused} was \
         refused.",
        &[("asked", Money), ("accepted", Money), ("refused", Money)],
    ),
    WarningText::when(
        "uk.scottish_target_outside_scotland",
        &[("paused", "true")],
        "The target {target} is for a Scottish taxpayer and has no equivalent elsewhere in the UK, so it is paused \
         this tax year.",
        &[("target", Target)],
    ),
    WarningText::when(
        "uk.scottish_target_outside_scotland",
        &[("paused", "false")],
        "The target {target} is for a Scottish taxpayer, so this tax year it is held at its equivalent elsewhere in \
         the UK, {held_at}.",
        &[("target", Target), ("held_at", Target)],
    ),
    WarningText::new(
        "uk.gia_basis_taken_as_nil",
        "No cost basis was entered for {account}, so the whole of the withdrawal was taxed as gain.",
        &[("account", Account)],
    ),
    WarningText::new(
        "uk.isa_passed_as_additional_subscription",
        "The ISA savings of {from}, {additional_permitted_subscription}, passed to the survivor as an additional \
         permitted subscription.",
        &[("from", Name), ("additional_permitted_subscription", Money)],
    ),
    WarningText::new(
        "uk.property_basis_taken_as_nil",
        "No cost basis was entered for {property}, so the whole of the proceeds less costs was taxed as gain.",
        &[("property", Name)],
    ),
    WarningText::new(
        "uk.savings_allowance_reduced",
        "The personal savings allowance this tax year is {savings_allowance}, not {full_allowance}, because income \
         reaches a higher tax band.",
        &[("savings_allowance", Money), ("full_allowance", Money)],
    ),
    WarningText::new(
        "uk.scottish_relief_extension_unsettled",
        "The household's tax this tax year is {household_tax_with_extension} on the reading that relief at source \
         extends a Scottish taxpayer's UK tax bands as well as their Scottish bands. The law has not settled this: if \
         it extends only the Scottish bands, the tax is {household_tax_without_extension}.",
        &[("household_tax_with_extension", Money), ("household_tax_without_extension", Money)],
    ),
    WarningText::when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "giver_income_above_allowance")],
        "The Marriage Allowance was not applied: the partner giving it has income {over_by} above their personal \
         allowance.",
        &[("over_by", Money)],
    ),
    WarningText::when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "receiver_above_basic_rate")],
        "The Marriage Allowance was not applied: the partner receiving it has income {over_by} above the basic rate \
         band.",
        &[("over_by", Money)],
    ),
    WarningText::when(
        "uk.marriage_allowance_not_applied",
        &[("reason", "would_cost_more")],
        "The Marriage Allowance was not applied: it would raise the couple's tax by {over_by}.",
        &[("over_by", Money)],
    ),
];
