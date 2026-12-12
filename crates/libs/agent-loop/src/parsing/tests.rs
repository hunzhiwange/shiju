use super::{parse_glm_shortened_body, parse_tool_call_value};
use serde_json::json;

#[test]
fn structured_grep_string_arguments_become_pattern() {
    let value = json!({
        "function": {
            "name": "grep",
            "arguments": "TODO"
        }
    });

    let parsed = parse_tool_call_value(&value).expect("grep call should parse");

    assert_eq!(parsed.name, "grep");
    assert_eq!(parsed.arguments, json!({ "pattern": "TODO" }));
}

#[test]
fn structured_codesearch_string_arguments_become_query() {
    let value = json!({
        "function": {
            "name": "codesearch",
            "arguments": "Rust async"
        }
    });

    let parsed = parse_tool_call_value(&value).expect("legacy codesearch call should parse");

    assert_eq!(parsed.name, "codesearch");
    assert_eq!(parsed.arguments, json!({ "query": "Rust async" }));
}

#[test]
fn glm_shortened_grep_uses_pattern_default() {
    let parsed = parse_glm_shortened_body("grep>needle").expect("glm grep call should parse");

    assert_eq!(parsed.name, "grep");
    assert_eq!(parsed.arguments, json!({ "pattern": "needle" }));
}

#[test]
fn glm_shortened_legacy_codesearch_alias_uses_query_default() {
    let parsed = parse_glm_shortened_body("codesearch>symbol search")
        .expect("glm legacy codesearch call should parse");

    assert_eq!(parsed.name, "codesearch");
    assert_eq!(parsed.arguments, json!({ "query": "symbol search" }));
}
