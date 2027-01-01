use super::*;
use crate::app::App;
use crate::app::state::{ModelSummary, ProviderModelsSummary};

use serde_json::json;

fn app() -> App {
    App::new().0
}

fn provider_summary() -> ProviderModelsSummary {
    ProviderModelsSummary {
        id: "openai".into(),
        name: "OpenAI".into(),
        models: vec![ModelSummary {
            id: "gpt-5".into(),
            name: "GPT-5".into(),
            enabled: true,
            toolcall: true,
            attachment: true,
            context_limit: 200_000,
            detail: json!({"id": "gpt-5", "status": "active"}),
        }],
    }
}

#[test]
fn model_catalog_uses_the_draft_worktree_then_the_project_directory() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/project".into());
    assert_eq!(model_catalog_directory(&app).as_deref(), Some("/project"));

    app.current_session_runtime_mut().open_draft("/project".into(), "/draft-worktree".into());
    assert_eq!(model_catalog_directory(&app).as_deref(), Some("/draft-worktree"));

    app.session_state.active_session_id = Some("draft".into());
    app.get_session_runtime_mut("draft").draft = Some(crate::app::state::SessionDraft {
        collaboration: Default::default(),
        project_path: "/project".into(),
        directory: "/project/worktree".into(),
        history_len: 0,
    });
    assert_eq!(model_catalog_directory(&app).as_deref(), Some("/project/worktree"));
}

#[test]
fn stale_model_catalog_response_updates_cache_without_reloading_current_project() {
    let mut app = app();
    let current = "/stale-test-current-project".to_owned();
    let previous = "/stale-test-previous-project".to_owned();
    app.navigation_tabs.project_path = Some(current);
    app.model_settings.catalog_directory = Some(previous.clone());
    app.model_settings.loading = true;

    let task = update(
        &mut app,
        SettingsMessage::ModelsRefreshed(
            Some(previous.clone()),
            Ok(desktop_settings_providers::models::ModelCatalog {
                providers: vec![provider_summary()],
                default_model: Some("openai/gpt-5".into()),
            }),
        ),
    );

    assert!(iced_runtime::task::into_stream(task).is_none());
    assert!(!app.model_settings.loading);
    assert!(app.model_settings.providers.is_empty());

    app.navigation_tabs.project_path = Some(previous);
    let _ = models_refresh_task(&mut app);
    assert_eq!(app.model_settings.providers.len(), 1);
    assert_eq!(app.model_settings.providers[0].id, "openai");
    assert_eq!(app.model_settings.default_model.as_deref(), Some("openai/gpt-5"));
}

#[test]
fn model_toggle_updates_locally_and_starts_save_without_reloading() {
    let mut app = app();
    app.session_state.model = "another-model".to_string();
    app.model_settings.providers = vec![provider_summary()];

    let _ = update(
        &mut app,
        SettingsMessage::ModelToggle("openai".to_string(), "gpt-5".to_string(), false),
    );
}

#[test]
fn disabling_selected_model_clears_selection_after_persistence() {
    let mut app = app();
    app.session_state.model = "openai/gpt-5".to_string();
    app.current_session_runtime_mut().model = "openai/gpt-5".to_string();
    app.model_settings.providers = vec![provider_summary()];

    let _ = update(
        &mut app,
        SettingsMessage::ModelToggle("openai".to_string(), "gpt-5".to_string(), false),
    );

    assert!(app.model_settings.saving);
    assert_eq!(app.session_state.model, "openai/gpt-5");
    let _ = update(
        &mut app,
        SettingsMessage::ModelStatusesSaved(
            vec![desktop_settings_providers::models::ModelStatusChange {
                provider_id: "openai".into(),
                model_id: "gpt-5".into(),
                previous_enabled: true,
                enabled: false,
            }],
            Ok(()),
        ),
    );
    assert!(app.session_state.model.is_empty());
    assert!(app.current_session_runtime().model.is_empty());
}

#[test]
fn enabling_model_updates_locally_and_schedules_save() {
    let mut app = app();
    app.session_state.model = "gpt-5".to_string();
    let mut provider = provider_summary();
    provider.models[0].enabled = false;
    provider.models[0].detail["status"] = json!("disabled");
    app.model_settings.providers = vec![provider];

    let task = update(
        &mut app,
        SettingsMessage::ModelToggle("openai".to_string(), "gpt-5".to_string(), true),
    );

    assert!(iced_runtime::task::into_stream(task.collect()).is_some());
}

