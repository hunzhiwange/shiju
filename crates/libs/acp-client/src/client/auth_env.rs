use super::*;

pub(super) fn build_agent_environment(
    auth_credentials: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut env = HashMap::new();
    for (method_id, credential) in auth_credentials {
        if credential.trim().is_empty() {
            continue;
        }

        if !method_id.contains('=') && !method_id.contains('\0') {
            env.entry(method_id.clone()).or_insert_with(|| credential.clone());
        }

        if let Some(normalized) = to_env_token(method_id) {
            env.entry(format!("VWACP_AUTH_{normalized}")).or_insert_with(|| credential.clone());
            env.entry(normalized).or_insert_with(|| credential.clone());
        }
    }
    env
}

pub(super) fn read_env_credential(method_id: &str) -> Option<String> {
    auth_env_keys(method_id)
        .into_iter()
        .find_map(|key| std::env::var(&key).ok().filter(|value| !value.trim().is_empty()))
}

fn auth_env_keys(method_id: &str) -> Vec<String> {
    let mut keys = vec![method_id.to_string()];
    if let Some(token) = to_env_token(method_id) {
        keys.push(token.clone());
        keys.push(format!("VWACP_AUTH_{token}"));
    }
    keys
}

pub(super) fn to_env_token(value: &str) -> Option<String> {
    let token = value
        .trim()
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_ascii_uppercase();

    if token.is_empty() { None } else { Some(token) }
}

pub(super) fn basename_token(command: &str) -> String {
    Path::new(command)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(command)
        .to_ascii_lowercase()
}
