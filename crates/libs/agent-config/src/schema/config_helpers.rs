use std::path::Path;

pub fn config_dir_creation_error(path: &Path) -> String {
    format!(
        "Failed to create config directory: {}. If running as an OpenRC service, \
         ensure this path is writable by user 'vibewindow'.",
        path.display()
    )
}

pub fn read_codex_openai_api_key() -> Option<String> {
    let home = crate::runtime_home::config_home().ok()?;

    let auth_path = home.join(".codex").join("auth.json");

    let raw = std::fs::read_to_string(auth_path).ok()?;

    let parsed: serde_json::Value = serde_json::from_str(&raw).ok()?;

    parsed
        .get("OPENAI_API_KEY")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}
