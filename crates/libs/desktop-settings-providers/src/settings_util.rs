pub fn parse_comma_or_newline_list(input: &str) -> Vec<String> {
    input
        .split([',', '\n'])
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub use crate::models::is_provider_connected;

#[cfg(not(target_arch = "wasm32"))]
#[allow(dead_code)]
pub fn sync_save(persist: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    persist()
}

#[cfg(target_arch = "wasm32")]
#[allow(dead_code)]
pub fn sync_save(_persist: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    Ok(())
}
#[cfg(test)]
#[path = "util_tests.rs"]
mod util_tests;
