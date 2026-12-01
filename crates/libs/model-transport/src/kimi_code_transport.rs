//! Normalize the Kimi Code thinking contract after the gateway selects a subscription key.

use axum::http::StatusCode;
use model_protocols::ModelProtocol;
use model_types::{Model, ReasoningOption};
use serde_json::{Value, json};

pub(super) fn effort(
    request: &Value,
    protocol: ModelProtocol,
    model: &Model,
) -> Result<Option<&'static str>, StatusCode> {
    let bad = StatusCode::BAD_REQUEST;
    let limits = model.capabilities.reasoning_options.as_deref().unwrap_or_default();
    let thinking = &request["thinking"];
    let reasoning = &request["reasoning"];
    let output = &request["output_config"];
    if !request["enable_thinking"].is_null()
        || thinking.as_object().is_some_and(|object| {
            object.keys().any(|key| !matches!(key.as_str(), "type" | "effort" | "keep"))
        })
        || !reasoning.is_null()
            && (protocol != ModelProtocol::Responses
                || !reasoning.as_object().is_some_and(|object| {
                    object.keys().all(|key| matches!(key.as_str(), "effort" | "summary"))
                }))
        || !output.is_null() && (protocol != ModelProtocol::Messages || !output.is_object())
        || protocol == ModelProtocol::Responses && !thinking.is_null()
    {
        return Err(bad);
    }
    let disabled = thinking == false || thinking["type"] == "disabled";
    let enabled = matches!(thinking["type"].as_str(), Some("enabled" | "adaptive"));
    if !thinking.is_null() && !disabled && !enabled {
        return Err(bad);
    }
    let native = match protocol {
        ModelProtocol::Chat => &thinking["effort"],
        ModelProtocol::Responses => &reasoning["effort"],
        ModelProtocol::Messages => &output["effort"],
        ModelProtocol::Gemini => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    };
    let mut requested = None;
    for value in [native, &request["reasoning_effort"]] {
        if value.is_null() {
            continue;
        }
        let level = match value.as_str() {
            Some("none" | "off" | "disabled") => "none",
            Some("low" | "minimum" | "minimal" | "light") => "low",
            Some("medium" | "high") => "high",
            Some("ultra" | "xhigh" | "max") => "max",
            _ => return Err(bad),
        };
        if requested.is_some_and(|prior| prior != level) {
            return Err(bad);
        }
        requested = Some(level);
    }
    if (disabled && requested.is_some_and(|level| level != "none"))
        || (enabled && requested == Some("none"))
    {
        return Err(bad);
    }
    let level = if disabled { Some("none") } else { requested };
    if let Some(level) = level {
        let allowed = limits.iter().any(|option| {
            matches!(option, ReasoningOption::Effort { values } if values.iter().any(|value| value == level))
        });
        if !model.capabilities.reasoning || !allowed {
            return Err(bad);
        }
    }
    Ok(level.or(enabled.then_some("enabled")))
}

pub(super) fn apply(
    body: &mut Value,
    protocol: ModelProtocol,
    effort: &str,
) -> Result<(), StatusCode> {
    let object = body.as_object_mut().ok_or(StatusCode::BAD_REQUEST)?;
    object.remove("reasoning_effort");
    let thinking_type = if effort == "none" { "disabled" } else { "enabled" };
    match protocol {
        ModelProtocol::Chat => {
            let keep = body["thinking"]["keep"].clone();
            body["thinking"] = json!({"type": thinking_type});
            if !keep.is_null() {
                body["thinking"]["keep"] = keep;
            }
            if !matches!(effort, "none" | "enabled") {
                body["thinking"]["effort"] = effort.into();
            }
        }
        ModelProtocol::Messages => {
            body["thinking"] = json!({"type": thinking_type});
            if let Some(config) = body["output_config"].as_object_mut() {
                config.remove("effort");
            }
            if !matches!(effort, "none" | "enabled") {
                set_effort(body, "output_config", effort)?;
            }
        }
        ModelProtocol::Responses => {
            if effort != "enabled" {
                set_effort(body, "reasoning", effort)?;
            }
        }
        ModelProtocol::Gemini => return Err(StatusCode::UNPROCESSABLE_ENTITY),
    }
    Ok(())
}

fn set_effort(body: &mut Value, key: &str, effort: &str) -> Result<(), StatusCode> {
    if body[key].is_null() {
        body[key] = json!({});
    }
    body[key]
        .as_object_mut()
        .ok_or(StatusCode::BAD_REQUEST)?
        .insert("effort".into(), effort.into());
    Ok(())
}
