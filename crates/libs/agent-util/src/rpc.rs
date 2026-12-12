use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Wire {
    #[serde(rename = "rpc.request")]
    Request {
        method: String,
        input: Value,
        id: u64,
    },

    #[serde(rename = "rpc.result")]
    Result {
        result: Value,
        id: u64,
    },

    #[serde(rename = "rpc.event")]
    Event {
        event: String,
        data: Value,
    },
}

pub fn encode(msg: &Wire) -> Result<String, serde_json::Error> {
    serde_json::to_string(msg)
}

pub fn decode(s: &str) -> Result<Wire, serde_json::Error> {
    serde_json::from_str(s)
}

pub fn request(method: impl Into<String>, input: Value, id: u64) -> Wire {
    Wire::Request { method: method.into(), input, id }
}

pub fn result(result: Value, id: u64) -> Wire {
    Wire::Result { result, id }
}

pub fn event(event: impl Into<String>, data: Value) -> Wire {
    Wire::Event { event: event.into(), data }
}
