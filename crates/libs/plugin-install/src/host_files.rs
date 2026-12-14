use serde_json::{Value, json};

pub fn patch_input(input: Value) -> Value {
    match input {
        Value::String(patch) => json!({"patchText": patch}),
        other => other,
    }
}
