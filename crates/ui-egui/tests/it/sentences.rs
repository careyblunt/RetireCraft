//! Warnings in words (docs/07 §11.7 C8, gap 34, #165, #110): the sentences the interface writes from the texts it
//! reads through `list_warning_texts`. That every UK and US code has a text, and that every argument a text uses is in
//! its code's data, is checked where the texts are, in ops (`crates/ops/tests/it/warnings.rs`).

use crate::QUICK_PATHS;
use retirecraft_money::Style;
use retirecraft_ops::households::GET_HOUSEHOLD;
use retirecraft_ops::pack_lists::LIST_TARGETS;
use retirecraft_ops::project::{self, Output};
use retirecraft_ops::warning::{ArgOut, OpWarning, TextArg, WarningTextOut, WhenOut};
use retirecraft_ops::{Session, sample};
use retirecraft_ui::format::money;
use retirecraft_ui::screens::data::{HouseholdResult, TargetsResult};
use retirecraft_ui::sentences::{Context, Raised, read_texts, sentence};
use retirecraft_ui::shell::results::read;
use retirecraft_ui::shell::warnings::ShellWarning;
use serde_json::{Map, Value, json};

/// Data of the shape each of `args` takes, with the values `when` asks for: a list where it asks for several.
fn data_for(args: &[ArgOut], when: &[WhenOut]) -> Value {
    let mut data = Map::new();
    for ArgOut { name, kind } in args {
        let value = match kind {
            TextArg::Money | TextArg::Exact => json!(1234.5),
            TextArg::Count => json!(3),
            TextArg::TaxYear => json!(2030),
            TextArg::Month => json!({ "year": 2030, "month": 4 }),
            TextArg::Text | TextArg::Message | TextArg::Name | TextArg::Target => json!("item"),
            TextArg::Account => continue,
        };
        data.insert(name.clone(), value);
    }
    for WhenOut { field, value } in when {
        let value = match value.as_str() {
            "true" => json!(true),
            "false" => json!(false),
            text => match data.get(field) {
                Some(Value::String(first)) => json!([first, text]),
                _ => json!(text),
            },
        };
        data.insert(field.clone(), value);
    }
    Value::Object(data)
}

/// The texts of the warnings of the core and `pack`, read as the interface reads them.
fn texts(pack: &str) -> Vec<WarningTextOut> {
    let texts = read_texts(&Session::without_store(), pack);
    assert!(!texts.is_empty(), "{pack}: the texts are read through ops");
    texts
}

/// A context with the UK pack's texts that names everything [`data_for`] gives.
fn named() -> Context {
    Context {
        texts: texts("uk"),
        currency: Some("GBP".to_owned()),
        tax_years: [(2030, "the 2030 tax year".to_owned())].into(),
        names: [("item", "Item"), ("pot", "Pot")].map(|(id, name)| (id.to_owned(), name.to_owned())).into(),
        targets: [("item".to_owned(), "Target".to_owned())].into(),
    }
}

#[test]
fn a_sentence_fills_every_argument_and_one_short_of_an_argument_is_not_used() {
    for pack in ["uk", "us", "flat"] {
        let context = Context { texts: texts(pack), ..named() };
        for entry in &context.texts {
            let data = data_for(&entry.args, &entry.when);
            let raised = Raised { code: &entry.code, data: &data, account: Some("pot"), context: &context };
            let text = sentence(&raised).unwrap_or_default();
            assert!(!text.is_empty() && !text.contains('{'), "{}: every argument filled: {text}", entry.code);
            if let Some(arg) = entry.args.iter().find(|arg| arg.kind != TextArg::Account) {
                let mut short = data.clone();
                short.as_object_mut().map(|map| map.remove(&arg.name));
                let raised = Raised { data: &short, ..raised };
                assert_eq!(sentence(&raised), None, "{}: no sentence without `{}`", entry.code, arg.name);
            }
        }
    }
}

/// The households to run: the UK test household and the built-in UK and flat samples, each in a session of its own.
fn households() -> Vec<(Session, String)> {
    let mut out = vec![(crate::uk::session(None), crate::uk::ID.to_owned())];
    for s in sample::SAMPLES.iter().filter(|s| s.pack == "uk" || s.pack == "flat") {
        let session = Session::without_store();
        let held = s.household().and_then(|h| session.hold(h));
        assert!(held.is_ok(), "{}: {held:?}", s.id);
        out.push((session, s.id.to_owned()));
    }
    out
}

