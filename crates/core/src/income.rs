// Type shape ported from `crates/engine/src/strategies/tax.rs` in eelozano/retirement at
// 9fa123d47e57d1d917932e8ee9ee00bbceecff3b. Copyright (c) 2026 Enrique Lozano. MIT licence.
// Changes: income is held per person by character; `TaxResult` gains lines and per-person margins.
//
//! What income is, and what tax on it comes to (docs/07 §6.2). Seam-owned. A `bracket_tax` helper
//! (Appendix A, `model/tax_profile.rs`) arrives with the first pack that needs it, in M2.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::ids::PersonId;

/// What a unit of income *is*; the pack decides how it is taxed (§6.2). Written as a plain string
/// (`"Earnings"`, `"other:<pack>.<code>"`), so it can be a map key in JSON (§6.6).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(into = "String", try_from = "String")]
pub enum Character {
    /// Pay from work.
    Earnings,
    /// A state pension or similar public benefit.
    StatePension,
    /// A defined-benefit pension.
    DefinedBenefit,
    /// Annuity income.
    Annuity,
    /// The taxable part of a pension withdrawal.
    PensionTaxable,
    /// The tax-free part of a pension withdrawal.
    PensionTaxFree,
    /// Interest.
    Interest,
    /// Dividends.
    Dividends,
    /// A gain realised on investments; negative for a loss (§6.1).
    RealisedGain,
    /// A gain on a property sale; negative for a loss (§6.1).
    PropertyGain,
    /// Rent, net of costs.
    Rental,
    /// An inheritance or gift received; untaxed for the receiver at 1.0 (§5.9).
    Windfall,
    /// Income that is free of tax.
    TaxFree,
    /// A pack-namespaced character the core has no name for. Owned rather than `&'static str`, as
    /// docs/07 first wrote it, so that household files can be read back (seam PR, #23).
    Other(String),
}

/// The prefix of a pack's own character when written.
const OTHER_PREFIX: &str = "other:";

impl From<Character> for String {
    fn from(c: Character) -> Self {
        let name = match c {
            Character::Earnings => "Earnings",
            Character::StatePension => "StatePension",
            Character::DefinedBenefit => "DefinedBenefit",
            Character::Annuity => "Annuity",
            Character::PensionTaxable => "PensionTaxable",
            Character::PensionTaxFree => "PensionTaxFree",
            Character::Interest => "Interest",
            Character::Dividends => "Dividends",
            Character::RealisedGain => "RealisedGain",
            Character::PropertyGain => "PropertyGain",
            Character::Rental => "Rental",
            Character::Windfall => "Windfall",
            Character::TaxFree => "TaxFree",
            Character::Other(code) => return format!("{OTHER_PREFIX}{code}"),
        };
        name.to_owned()
    }
}

impl TryFrom<String> for Character {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Ok(match s.as_str() {
            "Earnings" => Self::Earnings,
            "StatePension" => Self::StatePension,
            "DefinedBenefit" => Self::DefinedBenefit,
            "Annuity" => Self::Annuity,
            "PensionTaxable" => Self::PensionTaxable,
            "PensionTaxFree" => Self::PensionTaxFree,
            "Interest" => Self::Interest,
            "Dividends" => Self::Dividends,
            "RealisedGain" => Self::RealisedGain,
            "PropertyGain" => Self::PropertyGain,
            "Rental" => Self::Rental,
            "Windfall" => Self::Windfall,
            "TaxFree" => Self::TaxFree,
            other => match other.strip_prefix(OTHER_PREFIX) {
                Some(code) if !code.is_empty() => Self::Other(code.to_owned()),
                _ => return Err(format!("unknown income character `{s}`")),
            },
        })
    }
}

/// A period's income, per person and character (§6.2). Income is held per person because some
/// countries assess each individual; a pack with joint filing adds the people together itself.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct IncomeBreakdown {
    /// Each person's income by character.
    pub by_person: BTreeMap<PersonId, BTreeMap<Character, f64>>,
}

/// One line of a tax computation, for the tax-year inspector (§6.2).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TaxLine {
    /// The pack's translatable label.
    pub label_key: &'static str,
    /// Whose tax it is; `None` for the household's.
    pub person: Option<PersonId>,
    /// The amount it is charged on.
    pub base: f64,
    /// The tax.
    pub amount: f64,
}

/// The rate on the next unit of income, and how far it holds (§6.2).
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Margin {
    /// The marginal rate on the next unit of `PensionTaxable` income.
    pub marginal_rate: f64,
    /// How much more income before the marginal rate changes; `None` if it never does.
    pub next_threshold: Option<f64>,
}

/// The tax on a period's income (§6.2). Every pack's `tax` meets the invariants in §6.2.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub struct TaxResult {
    /// The total tax.
    pub total: f64,
    /// The lines that make it up.
    pub lines: Vec<TaxLine>,
    /// One margin per person; under joint filing both carry the same values.
    pub margins: BTreeMap<PersonId, Margin>,
}
