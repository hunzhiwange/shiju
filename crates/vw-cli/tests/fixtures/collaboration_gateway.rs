use axum::{Json, Router};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use vw_agent::config::ConfigExt;
use vw_api_transport::TenantScope;

const BIN: &str = env!("CARGO_BIN_EXE_shiju");
const KEY: &str = "fixture-private-model-43";
const PAIR: &str = "fixture-private-pair-43";
pub const LABEL: &str = "工匠 四三";
pub const TASK: &str = "让工匠 四三实现示例函数";
pub const AGENT: &[&str] = &["agent", "--collaborate", "--with-agent", "craft43", "-m", TASK];

// Run global config initialization only inside the isolated helper process.
#[tokio::test]
#[ignore = "invoked by Gateway::start"]
async fn seed() {
    let root = std::env::current_dir().unwrap();
    assert_eq!(root, PathBuf::from(std::env::var_os("VIBEWINDOW_TEST_ROOT").unwrap()));
    let _ = rustls::crypto::ring::default_provider().install_default();
    vw_agent::Config::load_or_init().await.unwrap();
    let tenant = TenantScope::default();
    let api = std::env::var("FIXTURE_API").unwrap();
    assert!(api.starts_with("http://127.0.0.1:"));
    vw_agent::config::replace_gateway_skeys_for_tenant(
        &tenant,
        &[config_gateway::GatewaySkey {
            enabled: true,
            skey: None,
            skey_hash: gateway_pairing::pairing::hash_skey(PAIR),
            masked_skey: String::new(),
            name: "fixture".into(),
            expires_at: None,
            user_id: Some("0".into()),
        }],
    )
    .await
    .unwrap();
    let model = json!({"status":"active","tool_call":true});
    vw_agent::config::update_global_for_tenant(&tenant,json!({
        "gateway":{"auth_enabled":true},
        "default_provider":"local43","default_model":"local43/parent43",
        "api_url":api,"api_key":KEY,
        "providers":{"local43":{"api":api,"env":["FIXTURE_MODEL_KEY"],
            "models":{"parent43":model,"child43":model}}},
        "agents":{"main":{"defaults":{"model":{"mode":"fixed","value":{"provider":"local43","model":"parent43"}}}}}
    })).await.unwrap();
    let (project, _) =
        vw_agent::project::from_directory_with_work_properties(&tenant, &root, None).await.unwrap();
    fs::write(root.join("project-id"), project.id).unwrap();
    vw_agent::config::update_project(
        &root,
        json!({"agents":{"craft43":{
            "label":LABEL,"enabled":true,"allow_as_subagent":true,
            "provider":"local43","model":"child43","force_model_selection":true,
            "allowed_tools":["file_read","file_write"],"permission":{"file_write":"allow"}
        }}}),
    )
    .await
    .unwrap();
}

async fn model(
    body: Value,
    calls: Arc<AtomicUsize>,
) -> ([(&'static str, &'static str); 1], String) {
    let messages = body["messages"].to_string();
    let mut tool = None;
    let after_tool = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["role"] == "tool" && m["tool_call_id"] == "write43");
    let content = if messages.contains("Compile the current collaboration request") {
        let occurrence =
            if messages.contains(r#"\"bindings\":[]"#) { Value::Null } else { json!(1) };
        json!([{"id":"i","action":"implement","agent":"craft43","occurrence":occurrence,"input":"request","dependencies":[]},
               {"id":"s","action":"summarize","input":"i","dependencies":["i"]}]).to_string()
    } else if body["model"] == "child43" && !after_tool {
        let index = calls.fetch_add(1, Ordering::SeqCst);
        if messages.contains("hold43") {
            tokio::time::sleep(Duration::from_secs(90)).await;
        }
        if body["tools"]
            .as_array()
            .is_some_and(|tools| tools.iter().any(|t| t["function"]["name"] == "file_write"))
        {
            let args = json!({"path":format!("delivery-{index}.txt"),"content":"artifact43"});
            tool = Some(
                json!({"tool_calls":[{"index":0,"id":"write43","type":"function","function":{"name":"file_write","arguments":args.to_string()}}]}),
            );
        }
        "PUBLIC: done\nreceipt43".into()
    } else {
        "answer43".into()
    };
    let finish = if tool.is_some() { "tool_calls" } else { "stop" };
    let delta = tool.unwrap_or_else(|| json!({"content":content}));
    let usage = json!({"prompt_tokens":2,"completion_tokens":1,"total_tokens":3});
    if body["stream"] != true {
        let result = json!({"id":"fixture","choices":[{"index":0,"message":delta,"finish_reason":finish}],"usage":usage});
        return ([("content-type", "application/json")], result.to_string());
    }
    let first = json!({"choices":[{"index":0,"delta":delta}]});
    let last = json!({"choices":[{"index":0,"delta":{},"finish_reason":finish}],"usage":usage});
    (
        [("content-type", "text/event-stream")],
        format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n"),
    )
}

