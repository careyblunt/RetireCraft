//! The returns history reader (docs/07 §7.5, §14.5) and the writer of figures files (§8.1).

use std::path::Path;

use retirecraft_store::{StoreError, decode_history};

use crate::store::store;

const GOOD: &str = "Year, Stocks ,bonds,inflation
1990,0.12,0.08,0.04
1991,-0.05,0.10,0.03
";

#[test]
fn a_history_reads_with_its_columns_in_any_order_and_case() {
    let years = decode_history(GOOD, Path::new("h.csv")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(years.len(), 2);
    let swapped = "inflation,bonds,stocks,year
0.04,0.08,0.12,1990
";
    let again = decode_history(swapped, Path::new("h.csv")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(again.first(), years.first(), "the same row, whatever the column order");
}

#[test]
fn a_history_that_is_not_one_is_refused_with_a_place_and_not_the_value() {
    let secret = "9.9.9-private";
    for bad in [
        "".to_owned(),
        "year,stocks,bonds
1990,0.1,0.1
"
        .to_owned(),
        "year,stocks,bonds,inflation
"
        .to_owned(),
        "year,stocks,bonds,inflation,extra
1990,0.1,0.1,0.1,0
"
        .to_owned(),
        "year,stocks,bonds,inflation
1990,0.1,0.1
"
        .to_owned(),
        format!(
            "year,stocks,bonds,inflation
1990,{secret},0.1,0.1
"
        ),
        format!(
            "year,stocks,bonds,inflation
{secret},0.1,0.1,0.1
"
        ),
    ] {
        let Err(error) = decode_history(&bad, Path::new("h.csv")) else { panic!("read: {bad:?}") };
        assert!(matches!(error, StoreError::Parse { .. }), "{error}");
        assert!(!error.to_string().contains(secret), "the error quotes the file: {error}");
    }
}

#[test]
fn figures_saved_come_back_as_the_pack_reads_them_and_clearing_removes_the_file() {
    let (_dir, store) = store();
    let changes = serde_json::json!({"years": {"2026": {"revision": 1, "zero_rate_band": 5000.5}}});
    store.save_figures("flat", 2026, Some(&changes)).unwrap_or_else(|e| panic!("{e}"));
    let files = store.figures_files("flat").unwrap_or_else(|e| panic!("{e}"));
    let read: serde_json::Value =
        serde_json::from_str(files.first().map_or("", |f| f.text.as_str())).unwrap_or_default();
    assert_eq!(read, changes);
    store.save_figures("flat", 2026, None).unwrap_or_else(|e| panic!("{e}"));
    assert!(store.figures_files("flat").unwrap_or_else(|e| panic!("{e}")).is_empty());
    // Removing what is not there is not an error.
    store.save_figures("flat", 2026, None).unwrap_or_else(|e| panic!("{e}"));
    assert!(store.save_figures("../x", 2026, Some(&changes)).is_err(), "a pack id is a file name part, checked");
}
