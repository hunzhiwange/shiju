use crate::state::*;

#[test]
fn hooks_defaults() {
    let hooks = HooksSettingsState::default();
    assert!(hooks.enabled);
    assert!(!hooks.command_logger);
    assert!(hooks.plugins_enabled);
    assert!(hooks.catalog.is_empty());
    assert!(!hooks.catalog_loading);
    assert!(hooks.catalog_error.is_none());
    assert!(hooks.audit.is_empty());
    assert!(!hooks.audit_loading);
    assert!(hooks.audit_error.is_none());
    assert!(!hooks.mutation_loading);
    assert!(hooks.mutation_error.is_none());
    assert!(hooks.save_error.is_none());

}


#[test]
fn multimodal_defaults_match_runtime_config() {
    let multimodal = MultimodalSettingsState::default();
    assert_eq!(multimodal.max_images, 100);
    assert_eq!(multimodal.max_image_size_mb, 5);
    assert!(multimodal.allow_remote_fetch);
    assert!(multimodal.ocr_enabled);
    assert!(multimodal.model_supports_images);
    assert!(multimodal.ocr_model.is_empty());
    assert!(multimodal.save_error.is_none());
}

#[test]
fn observability_defaults_match_runtime_config() {
    let observability = ObservabilitySettingsState::default();
    assert_eq!(observability.backend, "none");
    assert_eq!(observability.runtime_trace_mode, "none");
    assert_eq!(observability.runtime_trace_path_input, "state/runtime-trace.jsonl");
    assert_eq!(observability.runtime_trace_max_entries, 200);
    assert!(!observability.show_help_modal);
    assert!(observability.save_error.is_none());
}
