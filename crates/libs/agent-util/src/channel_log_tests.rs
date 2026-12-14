use super::truncate_with_ellipsis;

#[test]
fn channel_log_truncation_is_utf8_safe_for_multibyte_text() {
    let msg = "Hello from VibeWindow 🌍. Current status is healthy, and café-style UTF-8 text stays safe in logs.";

    let result =
        std::panic::catch_unwind(|| truncate_with_ellipsis(msg, 80));
    assert!(result.is_ok(), "truncate_with_ellipsis should never panic on UTF-8");

    let truncated = result.unwrap();
    assert!(truncated.is_char_boundary(truncated.len()));
}
