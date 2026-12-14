//! Reading the pack's own `PackData`: scenario decisions, figures and entitlement facts. Every
//! reader rejects unknown fields and wrong types and reports each problem with the path of the
//! value at fault, never ignoring one (docs/07 R2, §5.6). None of them panics on any input (R9).

use retirecraft_core::{Issue, PackData};
use serde_json::{Map, Value};

/// The tax rate when a scenario names none.
pub const DEFAULT_RATE: f64 = 0.2;

/// The property fact: the share of a gain the pack does not tax (#104).
pub const GAIN_EXEMPT_SHARE: &str = "gain_exempt_share";

/// The policy field of the pension with a required decision (`kinds::DECIDED_PENSION`).
pub const PAYOUT: &str = "payout";
/// The optional policy field of the same pension that names who it is paid to: a person field (`FieldType::Person`,
/// #434). The pack takes any text there and never checks that it names a person, so only the core's check refuses an
/// id of no one in the household, and a test can see that the operations make it.
pub const PAID_TO: &str = "paid_to";

/// The kind of entitlement the pack offers.
pub const FIXED_AMOUNT_KIND: &str = "flat.fixed_amount";

/// The scenario's decisions for the flat pack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScenarioData {
    /// The tax rate on taxable income above the zero-rate band, as a fraction.
    pub rate: f64,
}

/// One tax year's figures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigureData {
    /// How much taxable income a person can have in a full year before the rate applies.
    pub zero_rate_band: f64,
}

/// One tax year's changes in a user's figures file (docs/07 §8.2): each figure changed, with the
/// built-in revision it was changed against (#118).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverrideData {
    /// The zero-rate band and the revision it was changed against, if changed.
    pub zero_rate_band: Option<(f64, u32)>,
}

/// The facts on a fixed-amount entitlement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedAmountData {
    /// What it pays each year, in plan-start money.
    pub annual_amount: f64,
}

/// The facts on a property (#104).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PropertyData {
    /// The share of a gain on selling it that the pack does not tax, as a fraction.
    pub gain_exempt_share: f64,
}

/// The scenario's decisions about a fixed-amount entitlement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClaimData {
    /// The age it starts paying; from the plan's start when `None`.
    pub claim_age: Option<u8>,
}

fn issue(code: &str, path: &str, message: String) -> Issue {
    Issue { code: format!("flat.{code}"), path: path.to_owned(), message, citation: None }
}

fn child(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

/// The object behind `data`, with every key outside `allowed` reported.
fn object<'a>(
    data: &'a Value,
    path: &str,
    allowed: &[&str],
    issues: &mut Vec<Issue>,
) -> Option<&'a Map<String, Value>> {
    let Some(map) = data.as_object() else {
        issues.push(issue("not_an_object", path, "Expected a set of named fields".to_owned()));
        return None;
    };
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            issues.push(issue("unknown_field", &child(path, key), format!("Unknown field `{key}`")));
        }
    }
    Some(map)
}

/// A finite number in `[min, max]`, or `None` with the problem reported. An absent key is `None`
/// with no problem unless it is `required`.
fn number(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    range: (f64, f64),
    required: bool,
    issues: &mut Vec<Issue>,
) -> Option<f64> {
    let at = child(path, key);
    let Some(value) = map.get(key) else {
        if required {
            issues.push(issue("missing_field", &at, format!("Missing field `{key}`")));
        }
        return None;
    };
    let Some(n) = value.as_f64().filter(|n| n.is_finite()) else {
        issues.push(issue("wrong_type", &at, format!("`{key}` must be a number")));
        return None;
    };
    if n < range.0 || n > range.1 {
        issues.push(issue("out_of_range", &at, format!("`{key}` must be between {} and {}", range.0, range.1)));
        return None;
    }
    Some(n)
}

fn finish<T>(value: Option<T>, issues: Vec<Issue>) -> Result<T, Vec<Issue>> {
    match value {
        Some(v) if issues.is_empty() => Ok(v),
        _ => Err(issues),
    }
}

impl ScenarioData {
    /// Reads the scenario's `PackData`, found at `path` in the plan, for example `pack`.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let rate = object(&data.0, path, &["rate"], &mut issues)
            .map(|map| number(map, "rate", path, (0.0, 1.0), false, &mut issues).unwrap_or(DEFAULT_RATE));
        finish(rate.map(|rate| Self { rate }), issues)
    }
}

