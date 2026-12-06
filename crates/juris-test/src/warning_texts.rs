//! The English texts of the flat test pack's warnings (docs/07 §7.6, #110). The pack is never shown to users; its texts let the tests
//! read its warnings as they read a real pack's.

use retirecraft_core::TextArg::{Count, Exact, TaxYear, Text};
use retirecraft_core::WarningText;

/// Every text, by code. A code may have several, told apart by `when`; the first that fits is used.
pub const WARNING_TEXTS: &[WarningText] = &[
    WarningText::new("flat.no_survivor", "Someone died with no one left to inherit.", &[]),
    WarningText::new(
        "flat.property_basis_missing",
        "No cost basis was entered for a property sold, so its gain was not taxed.",
        &[],
    ),
    WarningText::new(
        "flat.figures_revised",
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
