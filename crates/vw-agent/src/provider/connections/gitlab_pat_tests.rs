use super::gitlab_pat;
use axum::{
    Extension, Json, Router,
    body::{Body, to_bytes},
    extract::{OriginalUri, Request, WebSocketUpgrade, ws::Message},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{any, get},
};
use model_types::{ProviderConnectResult, ProviderConnectionKind, ProviderConnectionMethod};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tower::ServiceExt;
use vw_api_transport::TenantScope;

const PAT: &str = "fixture-gitlab-pat";
const LIMITED_PAT: &str = "fixture-gitlab-read-api";
const CHILD: &str = "SHIJU_GITLAB_PAT_TEST_CHILD";
const TEST: &str = "model_connection_gitlab_pat_gateway_project_permissions";

#[test]
fn model_connection_gitlab_pat_instance_validation() {
    assert_eq!(gitlab_pat::instance(None).unwrap().as_str(), "https://gitlab.com/");
    assert_eq!(
        gitlab_pat::instance(Some("https://gitlab.example.test/gitlab")).unwrap().as_str(),
        "https://gitlab.example.test/gitlab/"
    );
    let repo_dir = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(repo_dir.path()).unwrap();
    repo.remote("origin", "git@gitlab.com:team/project.git").unwrap();
    let directory = repo_dir.path().to_str().unwrap();
    assert_eq!(
        super::gitlab_oauth::project_path(directory, &gitlab_pat::instance(None).unwrap())
            .as_deref(),
        Some("team/project"),
    );
    let self_managed = gitlab_pat::instance(Some("https://gitlab.example.test/gitlab")).unwrap();
    assert!(super::gitlab_oauth::project_path(directory, &self_managed).is_none());
    for invalid in [
        "http://gitlab.example.test",
        "https://gitlab.com/?token=secret",
        "https://gitlab.com@elsewhere.test",
        "https://gitlab.com/#elsewhere",
    ] {
        assert!(gitlab_pat::instance(Some(invalid)).is_err());
    }
}

