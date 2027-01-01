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
        registered_path: None,
        registered_installation: None,
        workbench_installation: None,
        environment: AppInstallationEnvironment::Linux,
        version_mode: mode,
        can_install: true,
        can_update: false,
        manual_guidance: vec![],
    }
}

fn installation(
    product: AppId,
    id: &str,
    path: &str,
    is_path_default: bool,
    runtime_status: AppInstallationRuntimeStatus,
) -> AppInstallation {
    AppInstallation {
        id: AppInstallationId(id.into()),
        app_id: product,
        target_host_id: HOST_ID.into(),
        environment: AppInstallationEnvironment::Linux,
        path: path.into(),
        real_path: None,
        source: AppInstallationSource::System,
        is_path_default,
        version: Some("2.5.0".into()),
        runtime_status,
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
            let id = serde_json::to_value(entry.id).unwrap().as_str().unwrap().to_owned();
            assert_eq!(
                request.lines().next().unwrap(),
                format!("GET /v1/agent-apps/native-cli/{id}?targetHostId={HOST_ID} HTTP/1.1")
            );
            let body = serde_json::to_string(&status(entry.id, Mode::InPlace)).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let mut state = State::default();
    for entry in products {
        let card = domain::event(CardEvent::ManageNativeCli(Some(entry.id)));
        let Message::Settings(settings) = card else {
            panic!("missing settings route")
        };
        let SettingsMessage::AppsCatalog(AppsCatalogMessage::NativeCli(event)) = *settings else {
            panic!("missing settings route")
        };
        let task = state.handle(event, Some(client.clone()), &mut None, &mut false);
        let mut stream = into_stream(task).unwrap();
        let Some(Action::Output(event)) = stream.next().await else {
            panic!("missing gateway result")
        };
        let follow_up = state.handle(event, Some(client.clone()), &mut None, &mut false);
        if entry.id != AppId::ShiJu {
            assert!(into_stream(follow_up).is_none());
        }
        let dialog = state.dialog.as_ref().unwrap();
        assert_eq!(dialog.status.as_ref().unwrap().entry, entry);
        assert_eq!(needs_releases(dialog.status.as_ref().unwrap()), entry.id == AppId::ShiJu);
        assert!(
            app_lifecycle::manual_commands::native_cli_documentation(entry.id)
                .unwrap()
                .starts_with("https://")
        );
    }
    server.join().unwrap();
}

#[tokio::test]
async fn native_cli_dialog_registers_and_clears_custom_executable_path() {
    use iced_runtime::{Action, futures::futures::StreamExt, task::into_stream};
    use std::io::Write;

    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let client = client(listener.local_addr().unwrap().port());
    let server = std::thread::spawn(move || {
        let default_inst = installation(
            AppId::Claude,
            "path-default",
            "/usr/local/bin/claude",
            true,
            AppInstallationRuntimeStatus::Runnable,
        );
        let brew_inst = installation(
            AppId::Claude,
            "brew-opt",
            "/opt/homebrew/bin/claude",
            false,
            AppInstallationRuntimeStatus::Runnable,
        );
        let custom_inst = installation(
            AppId::Claude,
            "user-local",
            "/Users/demo/.local/bin/claude",
            false,
            AppInstallationRuntimeStatus::Runnable,
        );

        // 1. Initial GET status (no explicit registered_path yet -> prefills first installation)
        let (mut stream, _) = listener.accept().unwrap();
        let req = crate::app::config::read_http_request(&mut stream);
        assert_eq!(
            req.lines().next().unwrap(),
            format!("GET /v1/agent-apps/native-cli/claude?targetHostId={HOST_ID} HTTP/1.1")
        );
        let mut initial = status(AppId::Claude, Mode::InPlace);
        initial.can_install = false;
        initial.can_update = true;
        initial.managed_installation = Some(default_inst.id.clone());
        initial.installations = vec![default_inst.clone(), brew_inst.clone()];
        let body = serde_json::to_string(&initial).unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();

        // 2. Quick-switch installation via "设为使用路径"
        let (mut stream, _) = listener.accept().unwrap();
        let req = crate::app::config::read_http_request(&mut stream);
        assert_eq!(
            req.lines().next().unwrap(),
            format!(
                "PUT /v1/agent-apps/native-cli/claude/registration?targetHostId={HOST_ID} HTTP/1.1"
            )
        );
        let (_, payload) = req.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(payload).unwrap(),
            serde_json::json!({ "path": "/opt/homebrew/bin/claude" })
        );
        let mut switched = initial.clone();
        switched.registered_path = Some(brew_inst.path.clone());
        switched.registered_installation = Some(brew_inst.id.clone());
        switched.managed_installation = Some(brew_inst.id.clone());
        switched.workbench_installation = Some(brew_inst.id.clone());
        let body = serde_json::to_string(&switched).unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();

        // 3. Invalid manual path -> 422
        let (mut stream, _) = listener.accept().unwrap();
        let req = crate::app::config::read_http_request(&mut stream);
        let (_, payload) = req.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(payload).unwrap(),
            serde_json::json!({ "path": "/bin/sh" })
        );
        let err_body = r#"{"error":"invalid executable path"}"#;
        write!(
            stream,
            "HTTP/1.1 422 Unprocessable Entity\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err_body}",
            err_body.len()
        )
        .unwrap();

        // 4. Valid manual path -> 200
        let (mut stream, _) = listener.accept().unwrap();
        let req = crate::app::config::read_http_request(&mut stream);
        let (_, payload) = req.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(payload).unwrap(),
            serde_json::json!({ "path": "/Users/demo/.local/bin/claude" })
        );
        let mut manual_registered = initial.clone();
        manual_registered.installations =
            vec![custom_inst.clone(), default_inst.clone(), brew_inst.clone()];
        manual_registered.registered_path = Some(custom_inst.path.clone());
        manual_registered.registered_installation = Some(custom_inst.id.clone());
        manual_registered.managed_installation = Some(custom_inst.id.clone());
        manual_registered.workbench_installation = Some(custom_inst.id.clone());
        let body = serde_json::to_string(&manual_registered).unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();

        // 5. Reset registration ("自动定位") -> {"path":null}
        let (mut stream, _) = listener.accept().unwrap();
        let req = crate::app::config::read_http_request(&mut stream);
        assert_eq!(
            req.lines().next().unwrap(),
            format!(
                "PUT /v1/agent-apps/native-cli/claude/registration?targetHostId={HOST_ID} HTTP/1.1"
            )
        );
        let (_, payload) = req.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(payload).unwrap(),
            serde_json::json!({ "path": null })
        );
        let mut reset_status = initial;
        reset_status.registered_path = Some(default_inst.path.clone());
        reset_status.registered_installation = Some(default_inst.id.clone());
        reset_status.workbench_installation = Some(default_inst.id.clone());
        let body = serde_json::to_string(&reset_status).unwrap();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });

    let zh = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let mut state = State::default();

    // Step 1: Open and detect
    let task = state.handle(Event::Open(Some(AppId::Claude)), Some(client.clone()), &mut None, &mut false);
    let Some(Action::Output(detected)) = into_stream(task).unwrap().next().await else {
        panic!("missing initial status")
    };
    let follow_up = state.handle(detected, Some(client.clone()), &mut None, &mut false);
    assert!(into_stream(follow_up).is_none());
    assert_eq!(state.dialog.as_ref().unwrap().path_input, "/usr/local/bin/claude");

    // Step 2: Quick-switch installation
    let task = state.handle(
        Event::RegisterInstallation("/opt/homebrew/bin/claude".into()),
        Some(client.clone()),
        &mut None,
        &mut false,
    );
    assert!(state.dialog.as_ref().unwrap().registering);
    let Some(Action::Output(registered)) = into_stream(task).unwrap().next().await else {
        panic!("missing quick-switch result")
    };
    let mut notice = None;
    let mut invalidate = false;
    let _ = state.handle(registered, Some(client.clone()), &mut notice, &mut invalidate);
    assert!(invalidate);
    let dialog = state.dialog.as_ref().unwrap();
    assert!(!dialog.registering);
    assert_eq!(dialog.path_input, "/opt/homebrew/bin/claude");
    assert_eq!(
        dialog.status.as_ref().unwrap().registered_installation,
        Some(AppInstallationId("brew-opt".into()))
    );
    let Some(Notice::Success(msg)) = notice else { panic!("expected success toast") };
    assert_eq!(msg.render(zh).unwrap(), "已保存原生 CLI 路径注册。");

    // Step 3: Invalid manual input -> 422
    let _ = state.handle(
        Event::PathInputChanged("  /bin/sh  ".into()),
        Some(client.clone()),
        &mut None,
        &mut false,
    );
    let task = state.handle(Event::SubmitRegistration, Some(client.clone()), &mut None, &mut false);
    let Some(Action::Output(failed)) = into_stream(task).unwrap().next().await else {
        panic!("missing 422 result")
    };
    let mut notice = None;
    let mut invalidate = false;
    let _ = state.handle(failed, Some(client.clone()), &mut notice, &mut invalidate);
    assert!(!invalidate);
    assert_eq!(state.dialog.as_ref().unwrap().registration_error, Some(ReadError::InvalidPath));
    let Some(Notice::Error(err_msg)) = notice else { panic!("expected error toast") };
    assert_eq!(
        err_msg.render(zh).unwrap(),
        "路径无效或与当前原生 CLI 不匹配，请检查可执行文件路径。"
    );

    // Editing input clears previous registration error
    let _ = state.handle(
        Event::PathInputChanged("/Users/demo/.local/bin/claude".into()),
        Some(client.clone()),
        &mut None,
        &mut false,
    );
    assert!(state.dialog.as_ref().unwrap().registration_error.is_none());

    // Step 4: Valid manual input -> 200
    let task = state.handle(Event::SubmitRegistration, Some(client.clone()), &mut None, &mut false);
    let Some(Action::Output(saved)) = into_stream(task).unwrap().next().await else {
        panic!("missing manual registration result")
    };
    let mut notice = None;
    let mut invalidate = false;
    let _ = state.handle(saved, Some(client.clone()), &mut notice, &mut invalidate);
    assert!(invalidate);
    assert_eq!(state.dialog.as_ref().unwrap().path_input, "/Users/demo/.local/bin/claude");
    let Some(Notice::Success(msg)) = notice else { panic!("expected success toast") };
    assert_eq!(msg.render(zh).unwrap(), "已保存原生 CLI 路径注册。");

    // Step 5: Reset registration ("自动定位")
    let task = state.handle(Event::ResetRegistration, Some(client.clone()), &mut None, &mut false);
    let Some(Action::Output(reset)) = into_stream(task).unwrap().next().await else {
        panic!("missing reset registration result")
    };
    let mut notice = None;
    let mut invalidate = false;
    let _ = state.handle(reset, Some(client.clone()), &mut notice, &mut invalidate);
    assert!(invalidate);
    assert_eq!(state.dialog.as_ref().unwrap().path_input, "/usr/local/bin/claude");
    let Some(Notice::Success(msg)) = notice else { panic!("expected reset toast") };
    assert_eq!(msg.render(zh).unwrap(), "已清除手动路径并重新自动定位。");

    // Reopening another product resets stale input and errors
    let _ = state.handle(
        Event::PathInputChanged("/bad/path".into()),
        Some(client.clone()),
        &mut None,
        &mut false,
    );
    state.dialog.as_mut().unwrap().registration_error = Some(ReadError::InvalidPath);
    dispatch(&mut state, Event::Open(Some(AppId::Codex)));
    let reopened = state.dialog.as_ref().unwrap();
    assert!(reopened.path_input.is_empty());
    assert!(reopened.registration_error.is_none());
    assert!(!reopened.registering);

    server.join().unwrap();
}

