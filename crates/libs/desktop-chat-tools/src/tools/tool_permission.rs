use serde_json::Value;

use super::canonical_tool_name;
use super::tool_meta::tool_inline_summary;
use super::tool_parse::{tool_call_id_from_raw, tool_error_text, tool_status, tool_summary_text};

pub fn pending_permission_targets_message(
    request: Option<&gateway_interaction::PendingPermissionRequestDto>,
    message_id: Option<&str>,
) -> bool {
    let Some(request) = request else {
        return false;
    };
    let Some(tool_meta) = request.tool.as_ref() else {
        return false;
    };
    let Some(message_id) = message_id else {
        return false;
    };

    tool_meta.message_id == message_id
}

pub fn pending_permission_targets_tool_call(
    request: Option<&gateway_interaction::PendingPermissionRequestDto>,
    message_id: Option<&str>,
    raw: &str,
) -> bool {
    let Some(request) = request else {
        return false;
    };
    let Some(tool_meta) = request.tool.as_ref() else {
        return false;
    };
    let Some(message_id) = message_id else {
        return false;
    };
    if tool_meta.message_id != message_id {
        return false;
    }

    let expected_call_id = tool_meta.call_id.trim();
    if expected_call_id.is_empty() {
        return false;
    }

    tool_call_id_from_raw(raw).as_deref() == Some(expected_call_id)
}

pub fn pending_permission_request_for_tool_call<'a>(
    requests: &'a [gateway_interaction::PendingPermissionRequestDto],
    message_id: Option<&str>,
    raw: &str,
) -> Option<&'a gateway_interaction::PendingPermissionRequestDto> {
    let message_id = message_id?;

    if let Some(request) = requests
        .iter()
        .find(|request| pending_permission_targets_tool_call(Some(request), Some(message_id), raw))
    {
        return Some(request);
    }

    let mut message_matches = requests
        .iter()
        .filter(|request| pending_permission_targets_message(Some(request), Some(message_id)));
    let first = message_matches.next()?;
    if message_matches.next().is_none() && tool_call_id_from_raw(raw).is_none() {
        return Some(first);
    }

    None
}

pub fn pending_permission_request_for_message<'a>(
    requests: &'a [gateway_interaction::PendingPermissionRequestDto],
    message_id: Option<&str>,
) -> Option<&'a gateway_interaction::PendingPermissionRequestDto> {
    let message_id = message_id?;

    let mut matches = requests
        .iter()
        .filter(|request| pending_permission_targets_message(Some(request), Some(message_id)));
    let first = matches.next()?;
    if matches.next().is_none() { Some(first) } else { None }
}

pub fn pending_permission_badge_label(
    i18n: desktop_i18n::I18n,
    requests: &[gateway_interaction::PendingPermissionRequestDto],
    current_request_id: Option<&str>,
) -> String {
    if requests.len() <= 1 {
        return i18n.__("当前审批").to_string();
    }

    let current_idx = current_request_id
        .and_then(|request_id| requests.iter().position(|request| request.id == request_id))
        .map(|idx| idx + 1)
        .unwrap_or(1);
    i18n.format("当前审批 %u/%u", &[current_idx.into(), requests.len().into()])
        .expect("valid approval counter template")
}

