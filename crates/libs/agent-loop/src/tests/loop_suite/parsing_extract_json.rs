use crate::parsing::json::extract_json_values;

#[test]
fn extract_json_values_handles_empty_string() {
    let result = extract_json_values("");
    assert!(result.is_empty());
}

#[test]
fn extract_json_values_handles_whitespace_only() {
    let result = extract_json_values("   \n\t  ");
    assert!(result.is_empty());
}

#[test]
fn extract_json_values_handles_multiple_objects() {
    let input = r#"{"a": 1}{"b": 2}{"c": 3}"#;
    let result = extract_json_values(input);
    assert_eq!(result.len(), 3);
}

#[test]
fn extract_json_values_handles_arrays() {
    let input = r#"[1, 2, 3]{"key": "value"}"#;
    let result = extract_json_values(input);
    assert_eq!(result.len(), 2);
}
