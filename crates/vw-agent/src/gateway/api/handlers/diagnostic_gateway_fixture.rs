use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};
use vw_api_transport::id::TenantScope;
use gateway_endpoint::GatewayEndpoint;
use vw_gateway_client::GatewayClient;

const CHILD_TEST: &str = "gateway::api::handlers::diagnostic_gateway_fixture::gateway_child";
const GATEWAY_LINE: &str = "VibeWindow Gateway listening on http://127.0.0.1:";
pub(super) const HOST: &str = local_app_auth::HOST_ID;
pub(super) const MANAGER: &str = "fixture-diagnostic-manager-token-00001";

#[tokio::test]
#[ignore = "started as a separate process with a private gateway configuration"]
async fn gateway_child() {
    let home = std::env::current_dir().unwrap().canonicalize().unwrap();
    assert_eq!(crate::global::paths().home, home);
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = crate::Config {
        workspace_dir: home.join("workspace"),
        config_path: home.join("config.toml"),
        ..Default::default()
    };
    fs::create_dir_all(&config.workspace_dir).unwrap();
    crate::gateway::run_gateway("127.0.0.1", 0, config).await.unwrap();
}

pub(super) struct GatewayProcess {
    child: Child,
    output: tempfile::NamedTempFile,
}

impl Drop for GatewayProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(super) async fn spawn_gateway(home: &Path) -> (GatewayProcess, u16) {
    let home = home.canonicalize().unwrap();
    let output = tempfile::NamedTempFile::new_in(&home).unwrap();
    let log = output.reopen().unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--ignored", "--exact", CHILD_TEST, "--nocapture"])
        .current_dir(&home)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("VIBEWINDOW_TEST_ROOT", &home)
        .env("CODEX_HOME", home.join(".codex"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("USER", "shiju-diagnostic-fixture")
        .env("TMPDIR", &home)
        .stdin(Stdio::null())
        .stdout(log.try_clone().unwrap())
        .stderr(log);

    for key in ["CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut process = GatewayProcess { child: command.spawn().unwrap(), output };
    let health =
        reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(2)).build().unwrap();
    let port = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let log = fs::read_to_string(process.output.path()).unwrap();
            assert!(process.child.try_wait().unwrap().is_none(), "gateway exited: {log}");
            if let Some(port) = log.lines().find_map(|line| line.strip_prefix(GATEWAY_LINE))
                && let Ok(port) = port.parse()
                && let Ok(response) =
                    health.get(format!("http://127.0.0.1:{port}/v1/health")).send().await
                && response.status().is_success()
            {
                break port;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("gateway health never became ready");
    (process, port)
}

pub(super) fn client(port: u16, company: &str) -> GatewayClient {
    GatewayClient::new(
        GatewayEndpoint::new("127.0.0.1", port)
            .with_tenant_scope(TenantScope::new("p", company).unwrap()),
    )
    .unwrap()
}
