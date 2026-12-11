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
if [ "$1 $2" = 'install --global' ]; then
    set -eu
    [ "$4" = '--registry=https://registry.npmjs.org' ]
    [ "$5" = '--engine-strict' ]
    package=${{3%@*}}
    version=${{3##*@}}
    [ "$package" = '@google/gemini-cli' ]
    dir="$npm_config_prefix/lib/node_modules/$package"
    mkdir -p "$dir" "$npm_config_prefix/bin"
    printf '{{"name":"%s","version":"%s","bin":{{"gemini":"cli"}}}}\n' "$package" "$version" > "$dir/package.json"
    printf '#!/bin/sh\nprintf "%%s\\n" "%s"\n' "$version" > "$dir/cli"
    chmod 700 "$dir/cli"
    ln -s "../lib/node_modules/$package/cli" "$npm_config_prefix/bin/gemini"
    exit 0
fi
printf '%s\n' "$PWD" "$HOME" "$npm_config_prefix" "$npm_config_engine_strict" >> '{root}/environment'
if [ -f '{root}/delay' ]; then touch '{root}/started'; sleep 20; touch '{root}/escaped'; fi
if [ -f '{root}/fail' ]; then echo secret-fixture-payload >&2; exit 7; fi
if [ "$1" = uninstall ]; then rm -f '{prefix}/bin/codex'; exit 0; fi
mkdir -p '{prefix}/lib/node_modules/@openai/codex'
printf '{{"name":"@openai/codex"}}' > '{prefix}/lib/node_modules/@openai/codex/package.json'
printf '#!/bin/sh\necho codex 1.2.3\n' > '{prefix}/lib/node_modules/@openai/codex/cli'
chmod 700 '{prefix}/lib/node_modules/@openai/codex/cli'
ln -sf '{prefix}/lib/node_modules/@openai/codex/cli' '{prefix}/bin/codex'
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
            .merge(super::read::router_with_policy(Some(policy.clone())))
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
    assert_eq!(
        f.call("GET", "installations?appId=aionrs", "a", Value::Null).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let (status, opencode) = f.call("GET", "native-cli/opencode", "a", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{opencode}");
    assert_eq!(opencode["entry"]["id"], "opencode");
    assert_eq!(opencode["versionMode"], "selectable");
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
    std::fs::remove_file(&npm_probe).unwrap();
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
    let release_paths = ["native-cli/opencode/releases", "opencode-cli/releases"];
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let release_paths = release_paths.into_iter().chain(["native-cli/gemini/releases"]);
    for path in release_paths {
        assert_eq!(f.call("GET", path, "a", Value::Null).await.0, StatusCode::BAD_GATEWAY);
        assert!(observed.try_recv().unwrap().starts_with("CONNECT registry.npmjs.org:443 "));
    }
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
    assert_eq!(body["versionMode"], "selectable");
    assert_eq!(body["canInstall"], true);
    let request = json!({"appId":"gemini","action":"install","target":{
        "kind":"native_cli_version","version":"1.2.3"
    }});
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
    assert_eq!(body["installations"][0]["id"], *managed);
    assert_eq!(body["installations"][0]["version"], "1.2.3");
    assert_eq!(body["canUpdate"], true);
    let argv = std::fs::read_to_string(f.root.path().join("argv")).unwrap();
    assert_eq!(argv.lines().filter(|arg| *arg == "@google/gemini-cli@1.2.3").count(), 1);
    let wrong_app = json!({"appId":"opencode","action":"update","target":{
        "kind":"native_cli_version","version":"2.1.0","installationId":managed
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
    let (code, list) = f.call("GET", "installations?appId=codex", "a", Value::Null).await;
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
    assert!(environment.contains(&f.root.path().join("prefix").display().to_string()));
    assert!(environment.contains("true"));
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
        f.call("GET", "installations?appId=codex", "a", Value::Null).await.0,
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
