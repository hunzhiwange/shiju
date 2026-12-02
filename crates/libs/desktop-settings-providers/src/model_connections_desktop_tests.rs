#[path = "host_module_36_tests/server.rs"]
mod server;

use crate::provider_message::{ConnectionEvent, Message, SettingsMessage};
use crate::provider_state::ProviderSettingsState;
use crate::state::ModelSettingsState;
use gateway_endpoint::GatewayEndpoint;
use iced::{Task, futures::StreamExt};
use serde_json::{Value, json};
use std::{
    sync::mpsc::{Receiver, Sender},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(5);
const PROVIDER: &str = "shiju-desktop-connection-fixture";
const KEY: &str = "fixture-only-key";
const LOGIN: &str = "https://login.fixture.invalid/authorize";
const PROJECT_DIRECTORY: &str = "/fixture/project";

type Pending = tokio::task::JoinHandle<Option<Message>>;

struct Fixture {
    endpoint: GatewayEndpoint,
    requests: Receiver<String>,
    responses: Sender<Option<String>>,
    runtime: tokio::runtime::Runtime,
    state: ProviderSettingsState,
    models: ModelSettingsState,
}

impl Fixture {
    fn with(test: impl FnOnce(&mut Self)) {
        server::with_gateway(|endpoint, requests, responses| {
            test(&mut Self {
                endpoint,
                requests,
                responses,
                runtime: tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                    .unwrap(),
                state: Default::default(),
                models: Default::default(),
            });
        });
    }

    fn update(&mut self, message: SettingsMessage) -> (Task<Message>, Option<Message>) {
        let config = desktop_config::ConfigAccess::new(self.endpoint.clone(), None);
        crate::provider_update::update(
            &mut self.state,
            Some(&mut self.models),
            self.endpoint.clone(),
            config,
            false,
            message,
        )
    }

    fn event(&mut self, event: ConnectionEvent) -> (Task<Message>, Option<Message>) {
        self.update(SettingsMessage::ProviderConnection(event))
    }

    fn run(&self, task: Task<Message>) -> Pending {
        let mut stream = iced_runtime::task::into_stream(task).expect("message must start a task");
        self.runtime.spawn(async move {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    return Some(message);
                }
            }
            None
        })
    }

    fn finish(&mut self, pending: Pending) -> Task<Message> {
        let output = self
            .runtime
            .block_on(async { tokio::time::timeout(TIMEOUT, pending).await })
            .unwrap()
            .unwrap();
        let Some(Message::Settings(event)) = output else { panic!("missing update message") };
        self.update(event).0
    }

    fn exchange(&self, expected: &str, body: Value) -> Value {
        let request = self.requests.recv_timeout(TIMEOUT).expect("gateway request");
        let (head, input) = request.split_once("\r\n\r\n").unwrap();
        let query = match self.state.directory.as_deref() {
            Some(PROJECT_DIRECTORY) if expected.contains(" /v1/provider") => {
                "?directory=%2Ffixture%2Fproject"
            }
            _ => "",
        };
        assert_eq!(head.lines().next().unwrap(), format!("{expected}{query} HTTP/1.1"));
        self.responses.send(Some(body.to_string())).unwrap();
        if input.is_empty() { Value::Null } else { serde_json::from_str(input).unwrap() }
    }

    fn open(&mut self) {
        let (task, _) = self.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into()));
        let pending = self.run(task);
        self.exchange("GET /v1/provider/connection-methods", methods());
        drop(self.finish(pending));
        let modal = self.state.connect_modal.as_ref().unwrap();
        assert_eq!(modal.methods.len(), 2);
        assert_eq!(modal.selected_method.as_deref(), Some("api-key"));
        assert!(modal.api_key.is_empty());
        assert!(self.state.connect_error.is_none());
    }

    fn device(&mut self, url: &str, retry: u64) -> Task<Message> {
        drop(self.event(ConnectionEvent::ChooseMethod("device".into())));
        let task = self.update(SettingsMessage::ProviderConnectSubmit).0;
        let pending = self.run(task);
        let input = self.exchange(
            "POST /v1/provider/connections",
            json!({
                "state":"pending",
                "flow": {
                    "state":"pending", "flow_id":"fixture-flow",
                    "expires_at_ms": chrono::Utc::now().timestamp_millis() + 90_000,
                    "retry_after_seconds":retry
                },
                "challenge": {"verification_url": url, "user_code": "ABCD-EFGH"}
            }),
        );
        assert_eq!(input["method_id"], "device");
        assert_eq!(input["input"], json!({}));
        self.finish(pending)
    }

    fn refresh(&mut self, task: Task<Message>, connections: Value) {
        let pending = self.run(task);
        self.exchange("GET /v1/provider/connections", connections.clone());
        self.finish_refresh(pending, &connections);
    }

    fn finish_refresh(&mut self, pending: Pending, connections: &Value) {
        // A newly created first connection may inspect selections before the
        // provider snapshot fetch. Tests with an existing selection reply twice.
        let selected =
            connections.as_array().unwrap().iter().any(|connection| connection["selected"] == true);
        let io = json!({"text":true,"audio":false,"image":false,"video":false,"pdf":false});
        self.exchange(
            "GET /v1/provider",
            json!({"all":[{"source": if selected {"api"} else {"config"}, "id":PROVIDER,
                "name":"Fixture", "env":[], "models":{"fixture-model":{
                    "id":"fixture-model", "providerID":PROVIDER, "name":"Fixture model",
                    "api":{"id":"fixture-model","url":"https://models.fixture.invalid/v1"},
                    "capabilities":{"temperature":true,"reasoning":false,"attachment":false,
                        "toolcall":false,"input":io,"output":io,"interleaved":false},
                    "cost":{"input":0,"output":0,"cache":{"read":0,"write":0}},
                    "limit":{"context":1000,"output":1000},"status":"active","release_date":""
                }}}], "default":{}, "connected":[]}),
        );
        self.exchange("GET /v1/config", json!({}));
        drop(self.finish(pending));
        assert!(self.state.save_error.is_none());
        assert!(!self.state.loading);
    }
}