fn provider_summary_for(provider_id: &str, model_id: &str) -> ProviderModelsSummary {
    ProviderModelsSummary {
        id: provider_id.into(),
        name: provider_id.into(),
        models: vec![ModelSummary {
            id: model_id.into(),
            name: model_id.into(),
            enabled: true,
            toolcall: true,
            attachment: true,
            context_limit: 200_000,
            detail: json!({"id": model_id, "status": "active"}),
        }],
    }
}

#[test]
fn switching_model_catalog_directory_uses_cached_providers_without_clearing_or_looping() {
    let mut app = app();
    let dir_a = "/cache-test-project-a".to_owned();
    let dir_b = "/cache-test-project-b".to_owned();

    app.navigation_tabs.project_path = Some(dir_a.clone());
    let _ = models_refresh_task(&mut app);
    let _ = update(
        &mut app,
        SettingsMessage::ModelsRefreshed(
            Some(dir_a.clone()),
            Ok(desktop_settings_providers::models::ModelCatalog {
                providers: vec![provider_summary_for("openai", "gpt-5")],
                default_model: Some("openai/gpt-5".into()),
            }),
        ),
    );

    app.navigation_tabs.project_path = Some(dir_b.clone());
    let _ = models_refresh_task(&mut app);
    let _ = update(
        &mut app,
        SettingsMessage::ModelsRefreshed(
            Some(dir_b.clone()),
            Ok(desktop_settings_providers::models::ModelCatalog {
                providers: vec![provider_summary_for("anthropic", "claude-4")],
                default_model: Some("anthropic/claude-4".into()),
            }),
        ),
    );

    app.navigation_tabs.project_path = Some(dir_a.clone());
    let refresh_a = models_refresh_task(&mut app);
    assert!(iced_runtime::task::into_stream(refresh_a).is_some());
    assert_eq!(app.model_settings.catalog_directory.as_deref(), Some(dir_a.as_str()));
    assert!(!app.model_settings.loading);
    assert_eq!(app.model_settings.providers.len(), 1);
    assert_eq!(app.model_settings.providers[0].id, "openai");
    assert_eq!(app.model_settings.default_model.as_deref(), Some("openai/gpt-5"));

    let deduped = models_refresh_task(&mut app);
    assert!(iced_runtime::task::into_stream(deduped).is_none());

    let late_b = update(
        &mut app,
        SettingsMessage::ModelsRefreshed(
            Some(dir_b.clone()),
            Ok(desktop_settings_providers::models::ModelCatalog {
                providers: vec![provider_summary_for("anthropic-v2", "claude-4-5")],
                default_model: Some("anthropic-v2/claude-4-5".into()),
            }),
        ),
    );
    assert!(iced_runtime::task::into_stream(late_b).is_none());
    assert_eq!(app.model_settings.providers[0].id, "openai");

    app.navigation_tabs.project_path = Some(dir_b.clone());
    let _ = models_refresh_task(&mut app);
    assert_eq!(app.model_settings.providers.len(), 1);
    assert_eq!(app.model_settings.providers[0].id, "anthropic-v2");
    assert_eq!(app.model_settings.default_model.as_deref(), Some("anthropic-v2/claude-4-5"));
}

#[test]
fn model_catalog_cache_evicts_least_recently_used_entries_at_capacity() {
    let mut cache = ModelCatalogCache::default();
    let total = MAX_CACHED_MODEL_CATALOGS + 4;
    for index in 0..total {
        let dir = Some(format!("/lru-model-dir-{index}"));
        if index == 2 {
            // Touch dir 0 so dir 1 becomes the least recently used entry.
            let _ = cache.get(&Some("/lru-model-dir-0".to_string()));
        }
        cache.insert(
            dir,
            (vec![provider_summary_for("p", &format!("m-{index}"))], Some(format!("p/m-{index}"))),
        );
    }

    assert_eq!(cache.entries.len(), MAX_CACHED_MODEL_CATALOGS);
    assert!(cache.entries.get(&Some("/lru-model-dir-1".to_string())).is_none());
    assert!(cache.entries.get(&Some(format!("/lru-model-dir-{}", total - 1))).is_some());
}