#[test]
fn native_cli_labels_reflect_registered_and_non_path_default_state() {
    let mut observation = status(AppId::OpenCode, Mode::InPlace);
    let default_inst = installation(
        AppId::OpenCode,
        "path-default",
        "/usr/local/bin/opencode",
        true,
        AppInstallationRuntimeStatus::Runnable,
    );
    let custom_inst = installation(
        AppId::OpenCode,
        "custom-dir",
        "/测试/.opencode/bin/opencode",
        false,
        AppInstallationRuntimeStatus::Runnable,
    );
    let broken_inst = installation(
        AppId::OpenCode,
        "broken-dir",
        "/opt/broken/opencode",
        false,
        AppInstallationRuntimeStatus::ExitedWithError { exit_code: 1 },
    );
    observation.installations =
        vec![default_inst.clone(), custom_inst.clone(), broken_inst.clone()];
    observation.registered_path = Some(custom_inst.path.clone());
    observation.registered_installation = Some(custom_inst.id.clone());
    observation.workbench_installation = Some(custom_inst.id.clone());

    let zh = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let tw = I18n::new(config_ui::DesktopLocale::TraditionalChinese);
    let en = I18n::new(config_ui::DesktopLocale::English);

    let custom_labels = view::installation_labels(zh, &observation, &custom_inst);
    assert!(custom_labels.contains("已注册"));
    assert!(custom_labels.contains("可运行"));
    assert!(custom_labels.contains("未加入系统 PATH"));
    assert!(custom_labels.contains("工作台使用"));
    assert!(!custom_labels.contains("PATH 默认"));
    assert!(!custom_labels.contains("识矩安装"));
    assert!(!custom_labels.contains("外部安装，只读"));

    let default_labels = view::installation_labels(zh, &observation, &default_inst);
    assert!(default_labels.contains("可运行"));
    assert!(default_labels.contains("PATH 默认"));
    assert!(!default_labels.contains("已注册"));
    assert!(!default_labels.contains("未加入系统 PATH"));
    assert!(!default_labels.contains("工作台使用"));
    assert!(!default_labels.contains("识矩安装"));
    assert!(!default_labels.contains("外部安装，只读"));

    let broken_labels = view::installation_labels(zh, &observation, &broken_inst);
    assert!(broken_labels.contains("需要检查"));
    assert!(!broken_labels.contains("未加入系统 PATH"));
    assert!(!broken_labels.contains("PATH 默认"));

    let custom_labels_en = view::installation_labels(en, &observation, &custom_inst);
    assert!(custom_labels_en.contains(en.__("已注册")));
    assert!(custom_labels_en.contains(en.__("未加入系统 PATH")));

    // Build real Iced view sections across all locales and confirm zero Font::MONOSPACE usage.
    let dialog = Dialog {
        product: Some(AppId::OpenCode),
        status: Some(observation.clone()),
        path_input: custom_inst.path.clone(),
        registration_error: Some(ReadError::InvalidPath),
        ..Default::default()
    };
    for i18n in [zh, tw, en] {
        let _installations_el: Element<'_, Message> =
            view::installations(i18n, &observation, false).into();
        let _registration_el: Element<'_, Message> =
            view::path_registration(i18n, &dialog, &observation, false).into();
    }
    assert!(!include_str!("cli.rs").contains("MONOSPACE"));
    assert!(!include_str!("cli_view.rs").contains("MONOSPACE"));
}

