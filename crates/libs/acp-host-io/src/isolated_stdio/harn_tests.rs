use super::*;

#[test]
fn harn_restricted_launch_refuses_missing_or_redirected_config_before_spawn() {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    std::fs::create_dir(&config).unwrap();
    let prepare = || {
        super::prepare(
            Path::new("/missing/native"),
            root.path(),
            root.path(),
            &config,
            Path::new("/missing/relay.sock"),
        )
    };
    assert!(prepare().is_err());
    for name in ["harn.json", "providers.toml", "agent.harn"] {
        std::fs::write(config.join(name), "fixture").unwrap();
    }
    std::fs::remove_file(config.join("providers.toml")).unwrap();
    std::os::unix::fs::symlink(config.join("harn.json"), config.join("providers.toml")).unwrap();
    assert!(prepare().is_err());
    std::fs::remove_file(config.join("providers.toml")).unwrap();
    std::fs::write(config.join("providers.toml"), "fixture").unwrap();
    std::fs::write(config.join("unexpected"), "fixture").unwrap();
    let error = prepare().unwrap_err();
    assert!(error.to_string().contains("Unexpected Harn restricted configuration"));
}
