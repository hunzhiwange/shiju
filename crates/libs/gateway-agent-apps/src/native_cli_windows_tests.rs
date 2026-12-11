use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
    middleware,
};
use serde_json::{Value, json};
use tower::ServiceExt;

fn routes(policy: Option<PathBuf>) -> Router {
    router_with_policy(policy)
        .layer(middleware::from_fn(gateway_types::tenant_scope::tenant_scope_middleware))
}

async fn call(
    router: &Router,
    path: &str,
    host: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(if body.is_null() { "GET" } else { "POST" })
        .uri(format!("/agent-apps/{path}?targetHostId={host}"))
        .header("x-platform-id", "p")
        .header("x-company-id", "a")
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("x-agent-apps-token", token);
    }
    let response =
        router.clone().oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn native_cli_windows_gateway_rejects_unbound_host_before_discovery() {
    let router = routes(Some(std::env::temp_dir().join("missing-windows-lifecycle-policy")));
    assert_eq!(
        call(&router, "native-cli/codex", "host", None, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&routes(None), "native-cli/codex", "other", None, Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    for extra in ["&path=foo", "&registry=other", "&wsl=Ubuntu", "&home=other"] {
        assert_eq!(
            call(&router, "native-cli/codex", &format!("host{extra}"), None, Value::Null).await.0,
            StatusCode::BAD_REQUEST
        );
    }
}

#[cfg(windows)]
#[tokio::test]
async fn native_cli_windows_gateway_confirm_reauthorize_and_wait_for_real_process() {
    use config_runtime_paths::windows_private_dir::{PrivateTempDir, create_or_verify};
    use sha2::{Digest, Sha256};
    use std::fs;
    use vw_agent_apps::apps::discovery::windows;

    let temp = PrivateTempDir::new_in(&std::env::temp_dir(), "shiju-route-").unwrap();
    let root = temp.path();
    let prefix = root.join("prefix");
    create_or_verify(&prefix).unwrap();
    let node = windows::find_executable("node", &windows::host_directories(), Some(".EXE"))
        .expect("Windows Node required");
    fs::copy(node, root.join("node.exe")).unwrap();
    let npm = root.join("npm.cmd");
    fs::write(&npm, "exit /b 99").unwrap();
    fs::create_dir_all(root.join("node_modules/npm/bin")).unwrap();
    fs::write(root.join("node_modules/npm/bin/npm-cli.js"),r#"
const fs=require('fs'), path=require('path'), p=process.env.npm_config_prefix;
if(process.argv[4]!=='@google/gemini-cli@0.73.0'||!process.argv.includes('--ignore-scripts=true')) process.exit(4);
const dir=path.join(p,'node_modules/@google/gemini-cli');
fs.mkdirSync(dir,{recursive:true});
fs.writeFileSync(path.join(dir,'package.json'),JSON.stringify({name:'@google/gemini-cli',version:'0.73.0',bin:{gemini:'cli.js'}}));
fs.writeFileSync(path.join(dir,'cli.js'),"console.log('0.73.0')");
fs.writeFileSync(path.join(p,'gemini.cmd'),'@node "%dp0%\\node_modules\\@google\\gemini-cli\\cli.js" %*');
"#).unwrap();
    let token = "native-cli-windows-fixture-authorized-token";
    let policy = root.join("policy.json");
    let grant = |actions: Vec<&str>| {
        fs::write(&policy,json!({"principals":[{"id":"test","token_sha256":hex::encode(Sha256::digest(token)),"grants":[
            {"platform_id":"p","company_id":"a","host_id":"host","actions":actions}]}],
            "hosts":[{"id":"host","online":true,"binding":"local","home":root,"applications":root,"search_paths":[root],
            "lifecycle":{"prefix":prefix,"npm":npm}}]}).to_string()).unwrap();
    };
    grant(vec!["install", "update"]);
    let router = routes(Some(policy.clone()));
    let request = |path: &'static str, body| call(&router, path, "host", Some(token), body);
    let (code, status) = request("native-cli/gemini", Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        status["environment"],
        serde_json::to_value(vw_api_app_identity::AppInstallationEnvironment::Windows).unwrap()
    );
    assert_eq!(status["canInstall"], true);
    let (code,preview)=request("actions/preview",json!({"action":"install","appId":"gemini","target":{"kind":"native_cli_version","version":"0.73.0"}})).await;
    assert_eq!(code, StatusCode::OK);
    let submit = |confirmed| {
        request("actions", json!({"previewId":preview["previewId"],"confirmed":confirmed}))
    };
    assert_eq!(submit(false).await.0, StatusCode::CONFLICT);
    grant(vec!["update"]);
    assert_eq!(submit(true).await.0, StatusCode::FORBIDDEN);
    assert!(!prefix.join("gemini").exists());
    grant(vec!["install", "update"]);
    let (code, op) = submit(true).await;
    assert_eq!(code, StatusCode::ACCEPTED);
    let path = format!("operations/{}", op["operationId"].as_str().unwrap());
    tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            let (code, op) = call(&router, &path, "host", Some(token), Value::Null).await;
            assert_eq!(code, StatusCode::OK);
            if op["phase"] == "terminal" {
                assert_eq!(op["status"], serde_json::to_value(TaskStatus::Completed).unwrap());
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    let (_, status) = request("native-cli/gemini", Value::Null).await;
    assert_eq!(status["installations"][0]["version"], "0.73.0");
    assert_eq!(status["managedInstallation"], status["installations"][0]["id"]);
    assert_eq!(submit(true).await.0, StatusCode::NOT_FOUND);
}
