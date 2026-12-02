//! Catalog import into the native Claude Desktop profile format.
use serde_json::{Value, json};
use vw_api_app_identity::AppId;
use vw_api_app_provider_base::{AppProviderWrite, ProviderProtocol};
use vw_api_app_provider_profiles::claude_desktop::{ClaudeDesktopConfig, ClaudeDesktopProfile};

const CLAUDE_MODEL_FIELDS: [&str; 5] = [
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
];

fn atom(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value == value.trim()
        && value.len() <= max
        && !value.chars().any(char::is_control)
}
fn model_id(value: &str) -> bool {
    atom(value, 256)
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
}
const ROLES: [&str; 4] = ["sonnet", "opus", "fable", "haiku"];

fn claude_role(value: &str) -> Option<(&'static str, &str)> {
    fn strip_ascii_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
        let head = value.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix).then(|| &value[prefix.len()..])
    }

    let id = strip_ascii_prefix(value, "anthropic/").unwrap_or(value);
    let (role, version) = strip_ascii_prefix(id, "claude-")?.split_once('-')?;
    ROLES
        .into_iter()
        .find(|known| !version.is_empty() && known.eq_ignore_ascii_case(role))
        .map(|known| (known, version))
}

fn claude_safe(value: &str) -> bool {
    model_id(value) && claude_role(value).is_some()
}
pub fn import_row(source: &Value) -> Result<Option<Value>, String> {
    let mut source = source.clone();
    if !source.is_object() {
        return Err("invalid provider record".into());
    }
    // The original generic provider API stores a typed profile rather than native settings.
    if source.get("settingsConfig").is_none() {
        let mut fields = source.clone();
        fields.as_object_mut().expect("validated object").retain(|key, _| {
            matches!(key.as_str(), "name" | "protocol" | "apiKey" | "baseUrl" | "model")
        });
        let Ok(profile) = serde_json::from_value::<AppProviderWrite>(fields) else {
            return Ok(None);
        };
        if profile.protocol != ProviderProtocol::Anthropic
            || super::validate_profile(AppId::Claude, &profile).is_err()
        {
            return Ok(None);
        }
        source["settingsConfig"] = json!({"env":{"ANTHROPIC_BASE_URL":profile.base_url,"ANTHROPIC_AUTH_TOKEN":profile.api_key,"ANTHROPIC_MODEL":profile.model}});
    }
    if source.pointer("/meta/authBinding").is_some()
        || source.pointer("/meta/providerType").is_some()
        || source.pointer("/meta/liveConfigManaged") == Some(&json!(true))
        || source.pointer("/meta/isFullUrl") == Some(&json!(true))
        || source.pointer("/claude/config/kind").is_some_and(|v| v != "third_party")
    {
        return Ok(None);
    }
    let format = match source.pointer("/meta/apiFormat") {
        None => "anthropic",
        Some(Value::String(value)) => value.as_str(),
        _ => return Err("invalid provider API format".into()),
    };
    if !matches!(format, "" | "anthropic") {
        return Ok(None);
    }
    let Some(env) = source.pointer("/settingsConfig/env").and_then(Value::as_object) else {
        return Ok(None);
    };
    if [
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "ANTHROPIC_BEDROCK_BASE_URL",
        "ANTHROPIC_VERTEX_BASE_URL",
    ]
    .iter()
    .any(|key| env.contains_key(*key))
    {
        return Ok(None);
    }
    let get =
        |key: &str| env.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let Some(base) = get("ANTHROPIC_BASE_URL") else { return Ok(None) };
    let Some(token) = get("ANTHROPIC_AUTH_TOKEN") else { return Ok(None) };
    let Some(name) = source.get("name").and_then(Value::as_str) else { return Ok(None) };
    let profile = ClaudeDesktopProfile {
        name: name.into(),
        config: ClaudeDesktopConfig::ThirdParty { base_url: base.into(), auth_token: token.into() },
    };
    if super::claude_desktop::settings(&profile).is_err() {
        return Ok(None);
    }
    // Refuse masked credentials at the import boundary too.
    if matches!(token, "[redacted]" | "<redacted>") || token.chars().all(|c| matches!(c, '*' | '•'))
    {
        return Ok(None);
    }
    if CLAUDE_MODEL_FIELDS.iter().any(|key| {
        env.get(*key).is_some_and(|value| {
            value
                .as_str()
                .is_none_or(|model| !model.trim().is_empty() && !claude_safe(model.trim()))
        })
    }) {
        return Ok(None);
    }
    let object = source.as_object_mut().ok_or("invalid provider record")?;
    for name in ["apiKey", "baseUrl", "protocol", "model", "requestOptions", "claude"] {
        object.remove(name);
    }
    object.insert(
        "claude_desktop".into(),
        serde_json::to_value(profile).map_err(|_| "invalid provider profile")?,
    );
    Ok(Some(source))
}