fn methods() -> Value {
    json!([
        {"provider_id":PROVIDER,"method_id":"api-key","label":"API key","kind":"api_key"},
        {"provider_id":PROVIDER,"method_id":"device","label":"Device sign-in","kind":"device_code",
        "trusted_login_hosts":["login.fixture.invalid"]}
    ])
}

fn summary(id: &str, method: &str, selected: bool) -> Value {
    json!({"connection_id":id, "provider_id":PROVIDER, "method_id":method, "selected":selected})
}

#[test]
fn model_connections_desktop_open_loads_declared_methods() {
    Fixture::with(|fixture| {
        fixture.open();
        assert!(fixture.requests.try_recv().is_err());
    });
}

#[test]
fn model_connections_desktop_defaults_to_an_existing_method_when_opened() {
    const CHATGPT: &str = "chatgpt-token-sharing";
    Fixture::with(|fixture| {
        let chatgpt = summary("chatgpt-1", CHATGPT, false);
        let unavailable = summary("retired-1", "retired", true);
        let other_provider = json!({
            "connection_id": "other-key", "provider_id": "other-provider",
            "method_id": "api-key", "selected": true
        });
        for (connections, expected) in [
            (json!([other_provider, unavailable, chatgpt]), CHATGPT),
            (json!([chatgpt, summary("key-1", "api-key", true)]), "api-key"),
        ] {
            fixture.state.connections = serde_json::from_value(connections).unwrap();
            let task = fixture.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into())).0;
            let pending = fixture.run(task);
            fixture.exchange(
                "GET /v1/provider/connection-methods",
                json!([
                    {"provider_id":PROVIDER,"method_id":"api-key","label":"API key","kind":"api_key"},
                    {"provider_id":PROVIDER,"method_id":CHATGPT,"label":"Continue with ChatGPT","kind":"browser"}
                ]),
            );
            drop(fixture.finish(pending));
            let modal = fixture.state.connect_modal.as_ref().unwrap();
            assert_eq!(modal.selected_method.as_deref(), Some(expected));
            drop(fixture.update(SettingsMessage::ProviderConnectClose));
            assert!(fixture.requests.try_recv().is_err());
        }
    });
}

#[test]
fn model_connections_desktop_key_uses_gateway_and_refreshes_models_without_local_auth() {
    let path = crate::provider_models::auth_filepath();
    assert!(auth_file_store::get_from(&path, PROVIDER).is_none());
    Fixture::with(|fixture| {
        fixture.open();
        drop(fixture.update(SettingsMessage::ProviderConnectApiKeyChanged(KEY.into())));
        let task = fixture.update(SettingsMessage::ProviderConnectSubmit).0;
        assert!(fixture.state.connect_modal.as_ref().unwrap().api_key.is_empty());
        let pending = fixture.run(task);
        let key = summary("key-1", "api-key", true);
        let input = fixture.exchange(
            "POST /v1/provider/connections",
            json!({"state":"connected","connection":key}),
        );
        assert_eq!(
            input,
            json!({"provider_id":PROVIDER,"method_id":"api-key","input":{"key":KEY}})
        );
        let refresh = fixture.finish(pending);
        fixture.refresh(refresh, json!([key]));
        assert!(fixture.state.connect_modal.is_none());
        assert!(fixture.state.providers[0].connected);
        assert_eq!(fixture.models.providers[0].id, PROVIDER);
        assert_eq!(fixture.models.providers[0].models[0].id, "fixture-model");
        assert!(fixture.models.providers[0].models[0].enabled);
        assert!(fixture.requests.try_recv().is_err());
    });
    assert!(auth_file_store::get_from(&path, PROVIDER).is_none());
}

