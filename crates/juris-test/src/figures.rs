//! The flat pack's figures: one built-in year, marked as test data (docs/07 §6.4, R4).

use std::collections::BTreeMap;

use retirecraft_core::{Citation, Date, FigureOverrides, Figures, FiguresSource, Issue, PackData, ScheduledChange};
use serde_json::{Value, json};

use crate::data::FigureData;

/// The pack's id, on its figures.
pub const PACK_ID: &str = "flat";

/// The one tax year with built-in figures.
pub const BUILT_IN_YEAR: i32 = 2026;

/// The citation on every figure: what the figures are.
pub const CITATION_DOCUMENT: &str = "test data, not law";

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

    /// Reads `{"years": {"2026": {"zero_rate_band": 5000}}}`: each year names the figures changed.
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
                            match (key.parse::<i32>(), FigureData::parse(&data, &path)) {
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
}
