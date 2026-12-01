use super::*;
use axum::{Extension, body::Body, http::Request};
use tower::ServiceExt;
use vw_api_transport::TenantScope;

#[tokio::test]
async fn model_connection_gitlab_oauth_rejects_an_unregistered_issuer() {
    let home = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::for_home(home.path()).unwrap();
    let app = crate::gateway::api::handlers::provider::router::<()>()
        .layer(Extension(TenantScope::default()))
        .layer(Extension(database));
    let response = app
        .oneshot(
            Request::post("/provider/connections")
                .header("content-type", "application/json")
                .header("x-directory", home.path().to_str().unwrap())
                .body(Body::from(
                    r#"{"provider_id":"gitlab","method_id":"gitlab-duo-oauth","input":{"instance_url":"https://unregistered.invalid"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn model_connection_gitlab_oauth_scopes_models_and_streams_after_rotation() {
    use axum::{Router, extract::ConnectInfo};
    use gitlab_oauth::{Account, METHOD_ID, register_fixture};
    use model_types::ProviderConnectResult;
    use serde_json::{Value, json};
    use std::time::Duration;

    const CHILD: &str = "SHIJU_GITLAB_DUO_OAUTH_FIXTURE";
    const TEST: &str = "model_connection_gitlab_oauth_scopes_models_and_streams_after_rotation";
    if std::env::var_os(CHILD).is_none() {
        let root = tempfile::tempdir().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let output = tokio::time::timeout(
            Duration::from_secs(90),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &format!("{module}::{TEST}"), "--nocapture"])
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("HOME", root.path())
                .env("TMPDIR", root.path())
                .env("VIBEWINDOW_TEST_ROOT", root.path())
                .env("VIBEWINDOW_CONFIG_DIR", root.path().join("config"))
                .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
                .env(CHILD, "1")
                .current_dir(root.path())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let a = Fixture::start("alpha").await;
    let b = Fixture::start("bravo").await;
    register_fixture(&a.url, "client-alpha");
    register_fixture(&b.url, "client-bravo");
    let tenant = TenantScope::default();
    let app = Router::new()
        .merge(crate::gateway::api::handlers::provider::router())
        .layer(Extension(tenant.clone()))
        .layer(Extension(ConnectInfo(std::net::SocketAddr::from(([127, 0, 0, 1], 40000)))));
    let workspace = tempfile::tempdir().unwrap();
    let first = workspace.path().join("first");
    let second = workspace.path().join("second");
    for (dir, remote) in [
        (&first, format!("{}/group/one.git", a.url)),
        (&second, format!("{}/group/two.git", b.url)),
    ] {
        let repo = git2::Repository::init(dir).unwrap();
        repo.remote("origin", &remote).unwrap();
    }
    let first = first.canonicalize().unwrap().to_string_lossy().into_owned();
    let second = second.canonicalize().unwrap().to_string_lossy().into_owned();

    let initial = connect(&app, &first, &a, "1").await;
    let other_account = connect(&app, &first, &a, "2").await;
    let other_instance = connect(&app, &second, &b, "2").await;
    assert_ne!(initial, other_account);
    assert_ne!(other_account, other_instance);

    assert_eq!(select(&app, &first, &initial).await.status(), StatusCode::OK);
    let account = Account::selected(&tenant, &first, &initial).unwrap();
    let foreign_tenant = TenantScope::new("other-gateway", "other-tenant").unwrap();
    assert!(Account::selected(&foreign_tenant, &first, &initial).is_err());
    let (one, two) = tokio::join!(account.models(), account.models());
    let one = one.ok().unwrap();
    assert!(one == two.ok().unwrap());
    assert_eq!(a.rotations.load(std::sync::atomic::Ordering::SeqCst), 1);
    let first_model = one.model_ids.into_iter().next().unwrap();

    assert!(
        gateway(&app, &first, "GET", "/provider?refresh=true".into(), Value::Null)
            .await
            .status()
            .is_success()
    );
    let sse = crate::session::ui_store::with_tenant_scope(
        tenant.clone(),
        crate::gateway::instance::with_instance(first.clone(), {
            let tenant = tenant.clone();
            let initial = initial.clone();
            let first_model = first_model.clone();
            move || {
                Box::pin(async move {
                    let model = crate::provider::provider::get_model_for_connection(
                        "gitlab",
                        &first_model,
                        &initial,
                    )
                    .await
                    .unwrap();
                    let binding = model_transport::ConnectionRelayIdentity {
                        relay: crate::model_relay::RelayIdentity {
                            tenant,
                            project: agent_project::instance::project().unwrap().id.clone(),
                            provider: "gitlab".into(),
                            model: first_model,
                            session: "gitlab-fixture:ordinary".into(),
                            generation: 0,
                        },
                        connection_id: initial,
                        revision: model.connection().unwrap().revision.clone(),
                    };
                    let response = gitlab_oauth::relay(
                        &binding,
                        &model,
                        "/v1/chat/completions",
                        br#"{"stream":true,"messages":[{"role":"user","content":"hello"}]}"#,
                        tokio_util::sync::CancellationToken::new(),
                    )
                    .await
                    .unwrap()
                    .unwrap();
                    Ok(axum::body::to_bytes(response.into_body(), 64 * 1024).await.unwrap())
                })
            }
        }),
    )
    .await
    .unwrap();
    let sse = String::from_utf8_lossy(&sse);
    assert_eq!(sse.matches("\"content\":\"hello\"").count(), 1);
    assert!(sse.contains("\"content\":\" world\""));
    assert!(sse.contains("data: [DONE]"));
    assert_eq!(a.rotations.load(std::sync::atomic::Ordering::SeqCst), 1);

    assert_eq!(select(&app, &first, &other_account).await.status(), StatusCode::OK);
    assert!(Account::selected(&tenant, &first, &initial).is_err());
    let different_account = Account::selected(&tenant, &first, &other_account).unwrap();
    let grants = different_account.models().await.unwrap();
    assert!(!grants.model_ids.contains(&first_model));

    assert_eq!(select(&app, &second, &initial).await.status(), StatusCode::OK);
    assert!(Account::selected(&tenant, &second, &initial).is_err());
    assert_eq!(select(&app, &second, &other_instance).await.status(), StatusCode::OK);
    let different_project = Account::selected(&tenant, &second, &other_instance).unwrap();
    let grants = different_project.models().await.unwrap();
    assert!(grants.endpoint.unwrap().url.starts_with(&b.url));
    assert!(grants.model_ids.iter().all(|model| model.contains("bravo-22-2")));
    assert_eq!(b.rotations.load(std::sync::atomic::Ordering::SeqCst), 0);

    async fn connect(app: &Router, directory: &str, fixture: &Fixture, subject: &str) -> String {
        let response = gateway(app, directory, "POST", "/provider/connections".into(), json!({
            "provider_id": "gitlab", "method_id": METHOD_ID, "input": {"instance_url": fixture.url},
        })).await;
        assert!(response.status().is_success());
        let ProviderConnectResult::Pending {
            flow: ProviderConnectionFlow::Pending { flow_id, .. },
            challenge: Some(challenge),
        } = serde_json::from_value(read(response).await).unwrap()
        else {
            panic!("expected pending login")
        };
        let url = reqwest::Url::parse(&challenge.verification_url).unwrap();
        let parameters = url.query_pairs().collect::<std::collections::HashMap<_, _>>();
        assert!(url.as_str().starts_with(&fixture.url));
        assert_eq!(parameters["client_id"], format!("client-{}", fixture.name));
        assert_eq!(parameters["code_challenge_method"], "S256");
        *fixture.challenge.lock().unwrap() = parameters["code_challenge"].to_string();
        let mut callback = reqwest::Url::parse(&parameters["redirect_uri"]).unwrap();
        callback
            .query_pairs_mut()
            .append_pair("state", &parameters["state"])
            .append_pair("code", subject);
        reqwest::get(callback).await.unwrap().error_for_status().unwrap();
        let uri = format!("/provider/connections/flows/{METHOD_ID}/{flow_id}");
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let response = gateway(app, directory, "GET", uri.clone(), Value::Null).await;
                assert!(response.status().is_success());
                let json = read(response).await;
                assert!(!json.to_string().contains("access-"));
                match serde_json::from_value::<ProviderConnectionFlow>(json).unwrap() {
                    ProviderConnectionFlow::Connected { connection } => {
                        break connection.connection_id;
                    }
                    ProviderConnectionFlow::Pending { .. } => {
                        tokio::time::sleep(Duration::from_millis(40)).await
                    }
                    result => panic!("unexpected authorization result {result:?}"),
                }
            }
        })
        .await
        .unwrap()
    }

    async fn select(app: &Router, dir: &str, connection: &str) -> axum::response::Response {
        gateway(app, dir, "POST", format!("/provider/connections/{connection}/select"), Value::Null)
            .await
    }

    async fn gateway(
        app: &Router,
        directory: &str,
        method: &str,
        uri: String,
        input: Value,
    ) -> axum::response::Response {
        app.clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("content-type", "application/json")
                    .header("x-directory", directory)
                    .body(Body::from(input.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn read(response: axum::response::Response) -> Value {
        serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 2 * 1024 * 1024).await.unwrap(),
        )
        .unwrap()
    }
}

struct Fixture {
    url: String,
    name: &'static str,
    rotations: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    challenge: std::sync::Arc<std::sync::Mutex<String>>,
    server: tokio::task::JoinHandle<()>,
}

impl Fixture {
    async fn start(name: &'static str) -> Self {
        use axum::{
            Json, Router,
            extract::{Path, WebSocketUpgrade, ws::Message},
            http::HeaderMap,
            routing::{get, post},
        };
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        use serde_json::{Value, json};
        use sha2::{Digest, Sha256};
        use std::{
            collections::HashMap,
            sync::{
                Arc, Mutex,
                atomic::{AtomicUsize, Ordering},
            },
        };

        let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", upstream.local_addr().unwrap());
        let rotations = Arc::new(AtomicUsize::new(0));
        let challenge = Arc::new(Mutex::new(String::new()));
        let app = Router::new()
            .route("/oauth/token", post({
                let rotations = rotations.clone();
                let challenge = challenge.clone();
                move |body: String| {
                    let rotations = rotations.clone();
                    let challenge = challenge.clone();
                    async move {
                        let fields: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes()).collect();
                        assert_eq!(fields["client_id"], format!("client-{name}"));
                        assert!(fields["redirect_uri"].starts_with("http://127.0.0.1:"));
                        if fields["grant_type"] == "refresh_token" {
                            assert_eq!(fields["refresh_token"], format!("refresh-{name}-1"));
                            assert_eq!(rotations.fetch_add(1, Ordering::SeqCst), 0);
                            Json(json!({"access_token":format!("access-{name}-rotated-1"),
                                "refresh_token":format!("refresh-{name}-rotated-1"),"expires_in":3600}))
                        } else {
                            assert_eq!(fields["grant_type"], "authorization_code");
                            assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(fields["code_verifier"].as_bytes())),
                                *challenge.lock().unwrap());
                            let code = &fields["code"];
                            Json(json!({"access_token":format!("access-{name}-{code}"),
                                "refresh_token":format!("refresh-{name}-{code}"), "expires_in":if code == "1" {1} else {3600}}))
                        }
                    }
                }
            }))
            .route("/api/v4/user", get(move |headers: HeaderMap| async move {
                Json(json!({"id": fixture_user(&headers, name)}))
            }))
            .route("/api/v4/projects/{project}", get(move |Path(project): Path<String>, headers: HeaderMap| async move {
                fixture_user(&headers, name);
                let id = match (name, project.as_str()) {
                    ("alpha", "group/one") => 11,
                    ("bravo", "group/two") => 22,
                    _ => panic!("unexpected GitLab project"),
                };
                Json(json!({"id":id, "path_with_namespace":project, "namespace":{"id":10}}))
            }))
            .route("/api/graphql", post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
                let user = fixture_user(&headers, name);
                let project = if name == "alpha" { 11 } else { 22 };
                assert_eq!(body["variables"]["id"], format!("gid://gitlab/Project/{project}"));
                Json(json!({"data":{"aiChatAvailableModels":{"defaultModel":{
                    "name":"fixture", "ref":format!("{name}-{project}-{user}")
                }}}}))
            }))
            .route("/api/v4/ai/duo_workflows/workflows", post(move |headers: HeaderMap, Json(body): Json<Value>| async move {
                assert_eq!(headers["authorization"], "Bearer access-alpha-rotated-1");
                assert_eq!(body["project_id"], "11");
                assert_eq!(body["agent_privileges"], json!([]));
                Json(json!({"id":123}))
            }))
            .route("/api/v4/ai/duo_workflows/ws", get(move |headers: HeaderMap, ws: WebSocketUpgrade| async move {
                assert_eq!(headers["authorization"], "Bearer access-alpha-rotated-1");
                assert_eq!(headers["x-gitlab-project-id"], "11");
                ws.on_upgrade(|mut socket| async move {
                    let request = socket.recv().await.unwrap().unwrap().into_text().unwrap();
                    let request: Value = serde_json::from_str(&request).unwrap();
                    assert_eq!(request["startRequest"]["workflowID"], "123");
                    for (content, status) in [("hello", "RUNNING"), ("hello world", "FINISHED")] {
                        let checkpoint = json!({"channel_values":{"ui_chat_log":[{
                            "message_type":"agent","message_id":"fixture-message","content":content
                        }]}});
                        socket.send(Message::text(json!({"newCheckpoint":{
                            "checkpoint":checkpoint.to_string(), "status":status
                        }}).to_string())).await.unwrap();
                    }
                })
            }));
        let server = tokio::spawn(async move { axum::serve(upstream, app).await.unwrap() });
        Self { url, name, rotations, challenge, server }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn fixture_user(headers: &axum::http::HeaderMap, instance: &str) -> u64 {
    headers["authorization"]
        .to_str()
        .unwrap()
        .strip_prefix(&format!("Bearer access-{instance}-"))
        .expect("credential reached a foreign issuer")
        .trim_start_matches("rotated-")
        .parse()
        .unwrap()
}
