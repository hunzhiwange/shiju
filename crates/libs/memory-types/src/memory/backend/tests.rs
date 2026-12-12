use super::*;

#[test]
fn classify_known_backends() {
    assert_eq!(classify_memory_backend("sqlite"), MemoryBackendKind::Sqlite);
    assert_eq!(classify_memory_backend("postgres"), MemoryBackendKind::Postgres);
    assert_eq!(classify_memory_backend("markdown"), MemoryBackendKind::Markdown);
    assert_eq!(classify_memory_backend("none"), MemoryBackendKind::None);
}

#[test]
fn classify_unknown_backend() {
    assert_eq!(classify_memory_backend("redis"), MemoryBackendKind::Unknown);
    assert_eq!(classify_memory_backend(" SQLITE "), MemoryBackendKind::Unknown);
}

#[test]
fn default_backend_key_is_sqlite() {
    assert_eq!(default_memory_backend_key(), "sqlite");
}

#[test]
fn default_backend_matches_first_selectable_profile() {
    let default_profile = memory_backend_profile(default_memory_backend_key());
    let first_selectable = selectable_memory_backends()
        .first()
        .expect("at least one memory backend should be selectable");

    assert_eq!(&default_profile, first_selectable);
}

#[test]
fn selectable_backends_are_stable_user_facing_choices() {
    let keys: Vec<_> = selectable_memory_backends().iter().map(|profile| profile.key).collect();

    assert_eq!(keys, vec!["sqlite", "markdown", "none"]);
}

#[test]
fn unknown_profile_preserves_extensibility_defaults() {
    let profile = memory_backend_profile("custom-memory");
    assert_eq!(profile.key, "custom");
    assert!(profile.auto_save_default);
    assert!(!profile.uses_sqlite_hygiene);
}

#[test]
fn invalid_backend_spellings_use_custom_profile() {
    let custom_profile = memory_backend_profile("custom-memory");
    for backend in ["", " SQLITE ", "POSTGRES", "unregistered"] {
        assert_eq!(memory_backend_profile(backend), custom_profile, "backend={backend:?}");
    }
}

#[test]
fn profiles_cover_all_classified_backends() {
    let cases = [
        ("sqlite", "sqlite", true, true, true, false),
        ("postgres", "postgres", true, false, false, true),
        ("markdown", "markdown", true, false, false, false),
        ("none", "none", false, false, false, false),
        ("custom-backend", "custom", true, false, false, false),
    ];

    for (
        input,
        expected_key,
        auto_save_default,
        uses_sqlite_hygiene,
        sqlite_based,
        optional_dependency,
    ) in cases
    {
        let profile = memory_backend_profile(input);

        assert_eq!(profile.key, expected_key, "input={input}");
        assert_eq!(profile.auto_save_default, auto_save_default, "input={input}");
        assert_eq!(profile.uses_sqlite_hygiene, uses_sqlite_hygiene, "input={input}");
        assert_eq!(profile.sqlite_based, sqlite_based, "input={input}");
        assert_eq!(profile.optional_dependency, optional_dependency, "input={input}");
        assert!(!profile.label.trim().is_empty(), "input={input}");
    }
}