#[test]
fn every_warning_a_run_of_the_uk_and_flat_households_raises_has_a_sentence() {
    // Real data, not the shapes the scan reads: each warning's own values, `when` fields and names.
    let (mut raised, mut missing) = (0, Vec::new());
    for (session, id) in households() {
        let household = retirecraft_ops::call(&session, GET_HOUSEHOLD, json!({ "household": id }))
            .and_then(read::<HouseholdResult>)
            .map(|r| r.household);
        assert!(household.is_ok(), "{id}: {household:?}");
        let Ok(household) = household else { continue };
        for scenario in &household.scenarios {
            let of = json!({ "household": id, "scenario": scenario.id });
            // The warnings come from the single path and the figures, so few paths raise the same ones.
            let run = json!({ "household": id, "scenario": scenario.id, "paths": QUICK_PATHS });
            let output = retirecraft_ops::call(&session, project::NAME, run).and_then(read::<Output>);
            assert!(output.is_ok(), "{id}/{}: {output:?}", scenario.id);
            let Ok(output) = output else { continue };
            let mut context = Context::of_output(&output);
            context.add_names(&household);
            context.add_texts(read_texts(&session, &household.jurisdiction.pack));
            if let Ok(listed) = retirecraft_ops::call(&session, LIST_TARGETS, of).and_then(read::<TargetsResult>) {
                context.add_targets(&listed.targets);
            }
            for w in &output.warnings {
                raised += 1;
                let data = w.data.clone().unwrap_or(Value::Null);
                let said =
                    sentence(&Raised { code: &w.code, data: &data, account: w.account.as_deref(), context: &context });
                if said.is_none() {
                    missing.push(format!("{id}/{}: {} {data}", scenario.id, w.code));
                }
            }
        }
    }
    assert!(raised > 0, "the runs raise warnings to check");
    assert!(missing.is_empty(), "warnings with no sentence: {missing:#?}");
}

#[test]
fn the_panel_gives_the_sentence_then_where_it_applies_and_never_the_code() {
    let warning = ShellWarning {
        code: "uk.no_relief_after_75".to_owned(),
        issue: false,
        tax_year: Some((2030, "the 2030 tax year".to_owned())),
        person: None,
        account: Some("pot".to_owned()),
        path: None,
        data: json!({ "unrelieved": 1500.0 }),
        message: None,
    };
    let context = named();
    let said = sentence(&Raised { code: &warning.code, data: &warning.data, account: None, context: &context });
    let said = said.unwrap_or_default();
    let text = warning.text(&context);
    let year = text.find("the 2030 tax year");
    assert!(!said.is_empty() && text.starts_with(&said), "the sentence first: {text}");
    assert!(year.is_some_and(|y| y > said.len()), "then where: {text}");
    assert!(!text.contains(&warning.code), "and not the code: {text}");
}

#[test]
fn a_run_warning_is_said_in_its_message_from_ops_where_the_context_has_no_texts() {
    // Before the first projection lands the panel's context has no texts; the warning still has ops's sentence (#110).
    let ops = OpWarning {
        data: Some(json!({ "unrelieved": 1500.0 })),
        ..OpWarning::new("uk.no_relief_after_75", "1500.00 paid into this pension after its holder turned 75.")
    };
    let said = ShellWarning::of_run(&ops).said(&Context::default());
    assert_eq!(said.sentence, ops.message, "ops's English, not 'no description': {said:?}");
    assert!(!said.details.contains(&ops.code), "its code is data, not shown: {said:?}");
    // A message that is only the code in words is still not taken for a sentence.
    let in_words = OpWarning { message: ops.code.replace('_', " "), ..ops };
    let said = ShellWarning::of_run(&in_words).said(&Context::default());
    assert_ne!(said.sentence, in_words.message, "{said:?}");
}

#[test]
fn money_is_written_in_the_households_currency() {
    let data = json!({ "unrelieved": 1500.0 });
    let words = |context: &Context| {
        sentence(&Raised { code: "uk.no_relief_after_75", data: &data, account: None, context }).unwrap_or_default()
    };
    let pounds = words(&named());
    let none = words(&Context { currency: None, ..named() });
    assert!(pounds.contains(&money("GBP", 1500.0, Style::NoMinor)), "{pounds}");
    assert_ne!(pounds, none, "the currency changes how the amount is written");
}

#[test]
fn a_code_with_no_sentence_is_said_in_a_sentence_that_says_so_with_its_data_in_the_details() {
    let code = "made_up.not_in_the_catalogue";
    let warning = ShellWarning {
        code: code.to_owned(),
        issue: false,
        tax_year: None,
        person: None,
        account: None,
        path: None,
        data: json!({ "amount": 1200.0 }),
        message: None,
    };
    let said = warning.said(&named());
    assert!(!said.sentence.trim().is_empty(), "a sentence, not a blank");
    assert!(!said.sentence.contains(code), "the code is not the sentence: {said:?}");
    assert!(
        !said.details.contains(code) && said.details.contains("1200"),
        "its data, not its code, is in the details: {said:?}"
    );
    // A screen's warning with no sentence and no message is said the same way.
    let raised = Raised { code, data: &Value::Null, account: None, context: &named() };
    let screen = retirecraft_ui::sentences::said(&raised, Some(""), Vec::new());
    assert_eq!(screen.sentence, said.sentence, "every place says it the same way");
    assert!(!screen.details.contains(code), "{screen:?}");
    // A code the catalogue has, whose tax year's label could not be read, is not said to have no description; and its
    // message from ops, its code in words, is not taken for a sentence.
    let known = "uk.scottish_bands_not_published";
    let data = json!({ "from_tax_year": 2027 });
    let raised = Raised {
        code: known,
        data: &data,
        account: None,
        context: &Context { texts: texts("uk"), ..Context::default() },
    };
    let unfilled = retirecraft_ui::sentences::said(&raised, Some(&known.replace('_', " ")), Vec::new());
    assert_ne!(unfilled.sentence, said.sentence, "not said to have no description: {unfilled:?}");
    assert!(!unfilled.sentence.contains("scottish bands"), "the code in words is not a sentence: {unfilled:?}");
}