#[test]
fn model_connections_desktop_device_waits_opens_trusted_url_cancels_and_expires() {
    Fixture::with(|fixture| {
        fixture.open();
        let poll = fixture.device(LOGIN, 60);
        let effect = fixture.event(ConnectionEvent::OpenBrowser).1;
        let Some(Message::OpenBrowser(url)) = effect else {
            panic!("trusted browser launch required")
        };
        assert_eq!(url.as_str(), LOGIN);
        let flow = fixture.state.connect_modal.as_ref().unwrap().flow.as_ref().unwrap();
        assert_eq!(flow.challenge.as_ref().unwrap().user_code.as_deref(), Some("ABCD-EFGH"));
        let pending_poll = fixture.run(poll);
        let task = fixture.update(SettingsMessage::ProviderConnectClose).0;
        let cancel = fixture.run(task);
        assert!(fixture.state.connect_modal.is_some());
        fixture.exchange(
            "DELETE /v1/provider/connections/flows/device/fixture-flow",
            json!({"state":"cancelled"}),
        );
        drop(fixture.finish(cancel));
        assert!(fixture.state.connect_modal.is_none());
        assert!(
            fixture
                .runtime
                .block_on(async {
                    tokio::time::timeout(TIMEOUT, pending_poll).await.unwrap().unwrap()
                })
                .is_none()
        );

        fixture.open();
        let poll = fixture.device(LOGIN, 1);
        let pending = fixture.run(poll);
        fixture.exchange(
            "GET /v1/provider/connections/flows/device/fixture-flow",
            json!({"state":"expired"}),
        );
        drop(fixture.finish(pending));
        let modal = fixture.state.connect_modal.as_ref().unwrap();
        assert!(modal.flow.is_none());
        assert_eq!(fixture.state.connect_error.as_deref(), Some("授权已过期，请重新连接"));
        let retry = fixture.device("https://login.fixture.invalid.evil.invalid/authorize", 1);
        assert!(iced_runtime::task::into_stream(retry).is_none());
        assert!(fixture.event(ConnectionEvent::OpenBrowser).1.is_none());
        assert_eq!(fixture.state.connect_error.as_deref(), Some("网关返回了不受信任的授权链接"));
    });
}

#[test]
fn model_connections_desktop_select_and_revoke_address_one_connection() {
    Fixture::with(|fixture| {
        fixture.open();
        let (key, device) =
            (summary("key-1", "api-key", true), summary("device-1", "device", false));
        fixture.state.connections = serde_json::from_value(json!([key, device])).unwrap();
        let task = fixture.event(ConnectionEvent::Use("device-1".into())).0;
        let pending = fixture.run(task);
        let key = summary("key-1", "api-key", false);
        let device = summary("device-1", "device", true);
        fixture.exchange("POST /v1/provider/connections/device-1/select", device.clone());
        let refresh = fixture.finish(pending);
        fixture.refresh(refresh, json!([key, device]));
        assert_eq!(fixture.state.connections.len(), 2);
        assert!(fixture.state.connections[1].selected);

        drop(fixture.event(ConnectionEvent::ConfirmRevoke("key-1".into())));
        let task = fixture.event(ConnectionEvent::Revoke("key-1".into())).0;
        let pending = fixture.run(task);
        fixture.exchange("DELETE /v1/provider/connections/key-1", json!(true));
        let refresh = fixture.finish(pending);
        fixture.refresh(refresh, json!([device]));
        assert_eq!(fixture.state.connections.len(), 1);
        assert_eq!(fixture.state.connections[0].connection_id, "device-1");
    });
}

#[test]
fn model_connections_desktop_reports_gateway_disconnect() {
    Fixture::with(|fixture| {
        let task = fixture.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into())).0;
        let pending = fixture.run(task);
        assert!(
            fixture
                .requests
                .recv_timeout(TIMEOUT)
                .unwrap()
                .starts_with("GET /v1/provider/connection-methods ")
        );
        fixture.responses.send(None).unwrap();
        drop(fixture.finish(pending));
        assert_eq!(fixture.state.connect_error.as_deref(), Some("无法完成网关连接操作，请重试"));
        assert!(fixture.state.connect_modal.as_ref().unwrap().methods.is_empty());
    });
}

