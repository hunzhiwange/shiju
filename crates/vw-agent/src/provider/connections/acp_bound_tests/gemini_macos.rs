use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ToolExchange {
    text_call_id: String,
    image_call_id: String,
    signature: String,
    text_marker: String,
    image_data: String,
}

impl ToolExchange {
    pub(super) fn is_valid(&self) -> bool {
        self.text_call_id != self.image_call_id
            && [
                &self.text_call_id,
                &self.image_call_id,
                &self.signature,
                &self.text_marker,
                &self.image_data,
            ]
            .iter()
            .all(|value| !value.trim().is_empty())
    }

    pub(super) fn matches(&self, body: &Value) -> bool {
        let Some(contents) = body["contents"].as_array() else {
            return false;
        };
        contents.windows(2).any(|pair| {
            let [calls, results] = pair else { return false };
            if calls["role"] != "model" || results["role"] != "user" {
                return false;
            }
            let (Some(calls), Some(results)) =
                (calls["parts"].as_array(), results["parts"].as_array())
            else {
                return false;
            };
            let called = |part: &Value, id: &str| {
                part["functionCall"]["id"] == id && part["functionCall"]["name"] == "read_file"
            };
            let image_matches = |part: &Value| {
                part["inlineData"]["mimeType"] == "image/png"
                    && part["inlineData"]["data"] == self.image_data
            };

            calls.iter().any(|part| {
                called(part, &self.text_call_id) && part["thoughtSignature"] == self.signature
            }) && calls.iter().any(|part| called(part, &self.image_call_id))
                && results.iter().any(|part| {
                    let response = &part["functionResponse"];
                    response["id"] == self.text_call_id
                        && response["name"] == "read_file"
                        && response["response"]["output"]
                            .as_str()
                            .is_some_and(|output| output.contains(self.text_marker.as_str()))
                })
                && results.iter().enumerate().any(|(index, part)| {
                    let response = &part["functionResponse"];
                    response["id"] == self.image_call_id
                        && response["name"] == "read_file"
                        && (response["parts"]
                            .as_array()
                            .is_some_and(|parts| parts.iter().any(image_matches))
                            || results.get(index + 1).is_some_and(image_matches))
                })
        })
    }
}

#[cfg(test)]
#[path = "gemini_macos_tests.rs"]
mod tests;
