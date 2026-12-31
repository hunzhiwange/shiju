use config_ui::AppSystemSettingsConfig;
fn assert_f32_close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.001, "expected {actual} to be close to {expected}");
}
#[test]
fn normalize_system_settings_config_replaces_invalid_font_size() {
    let cfg = AppSystemSettingsConfig {
        editor_font_size: f32::NAN,
        editor_line_height: 99.0,
        editor_auto_line_height: false,
        ..AppSystemSettingsConfig::default()
    };

    let normalized = super::normalize_system_settings_config(cfg);

    assert_eq!(normalized.editor_font_size, 16.0);
    assert_eq!(normalized.editor_line_height, 99.0);
}

#[test]
fn normalize_system_settings_config_replaces_non_positive_and_infinite_font_sizes() {
    for editor_font_size in [0.0, -1.0, f32::INFINITY, f32::NEG_INFINITY] {
        let cfg = AppSystemSettingsConfig {
            editor_font_size,
            editor_line_height: 24.0,
            editor_auto_line_height: false,
            ..AppSystemSettingsConfig::default()
        };

        let normalized = super::normalize_system_settings_config(cfg);

        assert_eq!(normalized.editor_font_size, 16.0);
        assert_eq!(normalized.editor_line_height, 24.0);
    }
}

#[test]
fn normalize_system_settings_config_auto_line_height_tracks_font_size() {
    let cfg = AppSystemSettingsConfig {
        editor_font_size: 15.0,
        editor_line_height: 1.0,
        editor_auto_line_height: true,
        ..AppSystemSettingsConfig::default()
    };

    let normalized = super::normalize_system_settings_config(cfg);

    assert_eq!(normalized.editor_font_size, 15.0);
    assert_eq!(normalized.editor_line_height, 21.0);
}

#[test]
fn normalize_system_settings_config_auto_line_height_uses_repaired_font_size() {
    let cfg = AppSystemSettingsConfig {
        editor_font_size: f32::NAN,
        editor_line_height: 1.0,
        editor_auto_line_height: true,
        ..AppSystemSettingsConfig::default()
    };

    let normalized = super::normalize_system_settings_config(cfg);

    assert_eq!(normalized.editor_font_size, 16.0);
    assert_eq!(normalized.editor_line_height, 22.4);
}

#[test]
fn normalize_system_settings_config_replaces_invalid_manual_line_height() {
    for editor_line_height in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let cfg = AppSystemSettingsConfig {
            editor_font_size: 16.0,
            editor_line_height,
            editor_auto_line_height: false,
            ..AppSystemSettingsConfig::default()
        };

        let normalized = super::normalize_system_settings_config(cfg);

        assert_eq!(normalized.editor_font_size, 16.0);
        assert_eq!(normalized.editor_line_height, 19.6);
    }
}

#[test]
fn normalize_system_settings_config_replaces_overflowing_auto_line_height() {
    let cfg = AppSystemSettingsConfig {
        editor_font_size: f32::MAX,
        editor_line_height: 1.0,
        editor_auto_line_height: true,
        ..AppSystemSettingsConfig::default()
    };

    let normalized = super::normalize_system_settings_config(cfg);

    assert_eq!(normalized.editor_font_size, f32::MAX);
    assert_eq!(normalized.editor_line_height, 19.6);
}

#[test]
fn bootstrap_cache_hits_memory_and_invalidates_on_write_or_external_change() {
    use config_ui::{GatewayClientServerConfig, GatewayClientSystemSettingsConfig};

    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(tmp.path().join("sub")).expect("create sub dir");
    let path = tmp.path().join("sub").join("..").join("gateway-client-bootstrap.json");
    let normalized_path = tmp.path().join("gateway-client-bootstrap.json");

    let mut cfg_a = GatewayClientSystemSettingsConfig::default();
    cfg_a.set_servers(
        vec![GatewayClientServerConfig {
            host: "127.0.0.1".to_string(),
            port: 41001,
            ..GatewayClientServerConfig::default()
        }],
        "local".to_string(),
    );

    std::fs::write(&normalized_path, serde_json::to_string(&cfg_a).expect("serialize a"))
        .expect("write cfg_a");

    // First load reads disk once; repeated loads hit the in-memory cache with 0 extra disk reads.
    assert_eq!(super::load_gateway_client_bootstrap_from_path(&path), cfg_a);
    assert_eq!(super::bootstrap_disk_read_count(&normalized_path), 1);
    for _ in 0..5 {
        assert_eq!(super::load_gateway_client_bootstrap_from_path(&normalized_path), cfg_a);
    }
    assert_eq!(super::bootstrap_disk_read_count(&normalized_path), 1);

    // Refreshing on save updates cache immediately without triggering an extra disk read.
    let mut cfg_b = GatewayClientSystemSettingsConfig::default();
    cfg_b.set_servers(
        vec![GatewayClientServerConfig {
            host: "127.0.0.1".to_string(),
            port: 42002,
            ..GatewayClientServerConfig::default()
        }],
        "local".to_string(),
    );
    let mut staged = tempfile::NamedTempFile::new_in(tmp.path()).expect("temp file");
    serde_json::to_writer(staged.as_file_mut(), &cfg_b).expect("write cfg_b");
    staged.persist(&normalized_path).expect("persist cfg_b");
    super::refresh_gateway_client_bootstrap_cache(&normalized_path, &cfg_b);

    assert_eq!(super::load_gateway_client_bootstrap_from_path(&normalized_path), cfg_b);
    assert_eq!(super::bootstrap_disk_read_count(&normalized_path), 1);

    // External modification (changing length/mtime) invalidates the cache and reloads from disk.
    let mut cfg_c = GatewayClientSystemSettingsConfig::default();
    cfg_c.set_servers(
        vec![GatewayClientServerConfig {
            host: "external.gateway.internal".to_string(),
            port: 43003,
            ..GatewayClientServerConfig::default()
        }],
        "local".to_string(),
    );
    std::fs::write(&normalized_path, serde_json::to_string(&cfg_c).expect("serialize c"))
        .expect("write cfg_c");

    assert_eq!(super::load_gateway_client_bootstrap_from_path(&normalized_path), cfg_c);
    assert_eq!(super::bootstrap_disk_read_count(&normalized_path), 2);
    assert_eq!(super::load_gateway_client_bootstrap_from_path(&normalized_path), cfg_c);
    assert_eq!(super::bootstrap_disk_read_count(&normalized_path), 2);

    // External deletion evicts the cached entry and falls back to defaults.
    std::fs::remove_file(&normalized_path).expect("remove file");
    assert_eq!(
        super::load_gateway_client_bootstrap_from_path(&normalized_path),
        GatewayClientSystemSettingsConfig::default()
    );
}
