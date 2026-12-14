#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct PbHeader {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub(crate) struct PbFrame {
    #[prost(uint64, tag = "1")]
    pub seq_id: u64,
    #[prost(uint64, tag = "2")]
    pub log_id: u64,
    #[prost(int32, tag = "3")]
    pub service: i32,
    #[prost(int32, tag = "4")]
    pub method: i32,
    #[prost(message, repeated, tag = "5")]
    pub headers: Vec<PbHeader>,
    #[prost(bytes = "vec", optional, tag = "8")]
    pub payload: Option<Vec<u8>>,
}

impl PbFrame {
    pub(crate) fn header_value<'a>(&'a self, key: &str) -> &'a str {
        self.headers.iter().find(|h| h.key == key).map(|h| h.value.as_str()).unwrap_or("")
    }
}

#[derive(Debug, serde::Deserialize, Default, Clone)]
pub(crate) struct WsClientConfig {
    #[serde(rename = "PingInterval")]
    pub ping_interval: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct WsEndpointResp {
    pub code: i32,
    #[serde(default)]
    pub msg: Option<String>,
    #[serde(default)]
    pub data: Option<WsEndpoint>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct WsEndpoint {
    #[serde(rename = "URL")]
    pub url: String,
    #[serde(rename = "ClientConfig")]
    pub client_config: Option<WsClientConfig>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct LarkEvent {
    pub header: LarkEventHeader,
    pub event: serde_json::Value,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct LarkEventHeader {
    pub event_type: String,
    #[allow(dead_code)]
    pub event_id: String,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct MsgReceivePayload {
    pub sender: LarkSender,
    pub message: LarkMessage,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct LarkSender {
    pub sender_id: LarkSenderId,
    #[serde(default)]
    pub sender_type: String,
}

#[derive(Debug, serde::Deserialize, Default)]
pub(crate) struct LarkSenderId {
    pub open_id: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct LarkMessage {
    pub message_id: String,
    pub chat_id: String,
    pub chat_type: String,
    pub message_type: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub mentions: Vec<serde_json::Value>,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;
