use super::*;
use vw_api_app_identity::{
    AppCatalogEntry, AppId, AppInstallation, AppInstallationEnvironment, AppInstallationId,
    AppInstallationRuntimeStatus, AppReadResponse,
};

#[test]
fn native_cli_target_preserves_app_and_selected_version() {
    let id = AppInstallationId("host-instance".into());
    let mut request = AppActionPreviewRequest {
        app_id: AppId::Gemini,
        action: AppLifecycleAction::Install,
        target: AppActionTarget::NativeCliVersion {
            version: "0.42.1".into(),
            installation_id: None,
        },
    };
    assert_eq!(target_label(&request, &[]).unwrap(), "0.42.1");
    let row = |app| CatalogRow {
        entry: AppCatalogEntry {
            id: app,
            name: "CLI".into(),
            cli_command: None,
            runtime_kinds: vec![],
        },
        observation: Ok(AppReadResponse {
            desktop: None,
            installations: vec![AppInstallation {
                id: id.clone(),
                app_id: app,
                target_host_id: "host".into(),
                environment: AppInstallationEnvironment::Macos,
                path: "/managed/bin/gemini".into(),
                real_path: Some("/managed/lib/gemini.js".into()),
                source: AppInstallationSource::System,
                is_path_default: true,
                version: Some("0.42.0".into()),
                runtime_status: AppInstallationRuntimeStatus::Runnable,
            }],
        }),
    };
    request.action = AppLifecycleAction::Update;
    request.target = AppActionTarget::NativeCliVersion {
        version: "0.42.1".into(),
        installation_id: Some(id.clone()),
    };
    assert!(target_label(&request, &[row(AppId::Codex)]).is_err());
    let label = target_label(&request, &[row(AppId::Gemini)]).unwrap();
    assert!(label.contains("/managed/bin/gemini"));
    assert!(label.ends_with("\n0.42.1"));

    request.app_id = AppId::OpenCode;
    request.target = AppActionTarget::OpenCodeCliVersion {
        version: "2.5.1".into(),
        installation_id: Some(id.clone()),
    };
    assert!(target_label(&request, &[row(AppId::OpenCode)]).unwrap().ends_with("\n2.5.1"));
}