#[test]
fn model_connections_desktop_custom_key_uses_connection_route() {
    let path = crate::provider_models::auth_filepath();
    assert!(auth_file_store::get_from(&path, PROVIDER).is_none());
    Fixture::with(|fixture| {
        fixture.state.custom_provider_modal_open = true;
        fixture.state.custom.provider_id = PROVIDER.into();
        fixture.state.custom.base_url = "https://models.fixture.invalid/v1".into();
        fixture.state.custom.api_key = KEY.into();
        fixture.state.custom.models[0].model_id = "fixture-model".into();
        let task = fixture.update(SettingsMessage::CustomProviderSave).0;
        assert!(fixture.state.custom.api_key.is_empty());
        let pending = fixture.run(task);
        fixture.exchange("GET /v1/config", json!({}));
        let patch = fixture.exchange("PATCH /v1/global/config", json!({}));
        assert_eq!(patch["providers"][PROVIDER]["api"], "https://models.fixture.invalid/v1");
        assert!(!patch.to_string().contains(KEY));
        fixture.exchange("GET /v1/provider/connection-methods", methods());
        let key = summary("key-1", "api-key", true);
        let input = fixture.exchange(
            "POST /v1/provider/connections",
            json!({"state": "connected", "connection": key}),
        );
        assert_eq!(input["input"]["key"], KEY);
        fixture.exchange("GET /v1/provider/connections", json!([key]));
        fixture.exchange("GET /v1/provider", json!({"all":[],"default":{},"connected":[]}));
        fixture.exchange("GET /v1/config", json!({}));
        drop(fixture.finish(pending));
        assert!(fixture.state.save_error.is_none());
        assert!(!fixture.state.custom_provider_modal_open);
        assert!(fixture.state.custom.api_key.is_empty());
        assert!(fixture.requests.try_recv().is_err());
    });
    assert!(auth_file_store::get_from(&path, PROVIDER).is_none());
}

#[test]
fn model_connections_desktop_sends_only_declared_required_fields_for_local_runtime() {
    Fixture::with(|fixture| {
        let task = fixture.update(SettingsMessage::ProviderConnectOpen(PROVIDER.into())).0;
        let pending = fixture.run(task);
        fixture.exchange("GET /v1/provider/connection-methods", json!([{
            "provider_id": PROVIDER, "method_id":"local", "label":"Desktop runtime", "kind":"local",
            "required_fields":[{"id":"profile","label":"Runtime profile"}],
            "capabilities":["Completion","Tool calling"],
        }]));
        drop(fixture.finish(pending));
        let task = fixture.update(SettingsMessage::ProviderConnectSubmit).0;
        assert!(iced_runtime::task::into_stream(task).is_none());
        assert!(fixture.state.connect_error.is_some());
        drop(fixture.event(ConnectionEvent::FieldChanged("anything".into(), "ignored".into())));
        drop(fixture.event(ConnectionEvent::FieldChanged("profile".into(), " fixture ".into())));
        let task = fixture.update(SettingsMessage::ProviderConnectSubmit).0;
        let pending = fixture.run(task);
        let request = fixture.exchange(
            "POST /v1/provider/connections",
            json!({
                "state":"connected","connection":summary("local-1", "local", true)
            }),
        );
        assert_eq!(request["input"], json!({"profile":"fixture"}));
        assert_eq!(request["method_id"], "local");
        drop(fixture.finish(pending));
    });
}

#[test]
fn model_connections_desktop_device_completion_preserves_selected_key() {
    Fixture::with(|fixture| {
        fixture.open();
        let poll = fixture.device(LOGIN, 1);
        let pending = fixture.run(poll);
        let device = summary("device-1", "device", false);
        let key = summary("key-1", "api-key", true);
        fixture.exchange(
            "GET /v1/provider/connections/flows/device/fixture-flow",
            json!({"state":"connected","connection":device}),
        );
        let refresh = fixture.finish(pending);
        let pending = fixture.run(refresh);
        let connections = json!([key, device]);
        fixture.exchange("GET /v1/provider/connections", connections.clone());
        fixture.exchange("GET /v1/provider/connections", connections.clone());
        fixture.finish_refresh(pending, &connections);
        assert!(fixture.state.connect_modal.is_none());
        assert_eq!(fixture.state.connections.len(), 2);
        assert!(fixture.state.connections[0].selected);
        assert!(!fixture.state.connections[1].selected);
    });
}

#[path = "model_connections_end_to_end_tests.rs"]
mod end_to_end;