#[test]
fn native_cli_dialog_ignores_stale_app_or_gateway_responses() {
    let mut state = State::default();
    let old = open(&mut state, AppId::OpenCode);
    let codex = open(&mut state, AppId::Codex);
    dispatch(&mut state, Event::Detected(old, Ok(status(old.product, Mode::InPlace))));
    let mut stale_reg = status(old.product, Mode::InPlace);
    stale_reg.registered_path = Some("/stale/opencode".into());
    dispatch(&mut state, Event::Registered(old, false, Ok(stale_reg)));
    assert!(state.dialog.as_ref().unwrap().status.is_none());
    assert!(state.dialog.as_ref().unwrap().path_input.is_empty());
    dispatch(&mut state, Event::Detected(codex, Ok(status(AppId::Gemini, Mode::InPlace))));
    assert_eq!(state.dialog.as_ref().unwrap().error, Some(ReadError::Mismatch));
    dispatch(&mut state, Event::Refresh);
    let retry = state.key().unwrap();
    dispatch(&mut state, Event::Detected(codex, Err(ReadError::Failed)));
    let mut unavailable = status(AppId::Codex, Mode::Unavailable);
    unavailable.can_install = false;
    dispatch(&mut state, Event::Detected(retry, Ok(unavailable)));
    let dialog = state.dialog.as_ref().unwrap();
    assert!(dialog.status.is_some() && dialog.request().is_none() && dialog.error.is_none());
    dispatch(&mut state, Event::Refresh);
    let fresh = state.key().unwrap();
    dispatch(&mut state, Event::Detected(fresh, Ok(status(AppId::Codex, Mode::InPlace))));
    dispatch(&mut state, Event::Registered(retry, false, Err(ReadError::InvalidPath)));
    assert!(state.dialog.as_ref().unwrap().registration_error.is_none());
    let request = state.dialog.as_ref().unwrap().request().unwrap();
    assert_eq!(request.app_id, AppId::Codex);
    assert_eq!(request.action, AppLifecycleAction::Install);
    assert_eq!(
        request.target,
        AppActionTarget::Environment { environment: AppInstallationEnvironment::Linux }
    );
    let _ = state.handle(
        Event::Registered(fresh, false, Err(ReadError::Failed)),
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
    dispatch(&mut state, Event::PathInputChanged("/usr/local/bin/shiju".into()));
    dispatch(&mut state, Event::SubmitRegistration);
    assert!(!state.dialog.as_ref().unwrap().registering);
    dispatch(&mut state, Event::Start(employee));
    assert!(!state.operations[&AppId::ShiJu].active());
}

#[test]
fn native_cli_dialog_instance_and_version_controls_follow_gateway_grants() {
    let mut observation = status(AppId::OpenCode, Mode::InPlace);
    assert!(!needs_releases(&observation));
    let id = AppInstallationId("native".into());
    let instance = installation(
        AppId::OpenCode,
        "native",
        "/测试/bin/opencode",
        true,
        AppInstallationRuntimeStatus::Runnable,
    );
    observation.installations.push(instance);
    observation.registered_path = Some("/测试/bin/opencode".into());
    observation.registered_installation = Some(id.clone());
    let mut dialog = Dialog {
        product: Some(AppId::OpenCode),
        status: Some(observation.clone()),
        ..Default::default()
    };
    assert!(dialog.request().is_none());
    observation.can_install = false;
    observation.managed_installation = Some(id.clone());
    dialog.status = Some(observation.clone());
    assert!(dialog.request().is_none());
    observation.can_update = true;
    dialog.status = Some(observation.clone());
    assert_eq!(
        dialog.request(),
        Some(AppActionPreviewRequest {
            app_id: AppId::OpenCode,
            action: AppLifecycleAction::Update,
            target: AppActionTarget::Installation { installation_id: id },
        })
    );
    observation.version_mode = Mode::Unavailable;
    dialog.status = Some(observation);
    assert!(dialog.request().is_none());
    dialog.product = Some(AppId::Trae);
    dialog.status = Some(status(AppId::Trae, Mode::InPlace));
    assert_eq!(
        dialog.request(),
        Some(AppActionPreviewRequest {
            app_id: AppId::Trae,
            action: AppLifecycleAction::Install,
            target: AppActionTarget::Environment { environment: AppInstallationEnvironment::Linux },
        })
    );
}

#[test]
fn native_cli_dialog_submitted_operation_survives_switch_and_refreshes_only_its_product() {
    let mut state = State::default();
    let product = AppId::Cursor;
    let key = open(&mut state, product);
    dispatch(&mut state, Event::Detected(key, Ok(status(product, Mode::InPlace))));
    dispatch(&mut state, Event::Start(key));
    let request = state.operations[&product].request.clone().unwrap();
    assert_eq!(
        request.target,
        AppActionTarget::Environment { environment: AppInstallationEnvironment::Linux }
    );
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
