use once_cell::sync::Lazy;
use std::env;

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

pub static VIBEWINDOW_MODELS_PATH: Lazy<Option<String>> =
    Lazy::new(|| env_string("VIBEWINDOW_MODELS_PATH"));

pub static VIBEWINDOW_DISABLE_MODELS_FETCH: Lazy<bool> =
    Lazy::new(|| truthy("VIBEWINDOW_DISABLE_MODELS_FETCH"));

pub static VIBEWINDOW_MODELS_URL: Lazy<Option<String>> =
    Lazy::new(|| env_string("VIBEWINDOW_MODELS_URL"));

pub fn vibewindow_client() -> String {
    env_string("VIBEWINDOW_CLIENT").unwrap_or_else(|| "cli".to_string())
}

#[cfg(test)]
#[path = "flag_tests.rs"]
mod flag_tests;
