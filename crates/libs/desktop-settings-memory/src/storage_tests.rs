use crate::app_init::settings::build_memory_settings;

#[test]
fn memory_settings_display_the_legacy_storage_override() {
    let mut config = config_aggregate::Config::default();
    config.memory.backend = "sqlite".into();
    config.storage.provider.config.provider = " Postgres ".into();

    assert_eq!(build_memory_settings(&config).backend, "postgres");

    config.storage.provider.config.provider.clear();
    assert_eq!(build_memory_settings(&config).backend, "sqlite");
}