pub fn pending_permission_request_badge_label(
    i18n: desktop_i18n::I18n,
    requests: &[gateway_interaction::PendingPermissionRequestDto],
    request_id: &str,
) -> String {
    if requests.len() <= 1 {
        return i18n.__("当前审批").to_string();
    }

    let request_idx = requests
        .iter()
        .position(|request| request.id == request_id)
        .map(|idx| idx + 1)
        .unwrap_or(1);
    i18n.format("待审批 %u/%u", &[request_idx.into(), requests.len().into()])
        .expect("valid pending approval template")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolPermissionState {
    ApprovalRequired,
    Rejected,
}

pub fn tool_permission_state(
    tool_name: &str,
    value: &Value,
) -> Option<ToolPermissionState> {
    if !matches!(tool_status(value), "error" | "denied") {
        return None;
    }

    let error_text = tool_error_text(value).unwrap_or_default();
    let summary_text = tool_summary_text(value).unwrap_or_default();
    let permission_reason = value
        .get("permission_request")
        .and_then(|item| item.get("reason"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or_default();
    let permission_warning = value
        .get("permission_request")
        .and_then(|item| item.get("warning"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or_default();
    let combined =
        [error_text.as_str(), summary_text.as_str(), permission_reason, permission_warning]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    let lower = combined.to_ascii_lowercase();

    if lower.contains("approval required")
        || lower.contains("requires user approval")
        || lower.contains("requires approval from supervisor")
        || lower.contains("interactive approval required")
    {
        return Some(ToolPermissionState::ApprovalRequired);
    }

    if lower.contains("denied by user")
        || lower.contains("permission denied")
        || lower.contains("access denied")
        || lower.contains("not allowed")
        || lower.contains("forbidden")
        || lower.contains("权限不足")
        || lower.contains("用户拒绝授权")
    {
        return Some(ToolPermissionState::Rejected);
    }

    match canonical_tool_name(tool_name) {
        "write" | "file_write" | "file_edit" | "notebook_edit" | "apply_patch" | "skill"
            if tool_status(value) == "denied" =>
        {
            Some(ToolPermissionState::Rejected)
        }
        _ => None,
    }
}

pub fn tool_permission_summary(
    tool_name: &str,
    value: &Value,
) -> Option<&'static str> {
    match tool_permission_state(tool_name, value)? {
        ToolPermissionState::ApprovalRequired => Some("需要权限批准"),
        ToolPermissionState::Rejected => Some("权限已拒绝"),
    }
}

pub fn tool_permission_detail_text(
    tool_name: &str,
    value: &Value,
) -> Option<String> {
    let request = value.get("permission_request")?;
    let reason = request
        .get("reason")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let warning = request
        .get("warning")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let target = request
        .get("updated_input")
        .and_then(|input| permission_request_input_summary(tool_name, input));

    let mut lines = Vec::new();
    if let Some(reason) = reason {
        lines.push(format!("原因：{reason}"));
    }
    if let Some(warning) = warning {
        lines.push(format!("提示：{warning}"));
    }
    if let Some(target) = target {
        lines.push(format!("目标：{target}"));
    }

    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub fn tool_permission_error_text(
    tool_name: &str,
    value: &Value,
) -> Option<String> {
    let detail = tool_permission_detail_text(tool_name, value).unwrap_or_default();
    let error = tool_error_text(value).unwrap_or_default();
    let detail = detail.trim();
    let error = error.trim();

    match (detail.is_empty(), error.is_empty()) {
        (true, true) => None,
        (false, true) => Some(detail.to_string()),
        (true, false) => Some(error.to_string()),
        (false, false) => Some(format!("{detail}\n{error}")),
    }
}

pub fn tool_permission_target_summary(
    tool_name: &str,
    value: &Value,
) -> Option<String> {
    value
        .get("permission_request")
        .and_then(|request| request.get("updated_input"))
        .and_then(|input| permission_request_input_summary(tool_name, input))
}

#[cfg(test)]
pub fn tool_permission_title(
    base_title: &str,
    state: ToolPermissionState,
) -> String {
    match state {
        ToolPermissionState::ApprovalRequired => format!("{base_title}待批准"),
        ToolPermissionState::Rejected => format!("{base_title}已拒绝"),
    }
}

fn permission_request_input_summary(
    tool_name: &str,
    input: &Value,
) -> Option<String> {
    let raw_input = match input {
        Value::Null => return None,
        Value::String(text) => text.clone(),
        other => serde_json::to_string(other).ok()?,
    };

    if let Some(summary) = tool_inline_summary(tool_name, &raw_input)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
    {
        return Some(summary.chars().take(80).collect());
    }

    match input {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() { None } else { Some(trimmed.chars().take(80).collect()) }
        }
        _ => None,
    }
}

pub fn localized_tool_permission_title(
    i18n: desktop_i18n::I18n,
    base_title: &str,
    state: ToolPermissionState,
) -> String {
    let source = match state {
        ToolPermissionState::ApprovalRequired => "%s待批准",
        ToolPermissionState::Rejected => "%s已拒绝",
    };
    i18n.format(source, &[i18n.__(base_title).into()]).expect("valid permission title template")
}

pub fn localized_tool_permission_detail_text(
    i18n: desktop_i18n::I18n,
    tool_name: &str,
    value: &Value,
) -> Option<String> {
    let request = value.get("permission_request")?;
    let reason = request
        .get("reason")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let warning = request
        .get("warning")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let target = request
        .get("updated_input")
        .and_then(|input| permission_request_input_summary(tool_name, input));

    let mut lines = Vec::new();
    if let Some(reason) = reason {
        lines.push(
            i18n.format("原因：%s", &[reason.into()]).expect("valid permission detail template"),
        );
    }
    if let Some(warning) = warning {
        lines.push(
            i18n.format("提示：%s", &[warning.into()]).expect("valid permission detail template"),
        );
    }
    if let Some(target) = target {
        lines.push(
            i18n.format("目标：%s", &[target.into()]).expect("valid permission detail template"),
        );
    }

    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub fn localized_tool_permission_error_text(
    i18n: desktop_i18n::I18n,
    tool_name: &str,
    value: &Value,
) -> Option<String> {
    let detail = localized_tool_permission_detail_text(i18n, tool_name, value).unwrap_or_default();
    let error = tool_error_text(value).unwrap_or_default();
    let detail = detail.trim();
    let error = error.trim();

    match (detail.is_empty(), error.is_empty()) {
        (true, true) => None,
        (false, true) => Some(detail.to_string()),
        (true, false) => Some(error.to_string()),
        (false, false) => Some(format!("{detail}\n{error}")),
    }
}
