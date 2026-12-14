#![cfg(not(target_arch = "wasm32"))]

use super::*;
use gateway_endpoint::GatewayEndpoint;
use lifecycle_update::LifecycleResult;
use vw_api_app_identity::{AppInstallationId, AppInstallationSource};
use vw_api_app_operations::{
    AppActionPreview, AppActionPreviewId, AppOperationPhase, AppOperationStatus,
};
use vw_api_task::TaskStatus;
use vw_api_transport::TaskId;

fn client(port: u16) -> GatewayClient {
    GatewayClient::new(GatewayEndpoint::new("127.0.0.1", port)).unwrap()
}

fn status(product: AppId, mode: Mode) -> NativeCliStatus {
    NativeCliStatus {
        entry: native_cli_products().find(|entry| entry.id == product).unwrap(),
        installations: vec![],
        managed_installation: None,
        workbench_installation: None,
        environment: AppInstallationEnvironment::Linux,
        version_mode: mode,
        can_install: true,
        can_update: false,
        manual_guidance: vec![],
    }
}

fn dispatch(state: &mut State, event: Event) -> bool {
    let mut invalidate = false;
    let _ = state.handle(event, Some(client(12345)), &mut None, &mut invalidate);
    invalidate
}

fn open(state: &mut State, product: AppId) -> ReadKey {
    dispatch(state, Event::Open(Some(product)));
    state.key().unwrap()
}

fn complete(state: &mut State, product: AppId, result: LifecycleResult) -> bool {
    let event = LifecycleMessage::Finished {
        context: state.context.clone().unwrap(),
        host: HOST_ID.into(),
        generation: state.operations[&product].generation,
        result: Ok(result),
    };
    let epoch = state.epoch;
    dispatch(state, Event::Finished(product, epoch, event))
}