impl FigureData {
    /// Reads one year's figures, found at `path`.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let band = object(&data.0, path, &["zero_rate_band"], &mut issues)
            .and_then(|map| number(map, "zero_rate_band", path, (0.0, f64::MAX), true, &mut issues));
        finish(band.map(|zero_rate_band| Self { zero_rate_band }), issues)
    }
}

impl OverrideData {
    /// Reads one year's changes, found at `path`: the figures changed, and in `revisions` the
    /// built-in revision of each, naming every figure changed and no other (#118).
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let read = object(&data.0, path, &["revisions", "zero_rate_band"], &mut issues).and_then(|map| {
            let band = number(map, "zero_rate_band", path, (0.0, f64::MAX), false, &mut issues);
            let changed = map.contains_key("zero_rate_band");
            let at = child(path, "revisions");
            let Some(revisions) = map.get("revisions") else {
                issues.push(issue("missing_field", &at, "Missing field `revisions`".to_owned()));
                return None;
            };
            let allowed: &[&str] = if changed { &["zero_rate_band"] } else { &[] };
            let revisions = object(revisions, &at, allowed, &mut issues)?;
            if !changed {
                return Some(Self { zero_rate_band: None });
            }
            let revision = number(revisions, "zero_rate_band", &at, (0.0, f64::from(u32::MAX)), true, &mut issues)
                .and_then(|n| {
                    if n.fract() == 0.0 {
                        Some(n as u32)
                    } else {
                        issues.push(issue(
                            "wrong_type",
                            &child(&at, "zero_rate_band"),
                            "The revision of `zero_rate_band` must be a whole number".to_owned(),
                        ));
                        None
                    }
                });
            Some(Self { zero_rate_band: band.zip(revision) })
        });
        finish(read, issues)
    }
}

impl FixedAmountData {
    /// Reads a fixed-amount entitlement's facts, found at `path`.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let amount = object(&data.0, path, &["annual_amount"], &mut issues)
            .and_then(|map| number(map, "annual_amount", path, (0.0, f64::MAX), true, &mut issues));
        finish(amount.map(|annual_amount| Self { annual_amount }), issues)
    }
}

impl PropertyData {
    /// Reads a property's facts, found at `path`.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let share = object(&data.0, path, &[GAIN_EXEMPT_SHARE], &mut issues)
            .map(|map| number(map, GAIN_EXEMPT_SHARE, path, (0.0, 1.0), false, &mut issues).unwrap_or(0.0));
        finish(share.map(|gain_exempt_share| Self { gain_exempt_share }), issues)
    }
}

impl ClaimData {
    /// Reads the scenario's decisions about an entitlement, found at `path`.
    pub fn parse(data: &PackData, path: &str) -> Result<Self, Vec<Issue>> {
        let mut issues = Vec::new();
        let age = object(&data.0, path, &["claim_age"], &mut issues).map(|map| {
            number(map, "claim_age", path, (0.0, 120.0), false, &mut issues).and_then(|n| {
                if n.fract() == 0.0 {
                    u8::try_from(n as u32).ok()
                } else {
                    issues.push(issue(
                        "wrong_type",
                        &child(path, "claim_age"),
                        "`claim_age` must be a whole number".to_owned(),
                    ));
                    None
                }
            })
        });
        finish(age.map(|claim_age| Self { claim_age }), issues)
    }
}

/// Checks the scenario policy of the pension with a required decision, found at `path`: `payout` must be `lump_sums`
/// or `income`, and `paid_to`, if given, text. Whether `paid_to` names a person is left to the core (#434).
pub fn decided_policy(data: &PackData, path: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    if let Some(map) = object(&data.0, path, &[PAYOUT, PAID_TO], &mut issues) {
        let at = child(path, PAYOUT);
        match map.get(PAYOUT).map(Value::as_str) {
            None => issues.push(issue("missing_field", &at, format!("Missing field `{PAYOUT}`"))),
            Some(Some("lump_sums" | "income")) => {}
            Some(_) => issues.push(issue("wrong_type", &at, format!("`{PAYOUT}` must be `lump_sums` or `income`"))),
        }
        if map.get(PAID_TO).is_some_and(|v| !v.is_string()) {
            issues.push(issue("wrong_type", &child(path, PAID_TO), format!("`{PAID_TO}` must be a person's id")));
        }
    }
    issues
}

/// Reports every field of data that must be empty, such as a person's or an account's facts: the
/// flat pack has none.
pub fn expect_empty(data: &PackData, path: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    object(&data.0, path, &[], &mut issues);
    issues
}
