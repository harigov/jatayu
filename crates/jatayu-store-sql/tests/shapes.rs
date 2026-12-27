//! The shape of what is sealed, held to the schema version.
//!
//! An older build drops what it does not know when it saves a record, so a new
//! field, variant or editor node raises `SCHEMA_VERSION` -- once a release,
//! with an empty step when no table changes -- and that build refuses the
//! vault instead. `crates/jatayu-core/schema/shapes.json` records the shape
//! each version was given: a digest of `record-schema.json` with its words
//! taken out, and the editor's names.
//!
//! To accept a change, once the version is right and `record-schema.json` is
//! up to date (`crates/jatayu-core/tests/schema.rs`):
//!
//!   UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes

use jatayu_core::editor_names::{MARKS, NODES};
use jatayu_store_sql::schema::SCHEMA_VERSION;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Keys of a schema object that say nothing about what is stored.
const WORDS: [&str; 4] = ["default", "description", "examples", "title"];

/// Keys whose object maps names -- a field may well be called `title` -- and is
/// not itself a schema.
const NAMED: [&str; 4] = ["$defs", "definitions", "patternProperties", "properties"];

/// `value` without its words, and with everything whose order means nothing
/// put in order. `names` says that its keys are names, all of them kept.
fn shape(value: &Value, names: bool) -> Value {
    match value {
        Value::Object(map) => {
            let kept: BTreeMap<&String, Value> = map
                .iter()
                .filter(|(key, _)| names || !WORDS.contains(&key.as_str()))
                .map(|(key, child)| {
                    let mut child = shape(child, !names && NAMED.contains(&key.as_str()));
                    // The order fields are declared in is not their shape.
                    if !names
                        && key == "required"
                        && let Value::Array(list) = &mut child
                    {
                        list.sort_by_key(Value::to_string);
                    }
                    (key, child)
                })
                .collect();
            json!(kept)
        }
        Value::Array(list) => Value::Array(list.iter().map(|v| shape(v, false)).collect()),
        other => other.clone(),
    }
}

fn committed(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../jatayu-core/schema").join(name)
}

fn current() -> Value {
    let records = std::fs::read_to_string(committed("record-schema.json")).unwrap();
    let records: Value = serde_json::from_str(&records).unwrap();
    // The outermost keys are the records' names.
    let digest = blake3::hash(shape(&records, true).to_string().as_bytes()).to_hex().to_string();
    json!({
        "schemaVersion": SCHEMA_VERSION,
        "digest": digest,
        "editor": { "nodes": NODES, "marks": MARKS },
    })
}

#[test]
fn the_shape_of_what_is_sealed_belongs_to_this_schema_version() {
    let path = committed("shapes.json");
    let current = current();

    if std::env::var("UPDATE_SHAPES").is_ok() {
        let text = format!("{}\n", serde_json::to_string_pretty(&current).unwrap());
        std::fs::write(&path, text)
            .unwrap_or_else(|e| panic!("could not write {}: {e}", path.display()));
        return;
    }

    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    let recorded: Value = serde_json::from_str(&recorded).unwrap_or_default();
    assert!(
        recorded["schemaVersion"] != current["schemaVersion"] || recorded == current,
        "What is sealed has changed shape.\n\n\
         If schema version {SCHEMA_VERSION} has been released, an older build would drop what \
         is new when it saved a record: raise SCHEMA_VERSION in \
         crates/jatayu-store-sql/src/schema.rs, with an empty step if no table changes.\n\n\
         Then: UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes"
    );
    assert_eq!(
        recorded, current,
        "shapes.json is for another schema version. \
         UPDATE_SHAPES=1 cargo test -p jatayu-store-sql --test shapes"
    );
}

#[test]
fn new_words_are_not_a_new_shape_and_a_new_field_is() {
    let before = json!({
        "type": "object",
        "description": "one",
        "properties": { "title": { "type": "string", "default": "" } },
        "required": ["title"],
    });
    let reworded = json!({
        "title": "Note",
        "description": "two",
        "type": "object",
        "properties": { "title": { "type": "string" } },
        "required": ["title"],
    });
    let grown = json!({
        "type": "object",
        "properties": { "title": { "type": "string" }, "note": { "type": "string" } },
        "required": ["title"],
    });
    assert_eq!(shape(&before, false), shape(&reworded, false));
    assert_ne!(shape(&before, false), shape(&grown, false));
    // A field called `title` is a field, not words about one.
    assert_eq!(shape(&before, false)["properties"]["title"]["type"], "string");
}
