//! CLI 二进制的共享启动入口。

pub use cli_bootstrap::run;

/// Keep local model relay traffic on loopback when the HTTP client reads macOS proxy settings.
///
/// # Safety
/// Call at process entry, before spawning any threads that can read the environment.
#[cfg(target_os = "macos")]
pub unsafe fn exclude_model_relay_from_proxy() {
    // Keep the lowercase key when the uppercase override is absent. The latter
    // also overrides stored ShiJu proxy settings during configuration loading.
    let (key, exclusions) = match std::env::var("NO_PROXY") {
        Ok(exclusions) => ("NO_PROXY", exclusions),
        Err(_) => ("no_proxy", std::env::var("no_proxy").unwrap_or_default()),
    };
    if exclusions.split(',').any(|entry| matches!(entry.trim(), "127.0.0.1" | "*")) {
        return;
    }
    let exclusions = if exclusions.is_empty() {
        "127.0.0.1".into()
    } else {
        format!("{exclusions},127.0.0.1")
    };
    // SAFETY: The caller guarantees process startup is still single threaded.
    unsafe { std::env::set_var(key, exclusions) };
}