#[tokio::test]
async fn native_cli_dialog_routes_all_products_to_gateway_host() {
    use crate::app::components::system_settings_agents::domain;
    use desktop_settings_agents::message::Event as CardEvent;
    use iced_runtime::{Action, futures::futures::StreamExt, task::into_stream};
    use std::io::Write;

    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let client = client(listener.local_addr().unwrap().port());
    let products: Vec<_> = native_cli_products().collect();
    assert_eq!(products.len(), 43);
    let responses = products.clone();
    let server = std::thread::spawn(move || {
        for entry in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let request = crate::app::config::read_http_request(&mut stream);
            let id = desktop_settings_apps::system_settings_apps::presentation::key(entry.id);
            assert_eq!(
                request.lines().next().unwrap(),
                format!("GET /v1/agent-apps/native-cli/{id}?targetHostId={HOST_ID} HTTP/1.1")
            );
            let body = serde_json::to_string(&status(entry.id, Mode::Selectable)).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let mut state = State::default();
    for entry in products {
        let card = domain::event(CardEvent::ManageNativeCli(Some(entry.id)));
        let Message::Settings(SettingsMessage::AppsCatalog(AppsCatalogMessage::NativeCli(event))) =
            card
        else {
            panic!("missing settings route")
        };
        let task = state.handle(event, Some(client.clone()), &mut None, &mut false);
        let mut stream = into_stream(task).unwrap();
        let Some(Action::Output(event)) = stream.next().await else {
            panic!("missing gateway result")
        };
        let _ = state.handle(event, Some(client.clone()), &mut None, &mut false);
        let dialog = state.dialog.as_ref().unwrap();
        assert_eq!(dialog.status.as_ref().unwrap().entry, entry);
        assert!(
            app_lifecycle::manual_commands::native_cli_documentation(entry.id)
                .unwrap()
                .starts_with("https://")
        );
    }
    server.join().unwrap();
}

#[test]
fn native_cli_dialog_ignores_stale_app_or_gateway_responses() {
    let mut state = State::default();
    let old = open(&mut state, AppId::OpenCode);
    let codex = open(&mut state, AppId::Codex);
    dispatch(&mut state, Event::Detected(old, Ok(status(old.product, Mode::Selectable))));
    dispatch(&mut state, Event::Releases(old, Ok(vec!["2.5.0".into()])));
    assert!(state.dialog.as_ref().unwrap().status.is_none());
    assert!(state.dialog.as_ref().unwrap().version.is_none());
    dispatch(&mut state, Event::Detected(codex, Ok(status(AppId::Gemini, Mode::Selectable))));
    assert_eq!(state.dialog.as_ref().unwrap().error, Some(ReadError::Mismatch));
    dispatch(&mut state, Event::Refresh);
    let retry = state.key().unwrap();
    dispatch(&mut state, Event::Detected(codex, Err(ReadError::Failed)));
    dispatch(&mut state, Event::Detected(retry, Ok(status(AppId::Codex, Mode::Selectable))));
    dispatch(&mut state, Event::Releases(retry, Err(ReadError::Failed)));
    let dialog = state.dialog.as_ref().unwrap();
    assert!(dialog.status.is_some() && dialog.request().is_none() && dialog.error.is_none());
    dispatch(&mut state, Event::Refresh);
    let fresh = state.key().unwrap();
    dispatch(&mut state, Event::Detected(fresh, Ok(status(AppId::Codex, Mode::Selectable))));
    dispatch(&mut state, Event::Releases(fresh, Ok(vec!["0.175.0".into()])));
    dispatch(&mut state, Event::Releases(retry, Ok(vec!["0.174.0".into()])));
    let request = state.dialog.as_ref().unwrap().request().unwrap();
    assert_eq!(request.app_id, AppId::Codex);
    assert_eq!(request.target.cli_version(), Some(("0.175.0", None)));
    let _ = state.handle(
        Event::Releases(fresh, Err(ReadError::Failed)),
        Some(client(12346)),
        &mut None,
        &mut false,
    );
    assert!(state.dialog.is_none() && state.operations.is_empty());
    open(&mut state, AppId::Codex);
    let tenant = vw_api_transport::TenantScope::new("100", "200").unwrap();
    let changed =
        GatewayClient::new(GatewayEndpoint::new("127.0.0.1", 12345).with_tenant_scope(tenant))
            .unwrap();
    let _ = state.handle(
        Event::Detected(fresh, Err(ReadError::Missing)),
        Some(changed),
        &mut None,
        &mut false,
    );
    assert!(state.dialog.is_none());
}

#[test]
fn native_cli_dialog_custom_choice_employee_and_missing_products_are_scoped() {
    let mut state = State::default();
    dispatch(&mut state, Event::Open(None));
    dispatch(&mut state, Event::Choose(AppId::ClaudeDesktop));
    assert!(state.key().is_none());
    dispatch(&mut state, Event::Choose(AppId::Gemini));
    let key = state.key().unwrap();
    assert_eq!(key.product, AppId::Gemini);
    dispatch(&mut state, Event::Close);
    dispatch(&mut state, Event::Open(None));
    assert!(state.key().is_none());
    let missing = open(&mut state, AppId::Codex);
    dispatch(&mut state, Event::Detected(missing, Err(ReadError::Missing)));
    assert!(state.dialog.as_ref().unwrap().chooser);
    dispatch(&mut state, Event::Choose(AppId::ShiJu));
    let employee = state.key().unwrap();
    let mut host = status(AppId::ShiJu, Mode::InPlace);
    host.can_install = false;
    assert!(needs_releases(&host));
    dispatch(&mut state, Event::Detected(employee, Ok(host)));
    dispatch(&mut state, Event::Releases(employee, Ok(vec!["0.7.10".into()])));
    assert!(state.dialog.as_ref().unwrap().request().is_none());
    dispatch(&mut state, Event::Start(employee));
    assert!(!state.operations[&AppId::ShiJu].active());
}

#[test]
fn native_cli_dialog_instance_and_version_controls_follow_gateway_grants() {
    let mut observation = status(AppId::OpenCode, Mode::Selectable);
    let id = AppInstallationId("native".into());
    let instance = AppInstallation {
        id: id.clone(),
        app_id: AppId::OpenCode,
        target_host_id: HOST_ID.into(),
        environment: observation.environment.clone(),
        path: "/测试/bin/opencode".into(),
        real_path: None,
        source: AppInstallationSource::System,
        is_path_default: true,
        version: Some("2.5.0".into()),
        runtime_status: AppInstallationRuntimeStatus::Runnable,
    };
    observation.installations.push(instance.clone());
    let i18n = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let labels = view::installation_labels(i18n, &observation, &instance);
    assert!(labels.contains("PATH 默认") && labels.contains("外部安装，只读"));
    assert!(!labels.contains("工作台使用"));
    observation.workbench_installation = Some(id.clone());
    assert!(view::installation_labels(i18n, &observation, &instance).contains("工作台使用"));
    let mut dialog = Dialog {
        product: Some(AppId::OpenCode),
        status: Some(observation.clone()),
        releases: Some(Ok(vec!["2.5.1".into(), "2.5.0".into(), "2.4.0".into()])),
        version: Some("2.5.1".into()),
        ..Default::default()
    };
    assert!(dialog.request().is_none());
    observation.can_install = false;
    observation.managed_installation = Some(id.clone());
    dialog.status = Some(observation.clone());
    assert!(dialog.request().is_none());
    observation.can_update = true;
    dialog.status = Some(observation.clone());
    assert_eq!(dialog.request().unwrap().target.cli_version(), Some(("2.5.1", Some(&id))));
    for version in ["2.5.0", "2.4.0", "3.0.0"] {
        dialog.version = Some(version.into());
        assert!(dialog.request().is_none());
    }
    observation.version_mode = Mode::Unavailable;
    dialog.status = Some(observation.clone());
    assert!(dialog.request().is_none());
    observation.version_mode = Mode::InPlace;
    dialog.status = Some(observation);
    assert_eq!(
        dialog.request().unwrap().target,
        AppActionTarget::Installation { installation_id: id }
    );
    dialog.product = Some(AppId::Trae);
    dialog.status = Some(status(AppId::Trae, Mode::InPlace));
    assert_eq!(
        dialog.request().unwrap().target,
        AppActionTarget::Environment { environment: AppInstallationEnvironment::Linux }
    );
}

#[test]
fn native_cli_dialog_submitted_operation_survives_switch_and_refreshes_only_its_product() {
    let mut state = State::default();
    let product = AppId::Cursor;
    let key = open(&mut state, product);
    dispatch(&mut state, Event::Detected(key, Ok(status(product, Mode::FixedRelease))));
    dispatch(
        &mut state,
        Event::Releases(key, Ok(vec!["2026.12.10-bbb5732".into(), "2026.12.10-878bda3".into()])),
    );
    dispatch(&mut state, Event::Select(key, "2026.12.10-878bda3".into()));
    dispatch(&mut state, Event::Start(key));
    let request = state.operations[&product].request.clone().unwrap();
    assert_eq!(request.target.cli_version(), Some(("2026.12.10-878bda3", None)));
    complete(
        &mut state,
        product,
        LifecycleResult::Preview(AppActionPreview {
            request,
            preview_id: AppActionPreviewId("review".into()),
            source: AppInstallationSource::Native,
            confirmation_required: true,
            summary: "review".into(),
            display_command: None,
        }),
    );
    let generation = state.operations[&product].generation;
    dispatch(&mut state, Event::Control(key, generation, LifecycleMessage::Confirm));
    assert!(state.operations[&product].busy);
    dispatch(&mut state, Event::Close);
    let next = open(&mut state, AppId::Codex);
    let operation = |id: &str, phase, status| {
        LifecycleResult::Status(AppOperationStatus {
            operation_id: TaskId(id.into()),
            phase,
            status,
        })
    };
    complete(
        &mut state,
        product,
        operation("one", AppOperationPhase::Executing, TaskStatus::Running),
    );
    assert_eq!(state.key(), Some(next));
    assert!(state.operations[&AppId::Codex].operation.is_none());
    let reopened = open(&mut state, product);
    let generation = state.operations[&product].generation;
    dispatch(&mut state, Event::Control(reopened, generation, LifecycleMessage::Refresh));
    assert!(!complete(
        &mut state,
        product,
        operation("other", AppOperationPhase::Terminal, TaskStatus::Completed)
    ));
    assert_eq!(state.operations[&product].operation.as_ref().unwrap().operation_id.0, "one");
    let generation = state.operations[&product].generation;
    dispatch(&mut state, Event::Control(reopened, generation, LifecycleMessage::Cancel));
    assert!(state.operations[&product].cancel_requested);
    assert!(complete(
        &mut state,
        product,
        operation("one", AppOperationPhase::Terminal, TaskStatus::Cancelled)
    ));
    assert_ne!(state.key(), Some(reopened));
    assert_eq!(state.key().unwrap().product, product);
    assert!(!state.operations[&product].active());
}

#[test]
fn cli_summary_ignores_previous_selection_and_gateway_without_opening_dialog() {
    let mut state = State::default();
    dispatch(&mut state, Event::CheckSummary(Some(AppId::Codex)));
    let old = state.summary.unwrap().0;
    dispatch(&mut state, Event::CheckSummary(Some(AppId::Gemini)));
    let current = state.summary.unwrap().0;
    dispatch(&mut state, Event::Summary(old, Ok(true)));
    assert_eq!(state.summary_label(AppId::Gemini), "检测中");
    dispatch(&mut state, Event::Summary(current, Ok(false)));
    assert_eq!(state.summary_label(AppId::Gemini), "未安装");
    assert!(state.dialog.is_none());
    state.gateway_changed();
    dispatch(&mut state, Event::Summary(current, Ok(true)));
    assert_eq!(state.summary_label(AppId::Gemini), "未知");
}
