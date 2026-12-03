use super::{feature, scope, setting};
use computer_control::policy::{ComputerControlPolicy, ControlFeature, GrantScope};
use vw_api_computer_control::*;
use config_computer_control::{ComputerControlConfig, GrantDecision};

#[test]
fn cc_control_18_disabled_does_not_claim_ready() {
    let status = feature(false, ControlReadiness::Ready, SystemAuthorization::Granted, ControlBackend::Available, vec![]);
    assert_eq!(status.readiness, ControlReadiness::Disabled);
}
#[test]
fn cc_control_18_locked_setting_maps_to_independent_gate() {
    assert_eq!(setting(ControlSetting::LockedUse), ControlFeature::LockedUse);
}

#[test]
fn native_apps_connection_tracks_helper_response_independently_of_permissions() {
    let mut native = NativeServiceReport {
        state: NativeServiceState::Available,
        permissions: Some(NativePermissionReport {
            executable: "/helper".into(),
            accessibility: true,
            screen_recording: true,
        }),
    };
    let ready = super::native_apps_status(true, &native);
    assert_eq!(ready.connection, ControlConnection::Connected);
    assert_eq!(ready.readiness, ControlReadiness::Ready);

    native.permissions.as_mut().unwrap().screen_recording = false;
    let unauthorized = super::native_apps_status(true, &native);
    assert_eq!(unauthorized.connection, ControlConnection::Connected);
    assert_eq!(unauthorized.readiness, ControlReadiness::Unauthorized);

    native.state = NativeServiceState::Disconnected;
    native.permissions = None;
    let disconnected = super::native_apps_status(true, &native);
    assert_eq!(disconnected.connection, ControlConnection::Disconnected);
    assert_eq!(disconnected.readiness, ControlReadiness::Disconnected);
}

#[test]
fn cc_control_18_locked_status_requires_helper_support_and_accessibility() {
    let mut native = NativeServiceReport {
        state: NativeServiceState::Available,
        permissions: Some(NativePermissionReport {
            executable: "/helper".into(),
            accessibility: true,
            screen_recording: false,
        }),
    };
    let unsupported = super::locked_use_status(true, &native, LockedUseProbe::Unsupported);
    assert_eq!(unsupported.status.readiness, ControlReadiness::Unsupported);
    assert!(unsupported.status.capabilities.is_empty());

    let supported = super::locked_use_status(true, &native, LockedUseProbe::Supported);
    assert_eq!(supported.status.readiness, ControlReadiness::Ready);
    assert_eq!(supported.status.connection, ControlConnection::Connected);
    assert_eq!(supported.status.capabilities, vec![ControlCapability::LockedExecution]);

    native.permissions.as_mut().unwrap().accessibility = false;
    let unauthorized = super::locked_use_status(true, &native, LockedUseProbe::Supported);
    assert_eq!(unauthorized.status.readiness, ControlReadiness::Unauthorized);
    assert_eq!(unauthorized.status.system_authorization, SystemAuthorization::Denied);
}
#[test]
fn cc_control_18_application_scope_preserves_identity() {
    assert_eq!(scope(ControlGrantScope::Application("com.example.editor".into())), GrantScope::Application("com.example.editor".into()));
}
#[test]
fn cc_control_18_revocation_overrides_broad_native_allow() {
    let mut policy = ComputerControlPolicy::new(ComputerControlConfig::default());
    policy.set_enabled("uid:1", ControlFeature::NativeApps, true).unwrap();
    policy.set_grant("uid:1", GrantScope::Application("com.example.App".into()), Some(GrantDecision::Deny)).unwrap();
    assert_eq!(policy.authorize("uid:1", &ComputerControlTarget::NativeApp { bundle_id: "com.example.App".into(), process_id: 1 }, false, policy.version()), Err(ControlErrorCode::PermissionDenied));
}
#[test]
fn cc_control_18_saved_edit_invalidates_old_permission() {
    let mut policy = ComputerControlPolicy::new(ComputerControlConfig::default());
    let old = policy.version();
    policy.set_enabled("uid:1", ControlFeature::NativeApps, true).unwrap();
    assert_eq!(policy.authorize("uid:1", &ComputerControlTarget::NativeApp { bundle_id: "com.example.editor".into(), process_id: 1 }, false, old), Err(ControlErrorCode::StalePermission));
}
#[test]
fn cc_control_18_settings_reject_unknown_authority_fields() {
    assert!(serde_json::from_value::<ControlSettingsUpdate>(serde_json::json!({"permission_version":0,"feature":"native_apps","enabled":true,"local_user":"uid:0"})).is_err());
}

#[test]
fn cc_control_18_auth_disabled_allows_desktop_without_skey() {
    let guard = gateway_pairing::pairing::PairingGuard::new(false, &[]);
    assert_eq!(super::authorize(&guard, &axum::http::HeaderMap::new()), Ok(()));
}

#[test]
fn cc_control_18_auth_enabled_requires_valid_skey() {
    use axum::http::{HeaderMap, HeaderValue, StatusCode};
    let guard = gateway_pairing::pairing::PairingGuard::new(true, &["test-control-key".into()]);
    let mut headers = HeaderMap::new();
    assert_eq!(super::authorize(&guard, &headers), Err(StatusCode::UNAUTHORIZED));
    headers.insert("authorization", HeaderValue::from_static("Bearer wrong-key"));
    assert_eq!(super::authorize(&guard, &headers), Err(StatusCode::UNAUTHORIZED));
    headers.insert("authorization", HeaderValue::from_static("Bearer test-control-key"));
    assert_eq!(super::authorize(&guard, &headers), Ok(()));
    headers.append("authorization", HeaderValue::from_static("Bearer test-control-key"));
    assert_eq!(super::authorize(&guard, &headers), Err(StatusCode::UNAUTHORIZED));
}

#[tokio::test]
async fn cc_control_18_host_runtime_accepts_unkeyed_desktop_and_rejects_invalid_key() {
    use axum::http::{HeaderMap, StatusCode};
    let host = tool_computer::NativeControlRuntime::start(Default::default()).unwrap();
    let open = gateway_pairing::pairing::PairingGuard::new(false, &[]);
    let resolved = super::authorized_runtime(&open, &HeaderMap::new()).unwrap();
    assert!(std::sync::Arc::ptr_eq(&host, &resolved));
    let protected = gateway_pairing::pairing::PairingGuard::new(true, &["host-key".into()]);
    assert!(matches!(super::authorized_runtime(&protected, &HeaderMap::new()), Err(StatusCode::UNAUTHORIZED)));
}

#[test]
fn cc_runtime_06_rejects_gateway_identity_as_executor() {
    let expected = std::env::current_exe().unwrap();
    let other = std::env::current_dir().unwrap();
    let report = NativePermissionReport { executable: other.display().to_string(), accessibility: true, screen_recording: false };
    assert!(super::validate_service_identity(&expected, &report).is_err());
    let report = NativePermissionReport { executable: expected.display().to_string(), ..report };
    assert!(super::validate_service_identity(&expected, &report).is_ok());
}
#[test]
fn cc_runtime_06_permissions_are_independent() {
    let report: NativeServiceReport = serde_json::from_value(serde_json::json!({"state":"available","permissions":{"executable":"/helper","accessibility":true,"screen_recording":false}})).unwrap();
    let permissions = report.permissions.unwrap();
    assert!(permissions.accessibility);
    assert!(!permissions.screen_recording);
}