#[tokio::test]
async fn model_connection_gitlab_pat_gateway_project_permissions() {
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("NO_PROXY", "127.0.0.1,localhost")
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .expect("isolated GitLab PAT test timed out")
        .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let revoked = Arc::new(AtomicBool::new(false));
    let captured = revoked.clone();
    let upstream = Router::new()
        .route(
            "/gitlab/api/v4/ai/duo_workflows/ws",
            get(|headers: HeaderMap, upgrade: WebSocketUpgrade| async move {
                assert_eq!(headers["private-token"], PAT);
                assert_eq!(headers["x-gitlab-project-id"], "42");
                assert!(!headers.contains_key("authorization"));
                upgrade.on_upgrade(|mut socket| async move {
                    let Message::Text(start) = socket.recv().await.unwrap().unwrap() else {
                        panic!("expected a Duo start request");
                    };
                    let start: Value = serde_json::from_str(&start).unwrap();
                    assert_eq!(start["startRequest"]["workflowID"], "93");
                    assert_eq!(start["startRequest"]["goal"], "hello");
                    socket
                        .send(Message::Text(
                            json!({"newCheckpoint":{"status":"FINISHED","content":"verified"}})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                })
            }),
        )
        .fallback(any(move |OriginalUri(uri): OriginalUri, request: Request| {
            let revoked = captured.clone();
            async move {
                assert!(request.headers().get("authorization").is_none());
                let token = request.headers()["private-token"].to_str().unwrap();
                if token == LIMITED_PAT {
                    assert_eq!(uri.path(), "/gitlab/api/v4/personal_access_tokens/self");
                    return Json(
                        json!({"active":true,"revoked":false,"user_id":7,"scopes":["read_api"]}),
                    )
                    .into_response();
                }
                assert_eq!(token, PAT);
                if revoked.load(Ordering::Relaxed) {
                    return StatusCode::UNAUTHORIZED.into_response();
                }
                match uri.path() {
                    "/gitlab/api/v4/personal_access_tokens/self" => {
                        Json(json!({"active":true,"revoked":false,"user_id":7,"scopes":["api"]}))
                            .into_response()
                    }
                    "/gitlab/api/v4/projects/team%2Fallowed" => Json(
                        json!({"id":42,"path_with_namespace":"team/allowed","namespace":{"id":5}}),
                    )
                    .into_response(),
                    "/gitlab/api/v4/projects/team%2Fdenied" => {
                        StatusCode::FORBIDDEN.into_response()
                    }
                    "/gitlab/api/graphql" => {
                        let payload: Value = serde_json::from_slice(
                            &to_bytes(request.into_body(), 65536).await.unwrap(),
                        )
                        .unwrap();
                        assert_eq!(payload["variables"]["id"], "gid://gitlab/Project/42");
                        Json(json!({"data":{"aiChatAvailableModels":{
                            "pinnedModel":{"ref":"__default__","name":"Pinned fixture model"},
                            "selectableModels":[{"ref":"unavailable","name":"Unavailable model"}]
                        }}}))
                        .into_response()
                    }
                    "/gitlab/api/v4/ai/duo_workflows/workflows" => {
                        let payload: Value = serde_json::from_slice(
                            &to_bytes(request.into_body(), 65536).await.unwrap(),
                        )
                        .unwrap();
                        assert_eq!(payload["project_id"], "42");
                        assert_eq!(payload["workflow_definition"], "chat");
                        assert_eq!(payload["agent_privileges"], json!([]));
                        Json(json!({"id":93})).into_response()
                    }
                    _ => StatusCode::NOT_FOUND.into_response(),
                }
            }
        }));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let _server = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
        axum::serve(listener, upstream).await.unwrap();
    }));
    let instance = format!("http://{address}/gitlab");
    let allowed = project(&instance, "allowed");
    let denied = project(&instance, "denied");
    let tenant = TenantScope::default();
    let app =
        crate::gateway::api::handlers::provider::router::<()>().layer(Extension(tenant.clone()));

    let (status, body) = call(&app, "GET", "/provider/connection-methods", &allowed, None).await;
    assert_eq!(status, StatusCode::OK);
    let methods: Vec<ProviderConnectionMethod> = serde_json::from_str(&body).unwrap();
    let method = methods.iter().find(|method| method.method_id == gitlab_pat::METHOD_ID).unwrap();
    assert_eq!(method.provider_id, "gitlab");
    assert_eq!(method.kind, ProviderConnectionKind::ApiKey);
    assert!(method.required_fields.iter().any(|field| field.id == "key" && field.secret));
    assert!(method.required_fields.iter().any(|field| field.id == "instance_url" && !field.secret));

    let input = |instance: &str| {
        json!({"provider_id":"gitlab","method_id":gitlab_pat::METHOD_ID,
        "input":{"instance_url":instance,"key":PAT}})
    };
    let (status, _) =
        call(&app, "POST", "/provider/connections", &allowed, Some(input("https://gitlab.com")))
            .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut limited = input(&instance);
    limited["input"]["key"] = LIMITED_PAT.into();
    let (status, body) = call(&app, "POST", "/provider/connections", &allowed, Some(limited)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!body.contains(LIMITED_PAT));

    let (status, body) =
        call(&app, "POST", "/provider/connections", &allowed, Some(input(&instance))).await;
    assert!(status.is_success(), "{status} {body}");
    assert!(!body.contains(PAT));
    let ProviderConnectResult::Connected { connection } = serde_json::from_str(&body).unwrap()
    else {
        panic!("expected a saved GitLab connection");
    };
    let route = format!("/provider/connections/{}", connection.connection_id);
    for directory in [&allowed, &denied] {
        let (status, body) = call(&app, "POST", &format!("{route}/select"), directory, None).await;
        assert!(status.is_success(), "{status} {body}");
    }
    assert!(has_model(&tenant, &allowed, &connection.connection_id).await);
    assert!(!has_model(&tenant, &denied, &connection.connection_id).await);
    let result =
        ordinary_stream(&tenant, &allowed, &connection.connection_id, revoked.clone()).await;
    assert_eq!(result, "verified");

    revoked.store(true, Ordering::Relaxed);
    assert!(!has_model(&tenant, &allowed, &connection.connection_id).await);
    let (status, _) = call(&app, "DELETE", &route, &allowed, None).await;
    assert!(status.is_success());
    revoked.store(false, Ordering::Relaxed);
    assert!(!has_model(&tenant, &allowed, &connection.connection_id).await);
}

