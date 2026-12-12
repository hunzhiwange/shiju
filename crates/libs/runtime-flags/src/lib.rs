use std::env;
use std::sync::LazyLock;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;
#[cfg(test)]
mod tests;

fn env_string(key: &str) -> Option<String> {
    env::var_os(key).map(|v| v.to_string_lossy().to_string())
}

fn truthy(key: &str) -> bool {
    let Some(value) = env_string(key) else {
        return false;
    };
    let value = value.to_ascii_lowercase();
    value == "true" || value == "1"
}

fn number(key: &str) -> Option<u64> {
    let value = env_string(key)?;
    let parsed = value.parse::<i64>().ok()?;
    if parsed > 0 { Some(parsed as u64) } else { None }
}

pub static VIBEWINDOW_AUTO_SHARE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_AUTO_SHARE"));

pub static VIBEWINDOW_GIT_BASH_PATH: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_GIT_BASH_PATH"));

pub static VIBEWINDOW_CONFIG: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_CONFIG"));

pub static VIBEWINDOW_CONFIG_CONTENT: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_CONFIG_CONTENT"));

pub static VIBEWINDOW_DISABLE_AUTOUPDATE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_AUTOUPDATE"));

pub static VIBEWINDOW_DISABLE_PRUNE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_PRUNE"));

pub static VIBEWINDOW_DISABLE_TERMINAL_TITLE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_TERMINAL_TITLE"));

pub static VIBEWINDOW_PERMISSION: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_PERMISSION"));

pub static VIBEWINDOW_DISABLE_DEFAULT_PLUGINS: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_DEFAULT_PLUGINS"));

pub static VIBEWINDOW_DISABLE_LSP_DOWNLOAD: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_LSP_DOWNLOAD"));

pub static VIBEWINDOW_ENABLE_EXPERIMENTAL_MODELS: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_ENABLE_EXPERIMENTAL_MODELS"));

pub static VIBEWINDOW_DISABLE_AUTOCOMPACT: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_AUTOCOMPACT"));

pub static VIBEWINDOW_DISABLE_CLAUDE_CODE: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE"));

pub static VIBEWINDOW_DISABLE_CLAUDE_CODE_PROMPT: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE || truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE_PROMPT")
});

pub static VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE || truthy("VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS")
});

pub static VIBEWINDOW_DISABLE_EXTERNAL_SKILLS: LazyLock<bool> = LazyLock::new(|| {
    *VIBEWINDOW_DISABLE_CLAUDE_CODE_SKILLS || truthy("VIBEWINDOW_DISABLE_EXTERNAL_SKILLS")
});

pub static VIBEWINDOW_FAKE_VCS: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_FAKE_VCS"));

pub static VIBEWINDOW_SERVER_PASSWORD: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_SERVER_PASSWORD"));

pub static VIBEWINDOW_SERVER_USERNAME: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_SERVER_USERNAME"));

pub static VIBEWINDOW_EXPERIMENTAL: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL"));

pub static VIBEWINDOW_EXPERIMENTAL_FILEWATCHER: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_FILEWATCHER"));

pub static VIBEWINDOW_EXPERIMENTAL_DISABLE_FILEWATCHER: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_DISABLE_FILEWATCHER"));

pub static VIBEWINDOW_EXPERIMENTAL_ICON_DISCOVERY: LazyLock<bool> =
    LazyLock::new(|| *VIBEWINDOW_EXPERIMENTAL || truthy("VIBEWINDOW_EXPERIMENTAL_ICON_DISCOVERY"));

pub static VIBEWINDOW_EXPERIMENTAL_DISABLE_COPY_ON_SELECT: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_DISABLE_COPY_ON_SELECT"));

pub static VIBEWINDOW_ENABLE_EXA: LazyLock<bool> = LazyLock::new(|| {
    truthy("VIBEWINDOW_ENABLE_EXA")
        || *VIBEWINDOW_EXPERIMENTAL
        || truthy("VIBEWINDOW_EXPERIMENTAL_EXA")
});

pub static VIBEWINDOW_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS: LazyLock<Option<u64>> =
    LazyLock::new(|| number("VIBEWINDOW_EXPERIMENTAL_BASH_DEFAULT_TIMEOUT_MS"));

pub static VIBEWINDOW_EXPERIMENTAL_OUTPUT_TOKEN_MAX: LazyLock<Option<u64>> =
    LazyLock::new(|| number("VIBEWINDOW_EXPERIMENTAL_OUTPUT_TOKEN_MAX"));

pub static VIBEWINDOW_EXPERIMENTAL_OXFMT: LazyLock<bool> =
    LazyLock::new(|| *VIBEWINDOW_EXPERIMENTAL || truthy("VIBEWINDOW_EXPERIMENTAL_OXFMT"));

pub static VIBEWINDOW_EXPERIMENTAL_LSP_TY: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_LSP_TY"));

pub static VIBEWINDOW_DISABLE_FILETIME_CHECK: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_DISABLE_FILETIME_CHECK"));

pub static VIBEWINDOW_EXPERIMENTAL_MARKDOWN: LazyLock<bool> =
    LazyLock::new(|| truthy("VIBEWINDOW_EXPERIMENTAL_MARKDOWN"));

pub static VIBEWINDOW_MODELS_PATH: LazyLock<Option<String>> =
    LazyLock::new(|| env_string("VIBEWINDOW_MODELS_PATH"));

pub fn vibewindow_disable_project_config() -> bool {
    truthy("VIBEWINDOW_DISABLE_PROJECT_CONFIG")
}

pub fn vibewindow_config_dir() -> Option<String> {
    env_string("VIBEWINDOW_CONFIG_DIR")
}

pub fn vibewindow_client() -> String {
    env_string("VIBEWINDOW_CLIENT").unwrap_or_else(|| "cli".to_string())
}
