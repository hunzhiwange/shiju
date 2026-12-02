#[cfg(unix)]
use std::{os::unix::process::CommandExt, time::Instant};

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Query, Request, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use uuid::Uuid;
use vw_agent::config::ConfigExt;
use vw_api_transport::{
    COMPANY_ID_HEADER, DEFAULT_COMPANY_ID, DEFAULT_PLATFORM_ID, PLATFORM_ID_HEADER, TenantScope,
};

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[path = "employee_acp_external_model.rs"]
mod external_model;

#[cfg(unix)]
const SEED_BINARY: &str = "SHIJU_EMPLOYEE_ACP_FIXTURE_BINARY";
const FIXTURE_ADDRESS: &str = "SHIJU_EMPLOYEE_ACP_FIXTURE_ADDRESS";
const NEGATIVE_CONTROL: &str = "SHIJU_EMPLOYEE_ACP_WRONG_ACCOUNT";
const AT: &str = "2026-11-21T00:00:00Z";
const BASE: &str = "/sj/agent/api/v1/";
const PRIVATE: Target = Target {
    collection: "assistants",
    id: "private-worker",
    kind: "private",
    product_kind: "PRIVATE_DIRECT",
};
const SHARED: Target = Target {
    collection: "employees",
    id: "shared-worker",
    kind: "shared",
    product_kind: "SHARED_DIRECT",
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    collection: &'static str,
    id: &'static str,
    kind: &'static str,
    product_kind: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Account {
    user: &'static str,
    pairing: &'static str,
    login: &'static str,
}

const ALICE: Account = Account { user: "101", pairing: "fixture-pair-a", login: "fixture-login-a" };
const BOB: Account = Account { user: "102", pairing: "fixture-pair-b", login: "fixture-login-b" };

struct Turn {
    id: Uuid,
    message: Uuid,
    reply: Uuid,
    text: String,
    answer: String,
    key: String,
    status: &'static str,
    streamed: bool,
}

impl Turn {
    fn user_message(&self) -> Value {
        json!({"message_id":self.message,"sender":"user","body":self.text,"created_at":AT})
    }

    fn reply_message(&self) -> Value {
        json!({"message_id":self.reply,"sender":"employee","body":self.answer,
            "reply_to_message_id":self.message,"created_at":AT})
    }

    fn status(&self) -> Value {
        json!({"turn_id":self.id,"user_message_id":self.message,"employee_version_id":"fixture-version",
            "status":self.status,"created_at":AT,"updated_at":AT})
    }
}

struct Conversation {
    owner: Account,
    target: Target,
    turns: Vec<Turn>,
}

impl Conversation {
    fn metadata(&self, id: Uuid) -> Value {
        json!({"conversation_id":id,"assistant_id":self.target.id,"kind":self.target.product_kind,
            "active_version_id":"fixture-version","title":"Fixture","status":"ACTIVE","created_at":AT,"updated_at":AT})
    }

    fn history(&self) -> Value {
        let mut messages = Vec::new();
        for turn in &self.turns {
            messages.push(turn.user_message());
            if turn.status == "COMPLETED" {
                messages.push(turn.reply_message());
            }
        }
        json!({"messages":messages,"turns":self.turns.iter().map(Turn::status).collect::<Vec<_>>()})
    }
}

#[derive(Default)]
struct Product {
    conversations: HashMap<Uuid, Conversation>,
    sends: Vec<(Uuid, String, String)>,
    histories: Vec<(Uuid, &'static str)>,
    iam_checks: Vec<&'static str>,
    stream_reads: HashMap<Uuid, usize>,
    unexpected: Vec<String>,
    revoked: bool,
    revoked_requests: usize,
}

async fn employee_product(
    State(product): State<Arc<Mutex<Product>>>,
    Query(query): Query<HashMap<String, String>>,
    request: Request,
) -> Response {
    let (parts, body) = request.into_parts();
    let Some(account) = [ALICE, BOB]
        .into_iter()
        .find(|a| parts.headers.get("x-api-key").is_some_and(|key| key == a.login))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if parts.uri.path() == "/iam/api/v1/me" && parts.method == Method::GET {
        product.lock().unwrap().iam_checks.push(account.user);
        let user = if std::env::var_os(NEGATIVE_CONTROL).is_some() && account == ALICE {
            BOB.user
        } else {
            account.user
        };
        return Json(json!({"code":200,"message":"","data":{
            "user_id":user,"company_id":DEFAULT_COMPANY_ID,"account_id":user,"account_name":"fixture","name":"Fixture",
            "source_type":"manual","external_user_id":"","allow_console_login":true,"status":"enabled",
        }})).into_response();
    }
    let route: Vec<_> = parts.uri.path().strip_prefix(BASE).unwrap_or("").split('/').collect();
    let key = parts
        .headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty());
    let bytes = axum::body::to_bytes(body, 16_384).await.unwrap();
    let payload: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let mut product = product.lock().unwrap();

    match (parts.method.clone(), route.as_slice()) {
        (Method::GET, [collection, employee, "conversations"]) => {
            let items: Vec<_> = product
                .conversations
                .iter()
                .filter(|(_, c)| {
                    c.owner == account
                        && c.target.collection == *collection
                        && c.target.id == *employee
                })
                .map(|(&id, c)| c.metadata(id))
                .collect();
            if product.revoked && account == ALICE && *employee == SHARED.id {
                product.revoked_requests += 1;
                return StatusCode::FORBIDDEN.into_response();
            }
            Json(json!({"items":items})).into_response()
        }
        (Method::POST, [collection, employee, "conversations"]) => {
            let Some(target) = [PRIVATE, SHARED]
                .into_iter()
                .find(|t| t.collection == *collection && t.id == *employee)
            else {
                product.unexpected.push(parts.uri.path().to_owned());
                return StatusCode::NOT_FOUND.into_response();
            };
            let id = Uuid::new_v4();
            product
                .conversations
                .insert(id, Conversation { owner: account, target, turns: Vec::new() });
            submit(&mut product, id, key, &payload)
        }
        (method, ["conversations", id, tail @ ..]) => {
            let Ok(id) = Uuid::parse_str(id) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let Some(c) = product.conversations.get(&id) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            if c.owner != account {
                product.unexpected.push("cross-account conversation request".into());
                return StatusCode::FORBIDDEN.into_response();
            }
            if product.revoked && account == ALICE && c.target == SHARED {
                product.revoked_requests += 1;
                return StatusCode::FORBIDDEN.into_response();
            }
            match (method, tail) {
                (Method::GET, ["messages"])
                    if parts.headers.get("accept").is_some_and(|h| h == "text/event-stream") =>
                {
                    let turn_id = query.get("turn_id").and_then(|id| Uuid::parse_str(id).ok());
                    let Some(turn) = c.turns.iter().find(|t| Some(t.id) == turn_id && t.streamed)
                    else {
                        product.unexpected.push("unexpected turn stream".into());
                        return StatusCode::BAD_REQUEST.into_response();
                    };
                    let turn_id = turn.id;
                    let mut partial = turn.status();
                    partial["partial_reply"] = json!(turn.answer.split_once(' ').unwrap().0);
                    let mut completed = turn.status();
                    completed["status"] = json!("COMPLETED");
                    let reply = turn.reply_message();
                    let reads = product.stream_reads.entry(turn_id).or_default();
                    *reads += 1;
                    let mut stream = format!("data: {}\n\n", json!({"turn":partial}));
                    if *reads > 1 {
                        let conversation = product.conversations.get_mut(&id).unwrap();
                        let turn = conversation.turns.iter_mut().find(|t| t.id == turn_id).unwrap();
                        turn.status = "COMPLETED";
                        stream.push_str(&format!(
                            "data: {}\n\n",
                            json!({"turn":completed,"reply":reply})
                        ));
                    }
                    ([("content-type", "text/event-stream")], stream).into_response()
                }
                (Method::GET, ["messages"]) => {
                    let history = c.history();
                    product.histories.push((id, account.user));
                    Json(history).into_response()
                }
                (Method::POST, ["messages"]) => submit(&mut product, id, key, &payload),
                (Method::POST, ["turns", turn, "cancel"]) => {
                    let turn = Uuid::parse_str(turn).unwrap();
                    let turn = product
                        .conversations
                        .get_mut(&id)
                        .unwrap()
                        .turns
                        .iter_mut()
                        .find(|item| item.id == turn)
                        .unwrap();
                    assert_eq!(turn.status, "RESPONDING");
                    turn.status = "CANCELLED";
                    Json(turn.status()).into_response()
                }
                _ => {
                    product.unexpected.push(parts.uri.path().to_owned());
                    StatusCode::NOT_FOUND.into_response()
                }
            }
        }
        _ => {
            product.unexpected.push(parts.uri.path().to_owned());
            StatusCode::NOT_FOUND.into_response()
        }
    }
}

fn submit(product: &mut Product, id: Uuid, key: Option<&str>, payload: &Value) -> Response {
    let (Some(key), Some(text)) = (key, payload["message"].as_str()) else {
        product.unexpected.push("submission missing idempotency key or text".into());
        return StatusCode::BAD_REQUEST.into_response();
    };
    product.sends.push((id, key.into(), text.into()));
    let c = product.conversations.get_mut(&id).unwrap();
    let existing = c.turns.iter().position(|turn| turn.key == key);
    let index = if let Some(index) = existing {
        assert_eq!(c.turns[index].text, text);
        index
    } else {
        let answer = if text == "recall" {
            format!("marker {}", c.turns.first().expect("recall needs history").text)
        } else {
            format!("answer {text}")
        };
        let streamed = c.target == PRIVATE && matches!(text, "private-marker" | "recall");
        c.turns.push(Turn {
            id: Uuid::new_v4(),
            message: Uuid::new_v4(),
            reply: Uuid::new_v4(),
            text: text.into(),
            answer,
            key: key.into(),
            status: if text == "hold" || streamed { "RESPONDING" } else { "COMPLETED" },
            streamed,
        });
        c.turns.len() - 1
    };
    if text == "lost-response" && existing.is_none() {
        // The turn committed, but the caller received no successful submission response.
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let turn = &c.turns[index];
    (
        StatusCode::CREATED,
        Json(json!({"conversation":c.metadata(id),"message":turn.user_message(),
        "turn":turn.status(),"idempotent":existing.is_some(),"turn_events":turn.streamed})),
    )
        .into_response()
}

#[tokio::test]
#[ignore = "invoked by the roundtrip in an isolated process"]
async fn seed_gateway() {
    let root = std::env::current_dir().unwrap();
    let configured_root = PathBuf::from(std::env::var_os("VIBEWINDOW_TEST_ROOT").unwrap());
    assert_eq!(configured_root.canonicalize().unwrap(), root.canonicalize().unwrap());
    let _ = rustls::crypto::ring::default_provider().install_default();
    vw_agent::Config::load_or_init().await.unwrap();
    let tenant = TenantScope::default();
    let keys = [ALICE, BOB].map(|account| config_gateway::GatewaySkey {
        enabled: true,
        skey: None,
        skey_hash: gateway_pairing::pairing::hash_skey(account.pairing),
        masked_skey: String::new(),
        name: "fixture".into(),
        expires_at: None,
        user_id: Some(account.user.into()),
    });
    vw_agent::config::replace_gateway_skeys_for_tenant(&tenant, &keys).await.unwrap();
    let mut profile = agent_config::catalog::merged_agent_catalog(&Default::default())
        .remove("acp-employee-acp")
        .unwrap();
    profile.enabled = true;
    vw_agent::config::update_global_for_tenant(
        &tenant,
        json!({"gateway":{"auth_enabled":true},"agents":{"acp-employee-acp":profile}}),
    )
    .await
    .unwrap();
    #[cfg(unix)]
    {
        panic!(
            "exec shiju gateway: {}",
            gateway_command(Path::new(&std::env::var_os(SEED_BINARY).unwrap())).exec()
        );
    }
}

fn gateway_command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command.args(["gateway", "--host", "127.0.0.1", "--port", "0"]);
    command
}

fn gateway_fixture_environment(command: &mut Command, root: &Path, address: SocketAddr) {
    command
        .env_clear()
        .env("HOME", root)
        .env("TMPDIR", root)
        .env("VIBEWINDOW_TEST_ROOT", root)
        .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
        .env("VIBEWINDOW_MODELS_PATH", root.join("models.json"))
        .env(FIXTURE_ADDRESS, address.to_string())
        .current_dir(root)
        .stdin(Stdio::null());
    #[cfg(unix)]
    command.env("PATH", "/usr/bin:/bin");
    #[cfg(windows)]
    command
        .envs(std::env::var_os("SystemRoot").map(|value| ("SystemRoot", value)))
        .env("USERPROFILE", root)
        .env("APPDATA", root)
        .env("LOCALAPPDATA", root)
        .env("TEMP", root)
        .env("TMP", root);
}

struct Gateway {
    child: Child,
    base: String,
}

impl Drop for Gateway {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        #[cfg(unix)]
        {
            let _ =
                Command::new("/bin/kill").args(["-TERM", &self.child.id().to_string()]).status();
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Gateway {
    #[cfg(target_os = "linux")]
    fn held_employee_process(&self, binary: &Path) -> PathBuf {
        let tasks = fs::read_dir(format!("/proc/{}/task", self.child.id())).unwrap();
        let binary = fs::canonicalize(binary).unwrap();
        for task in tasks.flatten() {
            let Ok(children) = fs::read_to_string(task.path().join("children")) else {
                continue;
            };
            for pid in children.split_whitespace() {
                let process = Path::new("/proc").join(pid);
                let Ok(args) = fs::read(process.join("cmdline")) else {
                    continue;
                };
                let mut args = args.split(|&byte| byte == 0);
                let (Some(entry), Some(subcommand)) = (args.next(), args.next()) else {
                    continue;
                };
                if subcommand != b"employee-acp" {
                    continue;
                }
                use std::os::unix::ffi::OsStrExt;
                let entry = Path::new(std::ffi::OsStr::from_bytes(entry));
                assert!(entry.is_absolute(), "Employee ACP must use an absolute entry point");
                assert_eq!(fs::canonicalize(entry).unwrap(), binary);
                assert_eq!(fs::read_link(process.join("exe")).unwrap(), binary);
                return process;
            }
        }
        panic!("the gateway did not own a shiju employee-acp process during the held turn");
    }

    async fn start(
        binary: &Path,
        root: &Path,
        address: SocketAddr,
        seed: bool,
        client: &reqwest::Client,
    ) -> Self {
        let log = tempfile::NamedTempFile::new_in(root).unwrap();
        let output = OpenOptions::new().append(true).open(log.path()).unwrap();
        let mut command = gateway_command(binary);
        if seed {
            let mut seeder = Command::new(std::env::current_exe().unwrap());
            let (_, module) = module_path!().split_once("::").unwrap();
            seeder.args([
                "--ignored",
                "--exact",
                &format!("{module}::seed_gateway"),
                "--nocapture",
            ]);
            #[cfg(unix)]
            {
                command = seeder;
            }
            #[cfg(windows)]
            {
                gateway_fixture_environment(&mut seeder, root, address);
                let seeded = seeder.output().unwrap();
                assert!(
                    seeded.status.success()
                        && String::from_utf8_lossy(&seeded.stdout).contains("1 passed"),
                    "isolated gateway configuration seed failed"
                );
            }
        }
        gateway_fixture_environment(&mut command, root, address);
        #[cfg(unix)]
        if seed {
            command.env(SEED_BINARY, binary);
        }
        let child = command.stdout(output.try_clone().unwrap()).stderr(output).spawn().unwrap();
        let mut gateway = Self { child, base: String::new() };
        gateway.base = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let output = fs::read_to_string(log.path()).unwrap();
                assert!(gateway.child.try_wait().unwrap().is_none(), "gateway exited: {output}");
                if let Some(base) = output.lines().find_map(|line| {
                    line.strip_prefix("VibeWindow Gateway listening on ")
                        .filter(|s| s.starts_with("http://127.0.0.1:"))
                }) && client
                    .get(format!("{base}/v1/global/health"))
                    .header(PLATFORM_ID_HEADER, DEFAULT_PLATFORM_ID)
                    .header(COMPANY_ID_HEADER, DEFAULT_COMPANY_ID)
                    .send()
                    .await
                    .is_ok_and(|response| response.status().is_success())
                {
                    break base.to_owned();
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!("gateway did not start: {}", fs::read_to_string(log.path()).unwrap())
        });
        gateway
    }
}

struct Chat {
    client: reqwest::Client,
    directory: PathBuf,
}

impl Chat {
    fn auth(request: reqwest::RequestBuilder, account: Account) -> reqwest::RequestBuilder {
        let request = request
            .header(PLATFORM_ID_HEADER, DEFAULT_PLATFORM_ID)
            .header(COMPANY_ID_HEADER, DEFAULT_COMPANY_ID)
            .bearer_auth(account.pairing)
            .header("x-user-id", account.user);
        if account.login.is_empty() {
            request
        } else {
            request.header("x-vibewindow-shiju-credential", account.login)
        }
    }

    async fn send(
        &self,
        gateway: &Gateway,
        account: Account,
        request_id: Uuid,
        session: Option<&str>,
        target: Option<Target>,
        text: &str,
    ) -> reqwest::Response {
        let mut body = json!({"messages":[{"role":"user","content":text}]});
        if let Some(session) = session {
            body["session_id"] = json!(session);
        }
        if let Some(target) = target {
            body["agent"] = json!("acp-employee-acp");
            body["options"] =
                json!({"employee_target":{"employee_id":target.id,"kind":target.kind}});
        }
        Self::auth(self.client.post(format!("{}/v1/chat/stream", gateway.base)), account)
            .query(&[("directory", self.directory.to_str().unwrap())])
            .header("x-vw-stream-request-id", request_id.to_string())
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    async fn answer(
        &self,
        gateway: &Gateway,
        account: Account,
        session: Option<&str>,
        target: Option<Target>,
        text: &str,
        expected: &str,
    ) -> String {
        let response = self.send(gateway, account, Uuid::new_v4(), session, target, text).await;
        let (session, events) = events(response).await;
        assert!(events.iter().any(|e| e["type"] == "chat.done"), "{events:?}");
        assert!(!events.iter().any(|e| e["type"] == "chat.error"), "{events:?}");
        let answer: String = events
            .iter()
            .filter(|e| e["type"] == "chat.delta")
            .filter_map(|e| e["delta"].as_str())
            .collect();
        assert_eq!(answer, expected);
        session
    }
}

async fn events(response: reqwest::Response) -> (String, Vec<Value>) {
    let status = response.status();
    let session =
        response.headers().get("x-vw-session-id").map(|value| value.to_str().unwrap().to_owned());
    let body = response.text().await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    let events = body
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|data| serde_json::from_str(data.trim()).unwrap())
        .collect();
    (session.expect("chat returned a ShiJu session ID"), events)
}

#[allow(dead_code)] // The model-connection target uses the extended fixture on macOS and Linux.
pub async fn run(binary: &Path) -> usize {
    run_inner(binary, false).await
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(dead_code)] // The CLI integration target also includes this shared fixture.
pub async fn run_bound(binary: &Path) -> usize {
    run_inner(binary, true).await
}

async fn run_inner(binary: &Path, _check_external_model: bool) -> usize {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let root = tempfile::Builder::new().prefix("employee acp ").tempdir().unwrap();
    let root_path = root.path().canonicalize().unwrap();
    fs::write(root_path.join("models.json"), "{}").unwrap();
    let directory = root_path.join("workspace");
    fs::create_dir(&directory).unwrap();
    let product = Arc::new(Mutex::new(Product::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Router::new().fallback(employee_product).with_state(product.clone());
    let fixture = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let chat = Chat {
        client: reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(35))
            .build()
            .unwrap(),
        directory,
    };
    let gateway = Gateway::start(binary, &root_path, address, true, &chat.client).await;

    let no_login = Account { login: "", ..ALICE };
    let missing =
        chat.send(&gateway, no_login, Uuid::new_v4(), None, Some(PRIVATE), "missing login").await;
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert!(product.lock().unwrap().iam_checks.is_empty());

    let employee_request = Chat::auth(
        chat.client
            .post(format!("{}/v1/chat/stream", gateway.base))
            .query(&[("directory", chat.directory.to_str().unwrap())]),
        ALICE,
    );
    let proxied = employee_request
        .try_clone()
        .unwrap()
        .header("x-forwarded-for", "203.0.113.7")
        .json(&json!({
            "agent": "acp-employee-acp",
            "messages": [{"role": "user", "content": "proxied request"}],
            "options": {"employee_target": {"kind": "private", "employee_id": PRIVATE.id}}
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(proxied.status(), StatusCode::FORBIDDEN);
    assert!(product.lock().unwrap().iam_checks.is_empty());

    let forged = employee_request
        .json(&json!({
            "agent": "acp-employee-acp",
            "messages": [{"role": "user", "content": "forged target"}],
            "options": {
                "employee_target": {"kind": "private", "employee_id": PRIVATE.id, "user_id": BOB.user}
            }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(forged.status(), StatusCode::BAD_REQUEST);
    assert_eq!(forged.json::<Value>().await.unwrap(), json!({"error": "invalid employee_target"}));
    assert!(product.lock().unwrap().sends.is_empty());

    let response =
        chat.send(&gateway, ALICE, Uuid::new_v4(), None, Some(PRIVATE), "private-marker").await;
    let (private, first) = events(response).await;
    let response = chat.send(&gateway, ALICE, Uuid::new_v4(), Some(&private), None, "recall").await;
    let (continued, second) = events(response).await;
    assert_eq!(continued, private);
    for (events, prefix) in [(first, "answer"), (second, "marker")] {
        assert!(events.iter().any(|event| event["type"] == "chat.done"));
        assert!(!events.iter().any(|event| {
            matches!(event["type"].as_str(), Some("chat.error" | "chat.tool" | "chat.tool_calls"))
        }));
        let chunks: Vec<_> = events
            .iter()
            .filter(|event| event["type"] == "chat.delta")
            .map(|event| event["delta"].as_str().unwrap())
            .collect();
        assert_eq!(chunks, [prefix, " private-marker"]);
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if _check_external_model {
        external_model::assert_external_model_cleared(&chat, &gateway, &private).await;
    }
    // Only the private employee has a record so far. Retain its path to simulate
    // a process-keyed reference written by the previous implementation.
    let private_record = fs::read_dir(&root_path)
        .unwrap()
        .filter_map(|entry| fs::read_dir(entry.unwrap().path().join("acp/sessions")).ok())
        .flatten()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("local-") && name.ends_with(".json"))
        })
        .expect("private employee ACP record is on disk");
    let initial_record: Value =
        serde_json::from_slice(&fs::read(&private_record).unwrap()).unwrap();
    let original_acp_session = initial_record["acp_session_id"].as_str().unwrap();
    assert!(!original_acp_session.is_empty());

    let (alice, bob) = tokio::join!(
        chat.answer(&gateway, ALICE, None, Some(SHARED), "alice-marker", "answer alice-marker"),
        chat.answer(&gateway, BOB, None, Some(SHARED), "bob-marker", "answer bob-marker")
    );
    assert_ne!(alice, bob);
    for (account, session, expected) in
        [(ALICE, &alice, "marker alice-marker"), (BOB, &bob, "marker bob-marker")]
    {
        assert_eq!(
            chat.answer(&gateway, account, Some(session), None, "recall", expected).await,
            *session
        );
    }
    let bob_private = chat
        .answer(&gateway, BOB, None, Some(PRIVATE), "bob-private-first", "answer bob-private-first")
        .await;
    assert_ne!(private, bob_private);
    assert_eq!(
        chat.answer(
            &gateway,
            BOB,
            Some(&bob_private),
            None,
            "bob-private-second",
            "answer bob-private-second"
        )
        .await,
        bob_private
    );

    for target in
        [Target { id: "other-private-worker", ..PRIVATE }, Target { id: PRIVATE.id, ..SHARED }]
    {
        let wrong_target = chat
            .send(&gateway, ALICE, Uuid::new_v4(), Some(&private), Some(target), "wrong target")
            .await;
        assert_eq!(wrong_target.status(), StatusCode::BAD_REQUEST);
    }
    let cross_account = Chat::auth(
        chat.client
            .get(format!("{}/v1/session/{alice}", gateway.base))
            .query(&[("directory", chat.directory.to_str().unwrap())]),
        BOB,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(cross_account.status(), StatusCode::NOT_FOUND);

    let response =
        chat.send(&gateway, ALICE, Uuid::new_v4(), Some(&private), None, "lost-response").await;
    let (session, failed) = events(response).await;
    assert_eq!(session, private);
    assert!(failed.iter().any(|e| e["type"] == "chat.error"), "{failed:?}");
    assert!(!failed.iter().any(|e| e["type"] == "chat.delta"), "{failed:?}");

    drop(gateway);
    let mut record: Value = serde_json::from_slice(&fs::read(&private_record).unwrap()).unwrap();
    let stable_reference = record["agent_command"].as_str().unwrap().to_owned();
    assert!(stable_reference.starts_with("vw-employee-acp:v1:"));
    record["agent_command"] = json!(format!("vw-employee-acp:{}", "a".repeat(64)));
    fs::write(&private_record, serde_json::to_vec(&record).unwrap()).unwrap();

    let gateway = Gateway::start(binary, &root_path, address, false, &chat.client).await;
    let checks_before = product.lock().unwrap().iam_checks.len();
    let wrong_login = Account { login: BOB.login, ..ALICE };
    let denied =
        chat.send(&gateway, wrong_login, Uuid::new_v4(), Some(&private), None, "wrong login").await;
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(&product.lock().unwrap().iam_checks[checks_before..], &[BOB.user]);
    let cross_account = Chat::auth(
        chat.client
            .get(format!("{}/v1/session/{alice}", gateway.base))
            .query(&[("directory", chat.directory.to_str().unwrap())]),
        BOB,
    )
    .send()
    .await
    .unwrap();
    assert_eq!(cross_account.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        chat.answer(&gateway, ALICE, Some(&private), None, "lost-response", "answer lost-response")
            .await,
        private
    );
    let migrated: Value = serde_json::from_slice(&fs::read(&private_record).unwrap()).unwrap();
    assert_eq!(migrated["agent_command"], stable_reference);
    assert_eq!(migrated["acp_session_id"].as_str(), Some(original_acp_session));
    assert_eq!(
        chat.answer(&gateway, ALICE, Some(&alice), None, "recall", "marker alice-marker").await,
        alice
    );
    assert_eq!(
        chat.answer(&gateway, BOB, Some(&bob), None, "recall", "marker bob-marker").await,
        bob
    );
    assert_eq!(
        chat.answer(
            &gateway,
            BOB,
            Some(&bob_private),
            None,
            "bob-private-reopen",
            "answer bob-private-reopen"
        )
        .await,
        bob_private
    );

    let request_id = Uuid::new_v4();
    let held = chat.send(&gateway, ALICE, request_id, Some(&private), None, "hold").await;
    assert_eq!(held.status(), StatusCode::OK);
    tokio::time::timeout(Duration::from_secs(15), async {
        while !product.lock().unwrap().sends.iter().any(|(_, _, text)| text == "hold") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the employee process submitted the held turn");
    #[cfg(target_os = "linux")]
    let employee_process = gateway.held_employee_process(binary);
    let stopped = Chat::auth(
        chat.client.post(format!("{}/v1/chat/stream/{request_id}/stop", gateway.base)),
        ALICE,
    )
    .send()
    .await
    .unwrap()
    .error_for_status()
    .unwrap()
    .json::<Value>()
    .await
    .unwrap();
    assert_eq!(stopped, json!({"cancelled":true}));
    let (session, cancelled) = events(held).await;
    assert_eq!(session, private);
    assert!(
        cancelled.iter().any(|e| e["type"] == "chat.done" && e["finish_reason"] == "cancelled"),
        "{cancelled:?}"
    );
    assert!(!cancelled.iter().any(|e| e["type"] == "chat.delta"), "{cancelled:?}");
    #[cfg(target_os = "linux")]
    tokio::time::timeout(Duration::from_secs(5), async {
        while employee_process.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the gateway must reap its employee ACP process after cancellation");
    assert_eq!(
        chat.answer(&gateway, ALICE, Some(&private), None, "after-stop", "answer after-stop").await,
        private
    );
    let resumed: Value = serde_json::from_slice(&fs::read(&private_record).unwrap()).unwrap();
    assert_eq!(resumed["acp_session_id"].as_str(), Some(original_acp_session));

    product.lock().unwrap().revoked = true;
    drop(gateway);
    let gateway = Gateway::start(binary, &root_path, address, false, &chat.client).await;
    let denied =
        chat.send(&gateway, ALICE, Uuid::new_v4(), Some(&alice), None, "after-revoke").await;
    let (_, denied) = events(denied).await;
    assert!(denied.iter().any(|e| e["type"] == "chat.error"), "{denied:?}");
    assert!(!denied.iter().any(|e| e["type"] == "chat.delta"), "{denied:?}");
    assert_eq!(
        chat.answer(&gateway, BOB, Some(&bob), None, "recall", "marker bob-marker").await,
        bob
    );

    let product = product.lock().unwrap();
    assert!(product.unexpected.is_empty(), "{:?}", product.unexpected);
    assert_eq!(product.conversations.len(), 4);
    assert_eq!(product.stream_reads.len(), 2);
    assert!(product.stream_reads.values().all(|&reads| reads == 2));
    assert!(product.revoked_requests > 0, "reopen must recheck product authorization");
    let lost: Vec<_> =
        product.sends.iter().filter(|(_, _, text)| text == "lost-response").collect();
    assert_eq!(lost.len(), 2);
    assert_eq!(lost[0], lost[1], "retry must reuse the conversation and submission key");
    let private_turns = &product.conversations[&lost[0].0].turns;
    assert_eq!(private_turns.iter().filter(|t| t.text == "lost-response").count(), 1);
    assert!(private_turns.iter().any(|t| t.text == "hold" && t.status == "CANCELLED"));
    assert!(!product.sends.iter().any(|(_, _, text)| {
        ["missing login", "wrong login", "wrong target", "after-revoke"].contains(&text.as_str())
    }));
    for (&id, c) in &product.conversations {
        assert!(product.histories.contains(&(id, c.owner.user)));
    }
    fixture.abort();
    product.sends.len()
}
