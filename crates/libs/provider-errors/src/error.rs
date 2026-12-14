use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiCallError {
    pub message: String,
    #[serde(default)]
    pub status_code: Option<u16>,
    #[serde(default)]
    pub is_retryable: bool,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub response_headers: Option<HashMap<String, String>>,
    #[serde(default)]
    pub response_body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParsedStreamError {
    ContextOverflow { message: String, response_body: String },
    ApiError { message: String, is_retryable: bool, response_body: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParsedApiCallError {
    ContextOverflow {
        message: String,
        response_body: Option<String>,
    },
    ApiError {
        message: String,
        #[serde(default)]
        status_code: Option<u16>,
        is_retryable: bool,
        #[serde(default)]
        response_headers: Option<HashMap<String, String>>,
        #[serde(default)]
        response_body: Option<String>,
        #[serde(default)]
        metadata: Option<HashMap<String, String>>,
    },
}

fn overflow_patterns() -> &'static [&'static str] {
    &[
        "prompt is too long",
        "input is too long for requested model",
        "exceeds the context window",
        "input token count",
        "maximum prompt length is",
        "reduce the length of the messages",
        "maximum context length is",
        "exceeds the available context size",
        "greater than the context length",
        "context window exceeds limit",
        "exceeded model token limit",
        "context_length_exceeded",
    ]
}

fn is_overflow(message: &str) -> bool {
    let msg = message.to_ascii_lowercase();
    if overflow_patterns().iter().any(|p| msg.contains(p)) {
        return true;
    }
    if msg.starts_with("400") && msg.contains("(no body)") {
        return true;
    }
    msg.starts_with("413") && msg.contains("(no body)")
}

fn is_openai_error_retryable(e: &ApiCallError) -> bool {
    let Some(status) = e.status_code else {
        return e.is_retryable;
    };
    status == 404 || e.is_retryable
}

fn is_alibaba_market_activation_error(message: &str) -> bool {
    let normalized = message.to_ascii_lowercase();
    normalized.contains("aliyun market app does not exist")
        || normalized.contains("may not have activated the service")
}

fn transform_message(provider_id: &str, message: &str, status_code: Option<u16>) -> String {
    if provider_id.contains("github-copilot") && status_code == Some(403) {
        return "请重新对 copilot provider 进行认证，以确保凭据可用。".to_string();
    }
    if provider_id == "alibaba-cn" && is_alibaba_market_activation_error(message) {
        return "当前阿里云账号未开通该云市场模型。请先在阿里云侧激活对应的 siliconflow 市场应用，或改用 siliconflow-cn provider 下的对应模型。".to_string();
    }
    message.to_string()
}

fn json(input: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(input).ok().filter(|v| v.is_object())
}

pub fn parse_stream_error(input: &str) -> Option<ParsedStreamError> {
    let body = json(input)?;
    if body.get("type")?.as_str()? != "error" {
        return None;
    }
    let response_body = serde_json::to_string(&body).ok()?;
    let code = body.get("error").and_then(|e| e.get("code")).and_then(|v| v.as_str());
    match code {
        Some("context_length_exceeded") => Some(ParsedStreamError::ContextOverflow {
            message: "输入超出该模型的上下文窗口".to_string(),
            response_body,
        }),
        Some("insufficient_quota") => Some(ParsedStreamError::ApiError {
            message: "配额已用尽，请检查套餐与计费信息。".to_string(),
            is_retryable: false,
            response_body,
        }),
        Some("usage_not_included") => Some(ParsedStreamError::ApiError {
            message:
                "要使用 Codex 与 ChatGPT 套餐，请升级到 Plus：https://chatgpt.com/explore/plus。"
                    .to_string(),
            is_retryable: false,
            response_body,
        }),
        Some("invalid_prompt") => Some(ParsedStreamError::ApiError {
            message: body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("无效的 prompt。")
                .to_string(),
            is_retryable: false,
            response_body,
        }),
        _ => None,
    }
}

pub fn parse_api_call_error(provider_id: &str, error: ApiCallError) -> ParsedApiCallError {
    let msg0 = if error.message.trim().is_empty() {
        error
            .response_body
            .clone()
            .or_else(|| error.status_code.map(|s| s.to_string()))
            .unwrap_or_else(|| "Unknown error".to_string())
    } else {
        error.message.clone()
    };
    let msg = transform_message(provider_id, &msg0, error.status_code);
    if is_overflow(&msg) {
        return ParsedApiCallError::ContextOverflow {
            message: msg,
            response_body: error.response_body,
        };
    }
    let metadata = error.url.clone().map(|u| HashMap::from([("url".to_string(), u)]));
    ParsedApiCallError::ApiError {
        message: msg,
        status_code: error.status_code,
        is_retryable: if provider_id.starts_with("openai") {
            is_openai_error_retryable(&error)
        } else {
            error.is_retryable
        },
        response_headers: error.response_headers,
        response_body: error.response_body,
        metadata,
    }
}
