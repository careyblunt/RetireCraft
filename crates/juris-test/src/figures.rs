//! The flat pack's figures: one built-in year, marked as test data (docs/07 §6.4, R4).

use std::collections::BTreeMap;

use retirecraft_core::{
    Citation, Date, FigureIndexing, FigureInfo, FigureOverrides, FigureUnit, Figures, FiguresSource, Issue, LaterYears,
    PackData, ScheduledChange, Warning,
};
use serde_json::{Value, json};

use crate::data::{FigureData, OverrideData};

/// The pack's id, on its figures.
pub const PACK_ID: &str = "flat";

/// The one tax year with built-in figures.
pub const BUILT_IN_YEAR: i32 = 2026;

/// The citation on every figure: what the figures are.
pub const CITATION_DOCUMENT: &str = "test data, not law";

/// The pack's one figure.
const ZERO_RATE_BAND: &str = "zero_rate_band";

/// The flat pack's figures.
#[derive(Clone, Debug, Default)]
pub struct FlatFigures {
    years: [i32; 1],
    scheduled: Vec<ScheduledChange>,
}

impl FlatFigures {
    /// The pack's figures.
    pub fn new() -> Self {
        Self { years: [BUILT_IN_YEAR], scheduled: Vec::new() }
    }
}

fn issue(code: &str, path: &str, message: String) -> Issue {
    Issue { code: format!("flat.{code}"), path: path.to_owned(), message, citation: None }
}

impl FiguresSource for FlatFigures {
    fn built_in_years(&self) -> &[i32] {
        &self.years
    }

    fn built_in(&self, tax_year: i32) -> Option<Figures> {
        (tax_year == BUILT_IN_YEAR).then(|| Figures {
            pack: PACK_ID,
            tax_year,
            revision: 1,
            sources: vec![Citation {
                document: CITATION_DOCUMENT.to_owned(),
                section: "none".to_owned(),
                url: None,
                read: Date { year: 2026, month: 12, day: 2 },
            }],
            data: PackData(json!({ "zero_rate_band": 10_000.0 })),
        })
    }

    fn scheduled(&self) -> &[ScheduledChange] {
        &self.scheduled
    }

    /// Reads `{"years": {"2026": {"revisions": {"zero_rate_band": 1}, "zero_rate_band": 5000}}}`:
    /// each year names the figures changed and, in `revisions`, the built-in revision each was
    /// changed from (§8.2, #118).
    fn parse_overrides(&self, text: &str) -> Result<FigureOverrides, Vec<Issue>> {
        let root: Value = serde_json::from_str(text)
            .map_err(|e| vec![issue("figures_syntax", "", format!("The figures file is not valid JSON: {e}"))])?;
        let mut issues = Vec::new();
        let mut years = BTreeMap::new();
        match root.as_object() {
            None => issues.push(issue("not_an_object", "", "Expected a set of named fields".to_owned())),
            Some(top) => {
                for key in top.keys().filter(|k| k.as_str() != "years") {
                    issues.push(issue("unknown_field", key, format!("Unknown field `{key}`")));
                }
                match top.get("years") {
                    None => issues.push(issue("missing_field", "years", "Missing field `years`".to_owned())),
                    Some(Value::Object(by_year)) => {
                        for (key, value) in by_year {
                            let path = format!("years.{key}");
                            let data = PackData(value.clone());
                            match (key.parse::<i32>(), OverrideData::parse(&data, &path)) {
                                (Ok(year), Ok(_)) => {
                                    years.insert(year, data);
                                }
                                (Err(_), parsed) => {
                                    issues.push(issue("bad_year", &path, format!("`{key}` is not a tax year")));
                                    issues.extend(parsed.err().into_iter().flatten());
                                }
                                (Ok(_), Err(found)) => issues.extend(found),
                            }
                        }
                    }
                    Some(_) => {
                        issues.push(issue("wrong_type", "years", "`years` must be a set of named years".to_owned()))
                    }
                }
            }
        }
        if issues.is_empty() { Ok(FigureOverrides { years }) } else { Err(issues) }
    }

    /// The built-in year with the user's zero-rate band in place of its own. A band changed against
    /// another revision keeps the user's value, with a `flat.figures_revised` warning that carries
    /// both values, unless the user's value is the built-in one. A year with no change to its band
    /// comes back with the built-in data as it is.
    fn apply_overrides(&self, built: &Figures, changes: &PackData) -> Result<(Figures, Vec<Warning>), Vec<Issue>> {
        let path = format!("years.{}", built.tax_year);
        let own = FigureData::parse(&built.data, "figures");
        let change = OverrideData::parse(changes, &path);
        let (own, change) = match (own, change) {
            (Ok(own), Ok(change)) => (own, change),
            (own, change) => {
                return Err(own.err().into_iter().flatten().chain(change.err().into_iter().flatten()).collect());
            }
        };
        let Some((band, revision)) = change.zero_rate_band else { return Ok((built.clone(), Vec::new())) };
        let mut warnings = Vec::new();
        if revision != built.revision && band != own.zero_rate_band {
            warnings.push(Warning {
                code: "flat.figures_revised",
                period: None,
                person: None,
                account: None,
                data: json!({
                    "tax_year": built.tax_year,
                    "figure": "zero_rate_band",
                    "built_in": own.zero_rate_band,
                    "yours": band,
                    "changed_from_revision": revision,
                    "revision": built.revision,
                }),
            });
        }
        let mut data = built.data.clone();
        if let Some(map) = data.0.as_object_mut() {
            map.insert("zero_rate_band".to_owned(), json!(band));
        }
        Ok((Figures { data, ..built.clone() }, warnings))
    }

    /// The pack does not index: later years hold the last known year's figures.
    fn later_years(&self) -> LaterYears {
        LaterYears::Held
    }

    /// The one figure, `zero_rate_band`, an amount of money, is held like every later year, and the
    /// user may change it (#117, #224).
    fn figure_info(&self, id: &str) -> Option<FigureInfo> {
        (id == ZERO_RATE_BAND).then(|| FigureInfo {
            label: "Zero-rate band".to_owned(),
            unit: FigureUnit::Money,
            indexing: FigureIndexing::Held,
            editable: true,
        })
    }
}