fn project(instance: &str, name: &str) -> std::path::PathBuf {
    let directory = std::env::current_dir().unwrap().join(name);
    let repo = git2::Repository::init(&directory).unwrap();
    repo.remote("origin", &format!("{instance}/team/{name}.git")).unwrap();
    directory
}

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    directory: &std::path::Path,
    body: Option<Value>,
) -> (StatusCode, String) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("x-directory", directory.to_str().unwrap())
                .header("content-type", "application/json")
                .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap().to_vec();
    (status, String::from_utf8(body).unwrap())
}

async fn has_model(tenant: &TenantScope, directory: &std::path::Path, connection: &str) -> bool {
    let connection = connection.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(directory.to_path_buf(), None, move || {
            Box::pin(async move {
                let _ = crate::provider::provider::settings_provider_list(true).await;
                let model = |id| {
                    crate::provider::provider::get_model_for_connection("gitlab", id, &connection)
                };
                use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
                use sha2::{Digest, Sha256};
                let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(b"unavailable"));
                assert!(
                    model(&format!("duo-workflow-unavailable-{}", &digest[..16])).await.is_err()
                );
                model("duo-workflow-default").await.is_ok()
            })
        }),
    )
    .await
    .unwrap()
}

async fn ordinary_stream(
    tenant: &TenantScope,
    directory: &std::path::Path,
    connection: &str,
    revoked: Arc<AtomicBool>,
) -> String {
    use llm_runtime::{
        StreamEvent,
        types::{AgentInfo, StreamInput},
    };
    use message_types::{ModelRef, UserInfo, UserTime};

    let connection = connection.to_owned();
    crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        agent_project::instance::provide(directory.to_path_buf(), None, move || {
            Box::pin(async move {
                let model = crate::provider::provider::get_model_for_connection(
                    "gitlab",
                    "duo-workflow-default",
                    &connection,
                )
                .await
                .unwrap();
                let input = StreamInput {
                    user: UserInfo {
                        id: "msg_fixture".into(),
                        session_id: "ses_fixture".into(),
                        time: UserTime { created: 123 },
                        summary: None,
                        agent: "build".into(),
                        model: ModelRef {
                            provider_id: model.provider_id.clone(),
                            model_id: model.id.clone(),
                        },
                        system: None,
                        tools: None,
                        variant: None,
                    },
                    session_id: "ses_fixture".into(),
                    model,
                    agent: AgentInfo {
                        name: "build".into(),
                        mode: "build".into(),
                        prompt: None,
                        temperature: None,
                        top_p: None,
                        options: Default::default(),
                        permission: Default::default(),
                    },
                    system: Vec::new(),
                    abort: None,
                    messages: vec![json!({"role":"user", "content":"hello"})],
                    small: false,
                    tools: Default::default(),
                    retries: 0,
                    retry_in_caller: true,
                };
                let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
                crate::session::llm::stream(input.clone(), move |event| {
                    if let StreamEvent::Delta(text) = event {
                        send.send(text).unwrap();
                    }
                })
                .await
                .unwrap();
                revoked.store(true, Ordering::Relaxed);
                assert!(crate::session::llm::stream(input, |_| {}).await.is_err());
                receive.try_recv().unwrap()
            })
        }),
    )
    .await
    .unwrap()
}