fn command(root: &Path, exe: impl AsRef<Path>) -> Command {
    let mut cmd = Command::new(exe.as_ref());
    cmd.env_clear()
        .current_dir(root)
        .stdin(Stdio::null())
        .env("HOME", root)
        .env("TMPDIR", root)
        .env("VIBEWINDOW_TEST_ROOT", root)
        .env("VIBEWINDOW_CONFIG_DIR", root.join("config"))
        .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
        .env("VIBEWINDOW_MODELS_PATH", root.join("models.json"))
        .env("FIXTURE_MODEL_KEY", KEY);
    #[cfg(unix)]
    cmd.env("PATH", "/usr/bin:/bin");
    #[cfg(windows)]
    cmd.envs(std::env::var_os("SystemRoot").map(|v| ("SystemRoot", v)))
        .env("USERPROFILE", root)
        .env("APPDATA", root)
        .env("LOCALAPPDATA", root)
        .env("TEMP", root)
        .env("TMP", root);
    cmd
}

pub struct Process {
    pub child: Child,
    out: tempfile::NamedTempFile,
    err: tempfile::NamedTempFile,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read(path: &Path) -> String {
    let text = String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned();
    for secret in [KEY, PAIR, "child-private-43"] {
        assert!(!text.contains(secret), "sensitive fixture value in process output");
    }
    text
}

impl Process {
    fn spawn(cmd: &mut Command, input: &str) -> Self {
        let out = tempfile::NamedTempFile::new().unwrap();
        let err = tempfile::NamedTempFile::new().unwrap();
        let child = cmd
            .stdout(out.reopen().unwrap())
            .stderr(err.reopen().unwrap())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut process = Self { child, out, err };
        process.child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        process
    }
    pub fn stdout(&self) -> String {
        read(self.out.path())
    }
    pub fn stderr(&self) -> String {
        read(self.err.path())
    }
    pub fn finish(mut self, success: bool) -> (String, String) {
        let deadline = Instant::now() + Duration::from_secs(55);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                let code = status.code().expect("unexpected signal");
                let (out, err) = (self.stdout(), self.stderr());
                eprintln!("code={code} stdout={} bytes stderr={} bytes", out.len(), err.len());
                assert_eq!(code == 0, success, "stdout={out} stderr={err}");
                return (out, err);
            }
            assert!(Instant::now() < deadline, "process timeout: {}", self.stderr());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

pub struct Gateway {
    pub process: Process,
    server: tokio::task::JoinHandle<()>,
    calls: Arc<AtomicUsize>,
    pub port: u16,
    pub project: String,
    root: tempfile::TempDir,
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Gateway {
    pub async fn start() -> Self {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}/v1", listener.local_addr().unwrap());
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let app = Router::new().fallback(
            axum::routing::get(|| async {
                Json(json!({"data":[{"id":"parent43"},{"id":"child43"}]}))
            })
            .post(move |Json(body): Json<Value>| model(body, counter.clone())),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let mut seed = command(&dir, std::env::current_exe().unwrap());
        Process::spawn(
            seed.args(["--ignored", "--exact", "fixture::seed"]).env("FIXTURE_API", api),
            "",
        )
        .finish(true);
        let project = fs::read_to_string(dir.join("project-id")).unwrap();
        let mut process = Process::spawn(
            command(&dir, BIN).args(["gateway", "--host", "127.0.0.1", "--port", "0"]),
            "",
        );
        let deadline = Instant::now() + Duration::from_secs(35);
        let port = loop {
            let logs = format!("{}\n{}", process.stdout(), process.stderr());
            assert!(
                process.child.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "gateway startup: {logs}"
            );
            if let Some(port) = logs.lines().find_map(|line| {
                line.strip_prefix("VibeWindow Gateway listening on http://127.0.0.1:")?
                    .trim()
                    .parse::<u16>()
                    .ok()
            }) && std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
            {
                break port;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        };
        fs::write(
            dir.join("config/gateway-client-bootstrap.json"),
            json!({"host":"127.0.0.1","port":port,"skey":PAIR}).to_string(),
        )
        .unwrap();
        Self { process, server, calls, port, project, root }
    }
    pub fn assert_deliveries(&self, count: usize) {
        assert_eq!(self.calls(), count);
        for index in 0..count {
            assert_eq!(read(&self.root.path().join(format!("delivery-{index}.txt"))), "artifact43");
        }
        assert!(!self.root.path().join(format!("delivery-{count}.txt")).exists());
    }
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
    pub fn spawn(&self, args: &[&str], input: &str) -> Process {
        Process::spawn(command(self.root.path(), BIN).args(args), input)
    }
    pub fn workbench(&self, args: &[&str], input: &str, success: bool) -> Value {
        let mut cmd = command(self.root.path(), BIN);
        cmd.args(["workbench", "--project", &self.project, "collaborate"]).args(args);
        let (out, _) = Process::spawn(&mut cmd, input).finish(success);
        let envelope: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(envelope["ok"], success);
        envelope[if success { "result" } else { "error" }].clone()
    }
    pub fn child_query(&self, parent: &str, run: &str) {
        let context =
            json!({"port":self.port,"project_id":self.project,"token":"child-private-43"});
        let mut cmd = command(self.root.path(), BIN);
        cmd.env("SHIJU_WORKBENCH_CONTEXT", context.to_string()).args([
            "workbench",
            "collaborate",
            "status",
            parent,
            "--run-id",
            run,
        ]);
        let (out, _) = Process::spawn(&mut cmd, "").finish(false);
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["error"]["code"], "unauthorized");
    }
    pub fn terminal(&self, parent: Option<&str>) -> Value {
        let dir = self.root.path().canonicalize().unwrap();
        let mut cmd = command(&dir, std::env::current_exe().unwrap());
        cmd.args(["--ignored", "--exact", "fixture::drive_terminal"])
            .env("FIXTURE_PORT", self.port.to_string());
        if let Some(id) = parent {
            cmd.env("FIXTURE_PARENT", id);
        }
        let output = tempfile::NamedTempFile::new_in(&dir).unwrap();
        Process::spawn(cmd.env("FIXTURE_OUTPUT", output.path()), "").finish(true);
        serde_json::from_str(&read(output.path())).unwrap()
    }
}

#[test]
#[ignore = "invoked in the isolated terminal environment"]
fn drive_terminal() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::current_dir().unwrap();
    let port = std::env::var("FIXTURE_PORT").unwrap().parse().unwrap();
    let parent = std::env::var("FIXTURE_PARENT").ok();
    let snapshot = cli_interaction::terminal_turn(
        &dir,
        port,
        PAIR,
        parent.as_deref(),
        &format!("/collab {TASK}"),
    );
    fs::write(std::env::var_os("FIXTURE_OUTPUT").unwrap(), snapshot.to_string()).unwrap();
}

impl Gateway {
    pub fn interactive_start(&self) {
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};
        use std::io::Read;
        let pair = native_pty_system()
            .openpty(PtySize { rows: 36, cols: 120, ..Default::default() })
            .unwrap();
        let mut cmd = CommandBuilder::new(BIN);
        cmd.arg("agent");
        cmd.cwd(self.root.path());
        cmd.env_clear();
        for (name, value) in command(self.root.path(), BIN).get_envs() {
            cmd.env(name, value.unwrap());
        }
        cmd.env("TERM", "xterm-256color");
        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut chunk = [0; 4096];
            let mut screen = Vec::new();
            while let Ok(n) = reader.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                screen.extend_from_slice(&chunk[..n]);
                if screen.windows(5).any(|w| w == b"ShiJu") {
                    let _ = tx.send(());
                    break;
                }
                if screen.len() > 1024 * 1024 {
                    break;
                }
            }
            screen
        });
        let ready = rx.recv_timeout(Duration::from_secs(30));
        let _ = child.kill();
        let _ = child.wait();
        drop(pair.master);
        let bytes = reader.join().unwrap();
        let screen = String::from_utf8_lossy(&bytes);
        assert!(!screen.contains(KEY) && !screen.contains(PAIR));
        assert!(ready.is_ok() && screen.contains("\x1b[?1049h"), "missing alternate-screen TUI");
        assert!(!screen.contains("request_id="));
    }
}
