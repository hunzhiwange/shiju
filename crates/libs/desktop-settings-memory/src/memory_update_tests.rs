use super::memory_update::normalize_backend;

#[test]
fn normalize_backend_accepts_supported_values_and_normalizes_aliases() {
    for backend in ["sqlite", "postgres", "markdown", "none"] {
        assert_eq!(normalize_backend(backend), backend);
    }

    assert_eq!(normalize_backend("  POSTGRES  "), "postgres");
    assert_eq!(normalize_backend(" NULL "), "none");
    assert_eq!(normalize_backend("unknown"), "none");
    assert_eq!(normalize_backend("  "), "none");
}
