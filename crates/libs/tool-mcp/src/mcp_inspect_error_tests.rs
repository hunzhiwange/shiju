use super::summarize_error;

#[test]
fn summarize_error_uses_the_outer_context() {
    let error = anyhow::anyhow!("connection refused").context("failed to inspect server");

    assert_eq!(summarize_error(&error), "failed to inspect server");
}
