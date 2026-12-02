//! The language of the interface. Text is written in English where it is used, inside [`tr`], [`trf`] or [`trn`], so
//! English is the key (docs/07 §12.2). The catalogues are `i18n/<locale>/retirecraft.tsv`, embedded by `build.rs`.

use craft::i18n::{Digits, I18n, Lang, Region};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, LazyLock};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

static I18N: LazyLock<Arc<I18n>> = LazyLock::new(|| Arc::new(I18n::new(CRAFT_I18N, CRAFT_I18N_OFFERED).0));

/// What is wrong with the embedded catalogues: bad locales and bad rows. A test keeps it empty; a bad row is skipped at
/// run time and its text shows in English.
pub fn catalogue_problems() -> Vec<String> {
    let (i18n, mut problems) = I18n::new(CRAFT_I18N, CRAFT_I18N_OFFERED);
    problems.extend(i18n.check_all());
    problems
}

thread_local! {
    /// The language of this thread: the interface runs on one thread, and a test sets its own without disturbing the others.
    static LANG: Cell<Lang> = const { Cell::new(Lang::EN) };
    /// The formatting region of this thread, which money is written for; `None` until it is set.
    static REGION: RefCell<Option<Region>> = const { RefCell::new(None) };
}

/// The catalogues, shared with the framework's own words (`Host`).
pub fn catalogues() -> &'static Arc<I18n> {
    &I18N
}

/// The language in use.
pub fn lang() -> Lang {
    LANG.get()
}

/// Sets the language of this thread.
pub fn set_lang(lang: Lang) {
    LANG.set(lang);
}

/// Writes numbers and dates for `region`. This is the formatting region only: it never changes the language.
pub fn set_region(region: &Region) {
    I18N.set_region(region, Digits::Locale);
    REGION.with(|cell| *cell.borrow_mut() = Some(region.clone()));
}

/// The formatting region set last on this thread, else the system's: what money amounts are written for.
pub fn region() -> Region {
    REGION.with(|cell| cell.borrow().clone()).unwrap_or_else(Region::system)
}

/// The text in the language in use; the English itself when it has no translation.
pub fn tr(english: &'static str) -> &'static str {
    I18N.t(lang(), english)
}

/// [`tr`] for English that comes as data rather than from the sources: a pack's field labels, the operations'
/// disclaimer and the problems the engine reports, whose English is their key (rule 16).
pub fn tr_text(english: &str) -> String {
    I18N.t(lang(), english).to_owned()
}

/// [`tr`] with each `{name}` replaced by its value, in whatever order the language needs.
pub fn trf(english: &'static str, args: &[(&str, &str)]) -> String {
    craft::i18n::fmt(tr(english), args)
}

/// The text for a count: `one` for 1 and the language's other forms for the rest, `{n}` filled in the region's digits.
pub fn trn(n: u64, one: &'static str, other: &'static str) -> String {
    I18N.trn(lang(), n, one, other)
}

/// The language a setting names, or `None` when it names none: `auto` (or nothing) is the system's language, and a tag no
/// catalogue offers is no language. The region plays no part: language and region are separate settings (docs/07 §12.1, R15).
pub fn language_named(setting: &str) -> Option<Lang> {
    let setting = setting.trim();
    if setting.is_empty() || setting.eq_ignore_ascii_case("auto") {
        Some(I18N.system_lang())
    } else {
        I18N.match_tag(setting)
    }
}

/// The language a saved setting names; a tag no catalogue offers shows English, for the setting outlives the catalogues.
pub fn language_of(setting: &str) -> Lang {
    language_named(setting).unwrap_or(Lang::EN)
}

/// Whether `setting` reads as a region: `auto`, nothing, the C locale, or a locale tag (`de-DE`, `en_GB.UTF-8`). The
/// framework turns an unreadable tag into a default region without saying so, so a run that must not guess asks first.
pub fn region_is_readable(setting: &str) -> bool {
    let setting = setting.trim();
    if setting.is_empty() || ["auto", "c", "posix"].iter().any(|word| setting.eq_ignore_ascii_case(word)) {
        return true;
    }
    let tag = setting.split(['.', '@']).next().unwrap_or_default();
    let mut parts = tag.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    (2..=3).contains(&language.len())
        && language.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|part| (1..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphanumeric()))
}
