//! `settings-cases.json`, `directive-cases.json`, and `block-cases.json`:
//! settings groups, directive headers, and the constructs a note's blocks
//! hold, read as the model reads them.

use beresta::document::format::directives::parse_header;
use beresta::document::format::settings::{Settings, parse_group};
use beresta::document::model::{BlockKind, read_note, reference_key};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::read_cases;

#[derive(Deserialize)]
struct SettingsCase {
    name: String,
    group: String,
    expected: Value,
}

#[derive(Deserialize)]
struct DirectiveCase {
    name: String,
    line: String,
    expected: Value,
}

#[derive(Deserialize)]
struct BlockCase {
    name: String,
    text: String,
    expected: Value,
}

/// Settings as the cases write them: handle, values, and `error` only when there is one.
fn settings_json(settings: &Settings, mut into: serde_json::Map<String, Value>) -> Value {
    into.insert("handle".to_owned(), json!(settings.handle));
    into.insert(
        "settings".to_owned(),
        serde_json::to_value(&settings.values).expect("TOML values convert to JSON"),
    );
    if settings.error.is_some() {
        into.insert("error".to_owned(), json!(true));
    }

    Value::Object(into)
}

fn object(value: Value) -> serde_json::Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    }
}

#[test]
fn settings_groups_read_as_the_cases_say() {
    let cases: Vec<SettingsCase> = read_cases("settings-cases.json");

    for case in cases {
        let found = settings_json(&parse_group(&case.group), serde_json::Map::new());
        assert_eq!(found, case.expected, "settings case: {}", case.name);
    }
}

#[test]
fn directive_headers_read_as_the_cases_say() {
    let cases: Vec<DirectiveCase> = read_cases("directive-cases.json");

    for case in cases {
        let found = parse_header(&case.line).map_or(Value::Null, |header| {
            let fields = object(json!({
                "fence": header.fence.text(),
                "kind": header.kind,
                "argument": header.argument,
            }));
            settings_json(&header.settings, fields)
        });
        assert_eq!(found, case.expected, "directive case: {}", case.name);
    }
}

#[test]
fn blocks_hold_the_constructs_the_cases_say() {
    let cases: Vec<BlockCase> = read_cases("block-cases.json");

    for case in cases {
        let note = read_note(&case.text);
        let found: Vec<Value> = note
            .each_block()
            .into_iter()
            .filter_map(|block| {
                let reference = reference_key(block);
                let construct = match &block.kind {
                    BlockKind::Equation { equations, settings } => Some(settings_json(
                        settings,
                        object(json!({"construct": "equation", "equations": equations, "reference": reference})),
                    )),
                    BlockKind::Figure { image, body, settings, .. } => Some(settings_json(
                        settings,
                        object(json!({
                            "construct": "directive",
                            "kind": "figure",
                            "argument": image,
                            "body": body,
                            "reference": reference,
                        })),
                    )),
                    BlockKind::Directive {
                        name,
                        argument,
                        settings,
                        body,
                        ..
                    } => Some(settings_json(
                        settings,
                        object(json!({
                            "construct": "directive",
                            "kind": name,
                            "argument": argument,
                            "body": body,
                            "reference": reference,
                        })),
                    )),
                    _ => None,
                };
                construct
            })
            .collect();
        assert_eq!(
            Value::Array(found),
            case.expected,
            "block case: {}",
            case.name
        );
    }
}
