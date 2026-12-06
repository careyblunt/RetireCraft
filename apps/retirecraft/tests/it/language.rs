//! The catalogues and the language and region settings (docs/07 §12.1, §12.2, R15).

use crate::i18n_scan::translated_keys;
use crate::region_guard;
use craft::i18n::catalog::{self, Entry};
use craft::i18n::{Lang, Region};
use retirecraft::i18n::{catalogue_problems, catalogues, language_of, set_lang, set_region, tr, trn};
use retirecraft_ui::sentences::read_texts;
use std::path::Path;

/// The rows of the en-GB catalogue.
fn en_gb_rows() -> Vec<Entry> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../i18n/en-GB/retirecraft.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (rows, problems) = catalog::parse(&text, craft::i18n::plural_forms("en-gb"));
    assert!(problems.is_empty(), "the en-GB catalogue has bad rows: {problems:?}");
    assert!(!rows.is_empty(), "no rows read from {}", path.display());
    rows
}

#[test]
fn the_embedded_catalogues_have_no_bad_rows() {
    assert_eq!(catalogue_problems(), Vec::<String>::new());
}

#[test]
fn every_row_of_the_en_gb_catalogue_is_for_text_the_sources_use() {
    // A row for text that was reworded or removed would sit unused and look translated. The English of each warning
    // text the core and the packs give through ops is a key the interface translates too (#110).
    let mut used = translated_keys();
    let session = retirecraft_ops::Session::without_store();
    for pack in retirecraft_ops::packs::packs() {
        let texts = read_texts(&session, pack.id());
        assert!(!texts.is_empty(), "{}: the warning texts are read", pack.id());
        used.extend(texts.into_iter().map(|t| t.english));
    }
    let stale: Vec<String> = en_gb_rows()
        .iter()
        .flat_map(|row| row.source.split('|').map(str::to_owned).collect::<Vec<_>>())
        .filter(|source| !used.contains(source))
        .collect();
    assert!(stale.is_empty(), "rows for text the sources no longer use: {stale:?}");
}

#[test]
fn the_en_gb_catalogue_reaches_the_lookups_and_english_stays_the_source() {
    let (gb, us) = (language_of("en-GB"), language_of("en-US"));
    assert_ne!(gb, us, "en-GB is a language of its own");
    assert_eq!(us, Lang::EN);
    for row in en_gb_rows() {
        assert_eq!(catalogues().t(gb, &row.source), row.translation);
        assert_eq!(catalogues().t(us, &row.source), row.source, "English is the key and its own text");
    }
}

#[test]
fn the_language_is_not_taken_from_the_region_nor_the_region_from_the_language() {
    let _region = region_guard();
    let words = |region: &str, language: &str| {
        set_region(&Region::from_tag(region));
        set_lang(language_of(language));
        (
            tr(
                "The list of your households is not built yet, so none can be opened here. Listing and organizing households comes in a later release.",
            ),
            trn(1_234_567, "{n} household", "{n} households"),
        )
    };
    let (text_us, count_us) = words("en-US", "en-GB");
    let (text_de, count_de) = words("de-DE", "en-GB");
    assert_eq!(text_us, text_de, "the words follow the language, whatever the region");
    assert_ne!(count_us, count_de, "the numbers follow the region");
    let (text_en, count_de_en) = words("de-DE", "en-US");
    assert_ne!(text_en, text_de, "the words change with the language");
    assert_eq!(count_de, count_de_en, "the numbers do not follow the language");
}

#[test]
fn a_language_no_catalogue_offers_is_english() {
    assert_eq!(language_of("tlh-Piqd"), Lang::EN);
}
