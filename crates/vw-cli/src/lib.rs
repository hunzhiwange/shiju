pub use cli_bootstrap::run;
#[cfg(unix)]
pub use cli_bootstrap::try_run_workbench_pty_host;

#[cfg(target_os = "macos")]
pub unsafe fn exclude_model_relay_from_proxy() {
    let (key, exclusions) = match std::env::var("NO_PROXY") {
        Ok(exclusions) => ("NO_PROXY", exclusions),
        Err(_) => ("no_proxy", std::env::var("no_proxy").unwrap_or_default()),
    };
    if exclusions.split(',').any(|entry| matches!(entry.trim(), "127.0.0.1" | "*")) {
        return;
    }
    let exclusions =
        if exclusions.is_empty() { "127.0.0.1".into() } else { format!("{exclusions},127.0.0.1") };
    unsafe { std::env::set_var(key, exclusions) };
}
