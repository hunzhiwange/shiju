use serde_json::Value;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

const COMPACTION_PREFIX: &str = "ccswitch-compaction-v1:";
const SUMMARY_PREFIX: &str = concat!(
    "Another language model started to solve this problem and produced a summary of its thinking process. ",
    "You also have access to the state of the tools that were used by that language model. ",
    "Use this to build on the work that has already been done and avoid duplicating work. ",
    "Here is the summary produced by the other language model, use the information in this summary to assist with your own analysis:"
);
const OPAQUE_COMPACTION_NOTE: &str = "[earlier conversation was compacted; the summary is stored in a format this model cannot read]";

pub fn encode_summary(summary: &str) -> String {
    format!("{COMPACTION_PREFIX}{}", URL_SAFE_NO_PAD.encode(summary))
}

pub fn replay_text(payload: &str) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    let summary = decode_summary(payload);
    Some(match summary {
        Some(summary) => format!("{SUMMARY_PREFIX}\n{summary}"),
        None => OPAQUE_COMPACTION_NOTE.to_owned(),
    })
}

fn decode_summary(payload: &str) -> Option<String> {
    let encoded = payload.strip_prefix(COMPACTION_PREFIX)?;
    String::from_utf8(URL_SAFE_NO_PAD.decode(encoded).ok()?).ok()
}

fn is_compaction(item: &Value) -> bool {
    matches!(item["type"].as_str(), Some("compaction" | "compaction_summary" | "context_compaction"))
}

pub fn replay_item(item: &Value) -> Option<String> {
    if !is_compaction(item) {
        return None;
    }
    replay_text(item["encrypted_content"].as_str()?)
}
