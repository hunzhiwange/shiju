use axum::{
    body::Body,
    http::{Request, StatusCode},
    middleware,
};
use tower::ServiceExt;
#[tokio::test]
async fn cc_apps_lifecycle_api_scope_missing_identity_rejected() {
    let f = Fixture::new();
    let (status, _) = f
        .call_as(
            "POST",
            "actions/preview",
            "a",
            "host",
            None,
            json!({"appId":"codex","action":"install","target":environment()}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

use axum::{Router, body::to_bytes};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const TOKEN: &str = "lifecycle-fixture-token-with-explicit-write-grants";
fn script(path: &Path, value: &str) {
    std::fs::write(path, value).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
}
struct Fixture {
    root: tempfile::TempDir,
    app: Router,
    policy: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let prefix = root.path().join("prefix");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        script(&prefix.join("bin/node"), "#!/bin/sh\necho v24.0.0\n");
        script(
            &prefix.join("bin/npm"),
            &format!(
                r#"#!/bin/sh
if [ "$1" = '--version' ]; then
    printf '%s\n' "$@" >> '{root}/npm-probe-argv'
    printf '11.19.1\n'
    exit 0
fi
printf '%s\n' "$@" >> '{root}/argv'
printf '%s\n' "$PWD" "$HOME" "${{npm_config_prefix:-UNSET}}" >> '{root}/environment'
if [ -f '{root}/delay' ]; then touch '{root}/started'; sleep 20; touch '{root}/escaped'; fi
if [ -f '{root}/fail' ]; then echo secret-fixture-payload >&2; exit 7; fi
if [ "$1" = 'uninstall' ]; then
    case "${{3:-}}" in
        '@google/gemini-cli') rm -f '{prefix}/bin/gemini' ;;
        *) rm -f '{prefix}/bin/codex' ;;
    esac
    exit 0
fi
if [ "$1 $2" = 'i -g' ] || [ "$1 $2" = 'install --global' ]; then
    set -eu
    package=${{3%@*}}
    case "$package" in
        '@google/gemini-cli') exe='gemini' ;;
        '@openai/codex') exe='codex' ;;
        *) exit 4 ;;
    esac
    dir='{prefix}/lib/node_modules/'"$package"
    mkdir -p "$dir" '{prefix}/bin'
    printf '{{"name":"%s","version":"1.2.3","bin":{{"%s":"cli"}}}}\n' "$package" "$exe" > "$dir/package.json"
    printf '#!/bin/sh\nprintf "%s 1.2.3\\n"\n' "$exe" > "$dir/cli"
    chmod 700 "$dir/cli"
    ln -sf "$dir/cli" '{prefix}/bin/'"$exe"
    exit 0
fi
exit 5
"#,
                root = root.path().display(),
                prefix = prefix.display()
            ),
        );
        let policy = root.path().join("policy.json");
        let p = json!({"principals":[{"id":"writer","token_sha256":hex::encode(Sha256::digest(TOKEN)),"grants":[
        {"platform_id":"p","company_id":"a","host_id":"host","actions":["install","update","uninstall"]},
        {"platform_id":"p","company_id":"b","host_id":"host","actions":["install","update","uninstall"]}]}],
        "hosts":[{"id":"host","online":true,"binding":"local","home":root.path(),"search_paths":[prefix.join("bin")],"applications":root.path().join("Applications"),"lifecycle":{"prefix":prefix,"npm":prefix.join("bin/npm")}}]});
        std::fs::write(&policy, serde_json::to_vec(&p).unwrap()).unwrap();
        std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
        let app = super::lifecycle::router_with_policy(Some(policy.clone()))
            .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));
        Self { root, app, policy }
    }
    async fn call(
        &self,
        method: &str,
        path: &str,
        company: &str,
        value: Value,
    ) -> (StatusCode, Value) {
        self.call_as(method, path, company, "host", Some(TOKEN), value).await
    }
    async fn call_as(
        &self,
        method: &str,
        path: &str,
        company: &str,
        host: &str,
        token: Option<&str>,
        value: Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(format!(
                "/agent-apps/{path}{}targetHostId={host}",
                if path.contains('?') { "&" } else { "?" }
            ))
            .header("x-platform-id", "p")
            .header("x-company-id", company)
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("x-agent-apps-token", token);
        }
        let response = self
            .app
            .clone()
            .oneshot(request.body(Body::from(value.to_string())).unwrap())
            .await
            .unwrap();
        let code = response.status();
        let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret-fixture-payload"));
        (code, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
    async fn preview(&self, action: &str, target: Value) -> Value {
        let (code, body) = self
            .call(
                "POST",
                "actions/preview",
                "a",
                json!({"appId":"codex","action":action,"target":target}),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
        body
    }
    async fn submit(&self, preview: &Value) -> String {
        let (code, body) = self
            .call(
                "POST",
                "actions",
                "a",
                json!({"previewId":preview["previewId"],"confirmed":true}),
            )
            .await;
        assert_eq!(code, StatusCode::ACCEPTED, "{body}");
        body["operationId"].as_str().unwrap().into()
    }
    async fn wait(&self, id: &str) -> Value {
        for _ in 0..100 {
            let (code, body) =
                self.call("GET", &format!("operations/{id}/events"), "a", Value::Null).await;
            assert_eq!(code, StatusCode::OK);
            if body["phase"] == "terminal" {
                return body;
            }
        }
        panic!("operation did not terminate")
    }
}

#[tokio::test]
async fn cc_apps_lifecycle_api_scope_native_cli_read_grants_and_projection() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mut f = Fixture::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy =
        reqwest::Proxy::https(format!("http://{}", listener.local_addr().unwrap())).unwrap();
    f.app = f.app.layer(axum::Extension(proxy));
    let (requests, mut observed) = tokio::sync::mpsc::unbounded_channel();
    let upstream = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let mut stream = BufReader::new(stream);
            let mut request = String::new();
            stream.read_line(&mut request).await.unwrap();
            requests.send(request).unwrap();
            loop {
                let mut header = String::new();
                if stream.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
                    break;
                }
            }
            stream
                .get_mut()
                .write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
        }
    });
    let (status, projected) = f.call("GET", "native-cli/aionrs", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{projected}");
    assert_eq!(projected["entry"]["id"], "aionrs");
    let (status, opencode) = f.call("GET", "native-cli/opencode", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{opencode}");
    assert_eq!(opencode["entry"]["id"], "opencode");
    assert_eq!(opencode["versionMode"], "in_place");
    assert_eq!(opencode["canInstall"], true);
    for id in ["unknown", "claude-desktop", "grok"] {
        for suffix in ["", "/releases"] {
            assert_eq!(
                f.call("GET", &format!("native-cli/{id}{suffix}"), "a", Value::Null).await.0,
                StatusCode::NOT_FOUND
            );
        }
    }

    let root = f.root.path();
    let probe = root.join("probe-argv");
    let npm_probe = root.join("npm-probe-argv");
    let _ = std::fs::remove_file(&npm_probe);
    let outside = root.join("external");
    std::fs::create_dir(&outside).unwrap();
    let mut policy: Value = serde_json::from_slice(&std::fs::read(&f.policy).unwrap()).unwrap();
    policy["hosts"][0]["search_paths"].as_array_mut().unwrap().push(json!(outside));
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    script(
        &outside.join("opencode"),
        &format!("#!/bin/sh\nprintf '%s\\n' \"$@\" >> '{}'\nprintf '2.0.0\\n'\n", probe.display(),),
    );
    for (company, host, token, expected) in [
        ("a", "host", None, StatusCode::UNAUTHORIZED),
        ("other", "host", Some(TOKEN), StatusCode::FORBIDDEN),
        ("a", "other", Some(TOKEN), StatusCode::FORBIDDEN),
    ] {
        for path in [
            "native-cli/opencode",
            "opencode-cli",
            "native-cli/opencode/releases",
            "opencode-cli/releases",
        ] {
            assert_eq!(f.call_as("GET", path, company, host, token, Value::Null).await.0, expected);
        }
        let body = json!({"appId":"opencode","action":"install","target":{
            "kind":"native_cli_version","version":"2.1.0"
        }});
        assert_eq!(
            f.call_as("POST", "actions/preview", company, host, token, body).await.0,
            expected
        );
    }
    assert!(!probe.exists());
    assert!(!npm_probe.exists());
    assert!(!root.join("argv").exists());
    assert!(matches!(observed.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Empty)));

    policy["principals"][0]["grants"][0]["actions"] = json!([]);
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    let (status, opencode) = f.call("GET", "native-cli/opencode", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{opencode}");
    assert_eq!(opencode["installations"][0]["version"], "2.0.0");
    assert_eq!(opencode["canInstall"], false);
    assert_eq!(opencode["canUpdate"], false);
    assert!(opencode["managedInstallation"].is_null());
    let (status, legacy) = f.call("GET", "opencode-cli", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{legacy}");
    assert_eq!(
        legacy,
        json!({
            "installations":opencode["installations"], "canInstall":false, "managedInstallation":null
        })
    );
    let body = json!({"appId":"opencode","action":"update","target":{
        "kind":"native_cli_version","version":"2.1.0", "installationId":opencode["installations"][0]["id"]
    }});
    assert_eq!(f.call("POST", "actions/preview", "a", body.clone()).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        f.call("POST", "actions/preview", "b", body).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert!(!root.join("argv").exists());
    for path in ["native-cli/opencode/releases", "opencode-cli/releases", "native-cli/gemini/releases"] {
        assert_eq!(
            f.call("GET", path, "a", Value::Null).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert!(matches!(observed.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Empty)));
    assert_eq!(
        f.call("GET", "native-cli/shiju/releases", "a", Value::Null).await.0,
        StatusCode::BAD_GATEWAY
    );
    assert!(observed.try_recv().unwrap().starts_with("CONNECT api.github.com:443 "));
    upstream.abort();
    let _ = upstream.await;
}

#[tokio::test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
async fn cc_apps_lifecycle_api_scope_native_cli_non_opencode_fixed_version() {
    let _guard = WRITES.lock().await;
    let f = Fixture::new();
    let (status, body) = f.call("GET", "native-cli/gemini", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["versionMode"], "in_place");
    assert_eq!(body["canInstall"], true);
    let fixed_request = json!({"appId":"gemini","action":"install","target":{
        "kind":"native_cli_version","version":"1.2.3"
    }});
    assert_eq!(
        f.call("POST", "actions/preview", "a", fixed_request).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let request = json!({"appId":"gemini","action":"install","target":environment()});
    let (status, preview) = f.call("POST", "actions/preview", "a", request).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["request"]["appId"], "gemini");
    assert!(!f.root.path().join("argv").exists());

    let mut policy: Value = serde_json::from_slice(&std::fs::read(&f.policy).unwrap()).unwrap();
    let mut other_host = policy["hosts"][0].clone();
    other_host["id"] = json!("other");
    policy["hosts"].as_array_mut().unwrap().push(other_host);
    let mut grant = policy["principals"][0]["grants"][0].clone();
    grant["host_id"] = json!("other");
    policy["principals"][0]["grants"].as_array_mut().unwrap().push(grant);
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    let commit = json!({"previewId":preview["previewId"],"confirmed":true});
    assert_eq!(f.call("POST", "actions", "b", commit.clone()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        f.call_as("POST", "actions", "a", "other", Some(TOKEN), commit).await.0,
        StatusCode::NOT_FOUND
    );
    let id = f.submit(&preview).await;
    assert_eq!(f.wait(&id).await["status"], "completed");
    let (status, body) = f.call("GET", "native-cli/gemini", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let managed = &body["managedInstallation"];
    assert!(managed.is_string());
    assert_eq!(body["registeredInstallation"], *managed);
    assert_eq!(body["installations"][0]["id"], *managed);
    assert_eq!(body["installations"][0]["version"], "1.2.3");
    assert_eq!(body["canUpdate"], true);
    let argv = std::fs::read_to_string(f.root.path().join("argv")).unwrap();
    assert_eq!(argv.lines().filter(|arg| *arg == "@google/gemini-cli@latest").count(), 1);
    let wrong_app = json!({"appId":"opencode","action":"update","target":{
        "kind":"installation","installationId":managed
    }});
    assert_eq!(
        f.call("POST", "actions/preview", "a", wrong_app).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    policy["principals"][0]["grants"][0]["actions"] = json!(["install"]);
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    let (status, body) = f.call("GET", "native-cli/gemini", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["canUpdate"], false);
    assert_eq!(
        f.call("GET", &format!("operations/{id}"), "a", Value::Null).await.0,
        StatusCode::OK
    );
}
fn environment() -> Value {
    json!({"kind":"environment","environment":{"kind":if cfg!(target_os="macos") {"macos"} else {"linux"}}})
}
#[tokio::test]
async fn cc_apps_lifecycle_api_scope_install_update_uninstall_and_tenant_isolation() {
    let _guard = WRITES.lock().await;
    let f = Fixture::new();
    let p = f.preview("install", environment()).await;
    assert!(!f.root.path().join("argv").exists());
    assert_eq!(
        f.call("POST", "actions", "b", json!({"previewId":p["previewId"],"confirmed":true}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.call("POST", "actions", "a", json!({"previewId":p["previewId"],"confirmed":false}))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let id = f.submit(&p).await;
    for method in ["GET", "DELETE"] {
        assert_eq!(
            f.call(method, &format!("operations/{id}"), "b", Value::Null).await.0,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        f.call("GET", &format!("operations/{id}/events"), "b", Value::Null).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(f.wait(&id).await["status"], "completed");
    assert_eq!(
        f.call("POST", "actions", "a", json!({"previewId":p["previewId"],"confirmed":true}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let (code, list) = f.call("GET", "native-cli/codex", "a", Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    let inst = list["installations"][0]["id"].clone();
    assert!(inst.is_string());
    let target = json!({"kind":"installation","installationId":inst});
    let p = f.preview("update", target.clone()).await;
    let id = f.submit(&p).await;
    assert_eq!(f.wait(&id).await["status"], "completed");
    let p = f.preview("uninstall", target).await;
    let id = f.submit(&p).await;
    assert_eq!(f.wait(&id).await["status"], "completed");
    assert!(!f.root.path().join("prefix/bin/codex").exists());
    let argv = std::fs::read_to_string(f.root.path().join("argv")).unwrap();
    assert!(argv.contains("@openai/codex@latest"));
    assert!(argv.contains("uninstall"));
    let environment = std::fs::read_to_string(f.root.path().join("environment")).unwrap();
    assert!(environment.contains(&f.root.path().display().to_string()));
    assert!(environment.contains("UNSET"));
}
#[tokio::test]
async fn cc_apps_lifecycle_api_scope_failure_cancel_and_revocation() {
    let _guard = WRITES.lock().await;
    let f = Fixture::new();
    std::fs::write(f.root.path().join("fail"), "").unwrap();
    let p = f.preview("install", environment()).await;
    let id = f.submit(&p).await;
    assert_eq!(f.wait(&id).await["status"], "failed");
    std::fs::remove_file(f.root.path().join("fail")).unwrap();
    std::fs::write(f.root.path().join("delay"), "").unwrap();
    let p = f.preview("install", environment()).await;
    let id = f.submit(&p).await;
    for _ in 0..200 {
        if f.root.path().join("started").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(f.root.path().join("started").exists());
    let (code, body) = f.call("DELETE", &format!("operations/{id}"), "a", Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["status"], "cancelled");
    assert!(!f.root.path().join("escaped").exists());
    let mut policy: Value = serde_json::from_slice(&std::fs::read(&f.policy).unwrap()).unwrap();
    policy["principals"][0]["grants"][0]["actions"] = json!([]);
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    assert_eq!(
        f.call(
            "POST",
            "actions/preview",
            "a",
            json!({"appId":"codex","action":"install","target":environment()})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.call("DELETE", &format!("operations/{id}"), "a", Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
}
#[tokio::test]
async fn cc_apps_lifecycle_api_scope_rejects_unsupported_and_changed_plan() {
    let _guard = WRITES.lock().await;
    let f = Fixture::new();
    for body in [
        json!({"appId":"claude-desktop","action":"install","target":environment()}),
        json!({"appId":"codex","action":"update","target":environment()}),
        json!({"appId":"codex","action":"install","target":{"kind":"environment","environment":{"kind":"windows"}}}),
    ] {
        assert_eq!(
            f.call("POST", "actions/preview", "a", body).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        f.call(
            "POST",
            "actions/preview",
            "a",
            json!({"appId":"codex","action":"execute","target":environment()})
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let p = f.preview("install", environment()).await;
    script(&f.root.path().join("prefix/bin/codex"), "#!/bin/sh\necho codex 9.0.0\n");
    let id = f.submit(&p).await;
    assert_eq!(f.wait(&id).await["status"], "failed");
    assert!(!f.root.path().join("argv").exists());
}

#[tokio::test]
async fn cc_apps_lifecycle_api_scope_read_grants_do_not_grant_writes_or_accept_paths() {
    let f = Fixture::new();
    let mut policy: Value = serde_json::from_slice(&std::fs::read(&f.policy).unwrap()).unwrap();
    policy["principals"][0]["grants"][0].as_object_mut().unwrap().remove("actions");
    std::fs::write(&f.policy, serde_json::to_vec(&policy).unwrap()).unwrap();
    assert_eq!(
        f.call("GET", "native-cli/codex", "a", Value::Null).await.0,
        StatusCode::OK
    );
    for action in ["install", "update", "uninstall"] {
        assert_eq!(
            f.call(
                "POST",
                "actions/preview",
                "a",
                json!({"appId":"codex","action":action,"target":environment()})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    for field in ["command", "args", "env", "path", "targetHostId"] {
        let mut body = json!({"appId":"codex","action":"install","target":environment()});
        body[field] = json!("untrusted");
        assert_eq!(
            f.call("POST", "actions/preview", "a", body).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert!(!f.root.path().join("argv").exists());
}

#[tokio::test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
async fn cc_apps_lifecycle_api_scope_native_cli_all_acp_products() {
    use vw_agent_apps::apps::{acp_projection::catalog_with_acp, catalog::app_id_key};
    use vw_api_app_identity::AppRuntimeKind;
    use vw_api_app_operations::NativeCliStatus;

    let fixture = Fixture::new();
    let mut seen = std::collections::HashSet::new();
    for entry in catalog_with_acp().into_iter().map(|app| app.metadata) {
        if !entry.runtime_kinds.contains(&AppRuntimeKind::AcpAdapter) {
            continue;
        }
        assert!(seen.insert(entry.id));
        let path = format!("native-cli/{}", app_id_key(entry.id));
        let (code, body) = fixture.call("GET", &path, "a", Value::Null).await;
        assert_eq!(code, StatusCode::OK, "{path}");
        let status: NativeCliStatus = serde_json::from_value(body).unwrap();
        assert_eq!(status.entry.id, entry.id);
        assert!(status.installations.iter().all(|inst| {
            inst.app_id == entry.id && inst.target_host_id == "host"
        }));
        assert!(status.workbench_installation.is_none());
    }
    assert_eq!(seen.len(), 43);
    assert!(!fixture.root.path().join("argv").exists());
}

#[tokio::test]
async fn native_cli_registration_endpoint_persists_and_rejects_invalid_paths() {
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let default_bin = root.path().join("default-bin");
    let custom_dir = root.path().join("custom-tools");
    let broken_dir = root.path().join("broken-tools");
    let acp_dir = root.path().join("acp-runtime");
    for dir in [&default_bin, &custom_dir, &broken_dir, &acp_dir] {
        std::fs::create_dir_all(dir).unwrap();
    }
    script(&default_bin.join("codex"), "#!/bin/sh\nprintf 'codex 0.150.0\\n'\n");
    script(&custom_dir.join("codex"), "#!/bin/sh\nprintf 'codex 0.160.0\\n'\n");
    script(&custom_dir.join("mcode"), "#!/bin/sh\nprintf 'mcode 1.4.0\\n'\n");
    script(&custom_dir.join("other"), "#!/bin/sh\nprintf 'other 1.0.0\\n'\n");
    script(&broken_dir.join("codex"), "#!/bin/sh\nexit 1\n");
    script(&acp_dir.join("codex"), "#!/bin/sh\nprintf 'codex 9.9.9\\n'\n");

    let host_id = local_app_auth::HOST_ID;
    let policy = root.path().join("policy.json");
    let write_grants = |actions: Value| {
        let doc = json!({
            "principals": [{
                "id": "writer",
                "token_sha256": hex::encode(Sha256::digest(TOKEN)),
                "grants": [{
                    "platform_id": "p",
                    "company_id": "a",
                    "host_id": host_id,
                    "actions": actions,
                }]
            }],
            "hosts": [{
                "id": host_id,
                "online": true,
                "binding": "local",
                "home": root.path(),
                "search_paths": [default_bin],
                "applications": root.path().join("Applications"),
            }]
        });
        std::fs::write(&policy, serde_json::to_vec(&doc).unwrap()).unwrap();
        std::fs::set_permissions(&policy, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    write_grants(json!([]));
    let app = super::lifecycle::router_with_policy(Some(policy.clone()))
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware));

    let send = |method: &str, path: &str, token: Option<&str>, body: Value| {
        let app = app.clone();
        let method = method.to_owned();
        let uri = format!("/agent-apps/{path}?targetHostId={host_id}");
        let token = token.map(str::to_owned);
        async move {
            let mut req = Request::builder()
                .method(method.as_str())
                .uri(uri)
                .header("x-platform-id", "p")
                .header("x-company-id", "a")
                .header("content-type", "application/json");
            if let Some(token) = token.as_deref() {
                req = req.header("x-agent-apps-token", token);
            }
            let resp = app.oneshot(req.body(Body::from(body.to_string())).unwrap()).await.unwrap();
            let code = resp.status();
            let bytes = to_bytes(resp.into_body(), 65536).await.unwrap();
            (code, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };

    // Unauthorized and insufficient lifecycle write permissions are rejected.
    assert_eq!(
        send("PUT", "native-cli/codex/registration", None, json!({"path": custom_dir})).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send("PUT", "native-cli/codex/registration", Some(TOKEN), json!({"path": custom_dir}))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    write_grants(json!(["uninstall"]));
    assert_eq!(
        send("PUT", "native-cli/codex/registration", Some(TOKEN), json!({"path": custom_dir}))
            .await
            .0,
        StatusCode::FORBIDDEN
    );

    // Granting Update (or Install) authorizes registration.
    write_grants(json!(["update"]));
    for invalid in [
        json!({"path": "relative/codex"}),
        json!({"path": root.path().join("missing/codex")}),
        json!({"path": custom_dir.join("other")}),
        json!({"path": acp_dir.join("codex")}),
        json!({"path": broken_dir.join("codex")}),
        json!({"path": custom_dir, "extra": true}),
    ] {
        assert_eq!(
            send("PUT", "native-cli/codex/registration", Some(TOKEN), invalid.clone()).await.0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "expected 422 for {invalid}"
        );
    }
    assert_eq!(
        send("PUT", "native-cli/shiju/registration", Some(TOKEN), json!({"path": null})).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send("PUT", "native-cli/claude-desktop/registration", Some(TOKEN), json!({"path": null}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    // Register custom directory outside search_paths for codex and verify persistence + workbenchInstallation.
    let expected_codex = custom_dir.join("codex").to_string_lossy().into_owned();
    let (code, registered) =
        send("PUT", "native-cli/codex/registration", Some(TOKEN), json!({"path": custom_dir}))
            .await;
    assert_eq!(code, StatusCode::OK, "{registered}");
    assert_eq!(registered["registeredPath"], expected_codex);
    let custom_id = registered["registeredInstallation"].as_str().unwrap().to_owned();
    assert_eq!(registered["installations"][0]["id"], custom_id);
    assert_eq!(registered["installations"][0]["version"], "0.160.0");
    assert_eq!(registered["installations"][0]["isPathDefault"], false);
    assert_eq!(registered["installations"][1]["isPathDefault"], true);
    #[cfg(target_os = "macos")]
    assert_eq!(registered["workbenchInstallation"], custom_id);
    assert!(policy.with_file_name("native-cli-registry.json").is_file());

    // Native-only catalog CLI (mcode) also supports status & registration among all 45 CLIs.
    let (mcode_status, mcode_body) = send(
        "PUT",
        "native-cli/mcode/registration",
        Some(TOKEN),
        json!({"path": custom_dir.join("mcode")}),
    )
    .await;
    assert_eq!(mcode_status, StatusCode::OK, "{mcode_body}");
    assert_eq!(mcode_body["installations"][0]["version"], "1.4.0");

    // Subsequent GET reflects persisted registration.
    let (code, fetched) = send("GET", "native-cli/codex", Some(TOKEN), Value::Null).await;
    assert_eq!(code, StatusCode::OK, "{fetched}");
    assert_eq!(fetched["registeredPath"], expected_codex);
    #[cfg(target_os = "macos")]
    assert_eq!(fetched["workbenchInstallation"], custom_id);

    // Clearing registration (path: null) reverts to auto-discovered PATH default installation.
    let (code, reset) =
        send("PUT", "native-cli/codex/registration", Some(TOKEN), json!({"path": null})).await;
    assert_eq!(code, StatusCode::OK, "{reset}");
    let default_codex = default_bin.join("codex").to_string_lossy().into_owned();
    assert_eq!(reset["registeredPath"], default_codex);
    let default_id = reset["registeredInstallation"].as_str().unwrap();
    assert_eq!(reset["installations"][0]["id"], default_id);
    assert_eq!(reset["installations"][0]["isPathDefault"], true);
    #[cfg(target_os = "macos")]
    assert_eq!(reset["workbenchInstallation"], default_id);

    // Host paths exclude private apps/bin injection and isolate native-cli-registry.json per policy.
    let tenant = vw_api_transport::id::TenantScope::new("p", "a").unwrap();
    let local_host =
        super::access::authorize(None, &axum::http::HeaderMap::new(), &tenant, host_id).unwrap();
    assert!(
        local_host.search_paths.iter().all(|p| !p.ends_with("apps/bin")),
        "apps/bin must not be injected into Host::search_paths: {:?}",
        local_host.search_paths
    );
    assert!(
        local_host.native_cli_shell_paths().iter().all(|p| !p.ends_with("apps/bin")),
        "apps/bin must not be injected into Host::native_cli_shell_paths"
    );
    assert!(
        local_host
            .native_cli_search_paths(vw_api_app_identity::AppId::Codex)
            .iter()
            .all(|p| !p.ends_with("apps/bin")),
        "apps/bin must not be injected into Host::native_cli_search_paths"
    );
    assert_eq!(
        local_host.native_cli_registry_path(Some(&policy)),
        policy.with_file_name("native-cli-registry.json")
    );
    assert_eq!(
        local_host.native_cli_registry_path(None),
        agent_paths::paths().config.join("native-cli-registry.json")
    );
}
