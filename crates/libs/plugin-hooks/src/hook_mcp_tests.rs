use super::hook_mcp::expand;
use serde_json::json;

#[test]
fn codex_plugin_compat_t45_expands_input_and_rejects_missing_fields() {
    assert!(expand(&json!({"x":"${absent}"}), &json!({})).is_err());
    assert_eq!(
        expand(&json!({"x":"${nested.count}"}), &json!({"nested":{"count":3}})).unwrap(),
        json!({"x":3})
    );
}

#[test]
fn expand_handles_plain_strings_interpolation_and_nested_collections() {
    let event = json!({
        "user": "alice",
        "meta": { "id": 42, "ok": true }
    });
    let template = json!({
        "plain": "no-placeholders",
        "inline": "user=${user},id=${meta.id},ok=${meta.ok}",
        "array": ["${user}", "${meta.id}", "static"]
    });
    assert_eq!(
        expand(&template, &event).unwrap(),
        json!({
            "plain": "no-placeholders",
            "inline": "user=alice,id=42,ok=true",
            "array": ["alice", 42, "static"]
        })
    );
}
