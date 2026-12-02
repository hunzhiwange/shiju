use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolResult {
    call_id: String,
    name: String,
    contains: String,
}

impl ToolResult {
    pub(super) fn is_valid(&self) -> bool {
        [&self.call_id, &self.name, &self.contains].iter().all(|value| !value.trim().is_empty())
    }

    fn contains_output(&self, output: &Value) -> bool {
        let text_matches =
            |text: &Value| text.as_str().is_some_and(|text| text.contains(self.contains.as_str()));
        text_matches(output)
            || output.as_array().is_some_and(|parts| {
                parts.iter().any(|part| part["type"] == "input_text" && text_matches(&part["text"]))
            })
    }

    pub(super) fn matches(&self, body: &Value) -> bool {
        let Some(items) = body["input"].as_array() else {
            return false;
        };
        items.iter().enumerate().any(|(index, result)| {
            result["type"] == "function_call_output"
                && result["call_id"] == self.call_id.as_str()
                && self.contains_output(&result["output"])
                && items[..index].iter().any(|call| {
                    call["type"] == "function_call"
                        && call["call_id"] == self.call_id.as_str()
                        && call["name"] == self.name.as_str()
                })
        })
    }
}

pub(super) fn assert_contract() {
    let expected: ToolResult = serde_json::from_value(json!({
        "call_id": "call_fixture",
        "name": "read_file",
        "contains": "fixture marker"
    }))
    .unwrap();
    assert!(expected.is_valid());
    let body = json!({"input": [
        {"role": "user", "content": "Read the fixture"},
        {"type": "function_call", "call_id": "call_fixture", "name": "read_file"},
        {"type": "function_call_output", "call_id": "call_fixture", "output": "fixture marker"},
        {"role": "user", "content": "Continue"}
    ]});
    assert!(expected.matches(&body));
    let mut structured = body.clone();
    structured["input"][2]["output"] = json!([{"type": "input_text", "text": "fixture marker"}]);
    assert!(expected.matches(&structured));
    for (index, field, changed) in [
        (1, "name", "other_tool"),
        (1, "call_id", "other_call"),
        (2, "call_id", "other_call"),
        (2, "output", "other output"),
    ] {
        let mut incorrect = body.clone();
        incorrect["input"][index][field] = changed.into();
        assert!(!expected.matches(&incorrect));
    }
    let mut out_of_order = body;
    out_of_order["input"].as_array_mut().unwrap().swap(1, 2);
    assert!(!expected.matches(&out_of_order));
}
