//! Native candidate acceptance against a synthetic Chat endpoint through the real Worker.
#![cfg(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "aarch64", target_arch = "x86_64")
))]

use acp_host_io::isolated_stdio::{PrivateStdioRelay, harn::Worker};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    ffi::OsStr,
    fs,
    net::{Ipv4Addr, SocketAddrV4},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream},
    net::{TcpListener, TcpStream},
    time::{Instant, timeout_at},
};

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MODEL: &str = "deepseek-v4.1-flash-1017";
const CALL_ID: &str = "call_harn_native_fixture_read";
const TEXT: &str = "HARN_PRIVATE_FILE_CONTENT";
const FIRST: &str = "HARN_READ_COMPLETE";
const SECOND: &str = "HARN_SECOND_TURN_COMPLETE";
const DEFAULT_BUDGET_SECS: u64 = 120;
const MAX_BUDGET_SECS: u64 = 300;
const CLEANUP_GRACE: Duration = Duration::from_secs(5);

fn probe_budget(value: Option<&OsStr>) -> Option<Duration> {
    match value {
        None => Some(Duration::from_secs(DEFAULT_BUDGET_SECS)),
        Some(value) => value
            .to_str()?
            .parse::<u64>()
            .ok()
            .filter(|seconds| (DEFAULT_BUDGET_SECS..=MAX_BUDGET_SECS).contains(seconds))
            .map(Duration::from_secs),
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(u32)]
enum AcpRequest {
    Initialize = 1,
    McpRejection,
    SessionNew,
    LoadRejection,
    ModelSelection,
    FirstTurn,
    SecondTurn,
    CancelTurn,
}

#[derive(Clone, Copy, Debug)]
enum ChatRequest {
    ReadTool,
    ToolResult,
    Followup,
    FollowupConfirmation,
    CancelTurn,
}

#[derive(Debug)]
enum Event {
    ArtifactVerificationStarted,
    ArtifactVerified,
    RelayReady,
    WorkerSpawnStarted,
    WorkerSpawned,
    NativeSandboxVerified,
    AcpSending,
    AcpSent,
    AcpReply,
    ReadCallbackReceived,
    ReadCallbackReplied,
    CancelNotificationSent,
    RelayConnected,
    RelayRequestValidated,
    RelayReplyWritten,
    ProbeDeadlineElapsed,
    CleanupStarted,
    WorkerReaped,
    RelayStopped,
    CleanupVerified,
    CleanupDeadlineElapsed,
    CleanupUnverified,
    Completed,
}

struct Trace {
    started: Instant,
    cleanup_verified: Cell<bool>,
}

impl Trace {
    fn event(&self, event: Event) {
        self.write(format_args!("event={event:?}"));
    }

    fn acp(&self, event: Event, request: AcpRequest) {
        self.write(format_args!("event={event:?} request={request:?}"));
    }

    fn relay(&self, event: Event, request: ChatRequest) {
        self.write(format_args!("event={event:?} request={request:?}"));
    }

    fn write(&self, fields: std::fmt::Arguments<'_>) {
        eprintln!("harn_worker elapsed_ms={} {fields}", self.started.elapsed().as_millis());
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        if !self.cleanup_verified.get() {
            self.event(Event::CleanupUnverified);
        }
    }
}

fn file(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

struct Peer(BufReader<DuplexStream>);

impl Peer {
    async fn send(&mut self, frame: Value) {
        let mut bytes = serde_json::to_vec(&frame).unwrap();
        bytes.push(b'\n');
        self.0.get_mut().write_all(&bytes).await.unwrap();
    }

    async fn next(&mut self) -> Value {
        let mut line = String::new();
        let count = self.0.read_line(&mut line).await.unwrap();
        assert!(count > 0, "Harn worker disconnected");
        serde_json::from_str(&line).unwrap()
    }

    async fn call(
        &mut self,
        trace: &Trace,
        request: AcpRequest,
        method: &str,
        params: Value,
    ) -> Value {
        let id = request as u32;
        trace.acp(Event::AcpSending, request);
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})).await;
        trace.acp(Event::AcpSent, request);
        loop {
            let frame = self.next().await;
            if frame["id"] == id && frame.get("method").is_none() {
                trace.acp(Event::AcpReply, request);
                return frame;
            }
            assert!(frame["method"] == "session/update", "Unexpected ACP message before reply");
        }
    }

    async fn turn(
        &mut self,
        trace: &Trace,
        request: AcpRequest,
        session: &str,
        prompt: &str,
        allowed: Option<&Path>,
    ) -> String {
        self.prompt(trace, request, session, prompt).await;
        let mut text = String::new();
        let mut read_seen = false;
        loop {
            let frame = self.next().await;
            if frame["id"] == request as u32 && frame.get("method").is_none() {
                trace.acp(Event::AcpReply, request);
                assert!(frame["result"]["stopReason"] == "end_turn", "Harn prompt failed");
                assert_eq!(read_seen, allowed.is_some());
                return text;
            }
            assert!(frame["params"]["sessionId"] == session, "Unexpected ACP session");
            if frame["method"] == "fs/read_text_file" {
                assert!(!read_seen, "Unexpected additional read");
                let path = allowed.expect("Harn read outside the approved turn");
                assert!(
                    frame["params"]["path"] == path.to_str().unwrap(),
                    "Unexpected ACP read path"
                );
                let read_id = frame.get("id").expect("Uncorrelated Harn read");
                trace.event(Event::ReadCallbackReceived);
                self.send(json!({"jsonrpc":"2.0","id":read_id,"result":{
                    "content":fs::read_to_string(path).unwrap()}}))
                    .await;
                trace.event(Event::ReadCallbackReplied);
                read_seen = true;
            } else {
                assert!(frame["method"] == "session/update", "Unexpected ACP turn message");
                let update = &frame["params"]["update"];
                if update["sessionUpdate"] == "agent_message_chunk" {
                    text.push_str(update["content"]["text"].as_str().unwrap());
                }
            }
        }
    }

    async fn prompt(&mut self, trace: &Trace, request: AcpRequest, session: &str, prompt: &str) {
        trace.acp(Event::AcpSending, request);
        self.send(prompt_frame(request as u32, session, prompt)).await;
        trace.acp(Event::AcpSent, request);
    }
}

fn prompt_frame(id: u32, session: &str, prompt: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"session/prompt","params":{
        "sessionId":session,"prompt":[{"type":"text","text":prompt}]}})
}

async fn chat_request(
    trace: &Trace,
    request: ChatRequest,
    listener: &TcpListener,
) -> (TcpStream, Value) {
    let (client, _) = listener.accept().await.unwrap();
    trace.relay(Event::RelayConnected, request);
    let mut client = BufReader::new(client);
    let mut line = String::new();
    client.read_line(&mut line).await.unwrap();
    assert!(
        line.trim_end() == "POST /v1/chat/completions HTTP/1.1",
        "Unexpected fixture HTTP route"
    );
    let mut authenticated = false;
    let mut size = None;
    loop {
        line.clear();
        assert_ne!(client.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("authorization") {
                authenticated = value.trim().strip_prefix("Bearer ") == Some(TOKEN);
            }
            if key.eq_ignore_ascii_case("content-length") {
                size = Some(value.trim().parse::<usize>().unwrap());
            }
        }
    }
    assert!(authenticated, "Invalid fixture relay authentication");
    let size = size.expect("Missing fixture request length");
    assert!((1..=256 * 1024).contains(&size));
    let mut body = vec![0; size];
    client.read_exact(&mut body).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert!(body["model"] == MODEL && body["stream"] == true, "Unexpected fixture model request");
    trace.relay(Event::RelayRequestValidated, request);
    (client.into_inner(), body)
}

fn chunk(delta: Value, finish: Value) -> String {
    let frame = json!({"id":"chatcmpl-harn-fixture","object":"chat.completion.chunk","created":1,
        "model":MODEL,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
    format!("data: {frame}\n\n")
}

async fn respond(
    trace: &Trace,
    request: ChatRequest,
    client: &mut TcpStream,
    delta: Value,
    finish: &str,
) {
    let body = chunk(delta, json!(null)) + &chunk(json!({}), json!(finish)) + "data: [DONE]\n\n";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(response.as_bytes()).await.unwrap();
    trace.relay(Event::RelayReplyWritten, request);
}

fn descendants(root: u32) -> Vec<u32> {
    let mut discovered = vec![root];
    let mut index = 0;
    while let Some(pid) = discovered.get(index).copied() {
        if let Ok(children) = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")) {
            discovered.extend(children.split_whitespace().map(|pid| pid.parse::<u32>().unwrap()));
        }
        index += 1;
    }
    discovered
}

fn check_native_sandbox(pids: &[u32]) {
    let native = pids
        .iter()
        .find(|pid| {
            fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|bytes| {
                bytes.split(|byte| *byte == 0).skip(1).eq([
                    b"serve".as_slice(),
                    b"acp",
                    b"--session-environment",
                    b"isolated",
                    b"/run/shiju/config/agent.harn",
                    b"",
                ])
            })
        })
        .expect("Missing isolated Harn native child");
    let status = fs::read_to_string(format!("/proc/{native}/status")).unwrap();
    for (key, expected) in [("NoNewPrivs", "1"), ("Seccomp", "2"), ("Seccomp_filters", "2")] {
        assert!(
            status
                .lines()
                .filter_map(|line| line.split_once(':'))
                .any(|(name, value)| name == key && value.trim() == expected),
            "Missing {key}={expected}"
        );
    }
    assert!(
        status
            .lines()
            .filter_map(|line| line.split_once(':'))
            .any(|(name, value)| name == "NSpid" && value.split_whitespace().count() > 1)
    );
}

#[tokio::test]
#[ignore = "requires a measured v6 Harn ELF and a matching native GNU Linux sandbox"]
async fn harn_v6_native_readonly_worker() {
    let budget = probe_budget(std::env::var_os("SHIJU_HARN_TEST_TIMEOUT_SECS").as_deref())
        .expect("SHIJU_HARN_TEST_TIMEOUT_SECS must be an integer from 120 to 300");
    let trace = Trace { started: Instant::now(), cleanup_verified: Cell::new(false) };
    trace.write(format_args!("event=ProbeStarted budget_seconds={}", budget.as_secs()));
    scenario(&trace, trace.started + budget).await;
}

async fn scenario(trace: &Trace, deadline: Instant) {
    let setup = async {
        trace.event(Event::ArtifactVerificationStarted);
        let entry = PathBuf::from(
            std::env::var_os("SHIJU_HARN_TEST_ELF").expect("Specify the measured Harn v6 ELF"),
        );
        assert!(entry.canonicalize().unwrap() == entry, "Harn ELF path is not canonical");
        let mut native = tokio::fs::File::open(&entry).await.unwrap();
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1024 * 1024];
        loop {
            let count = native.read(&mut buffer).await.unwrap();
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        assert_eq!(
            format!("{:x}", hash.finalize()),
            std::env::var("SHIJU_HARN_TEST_SHA256").unwrap()
        );
        trace.event(Event::ArtifactVerified);

        let temporary = tempfile::Builder::new().prefix("harn-native-review-").tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        for name in ["workspace", "state", "config", "host"] {
            fs::DirBuilder::new().mode(0o700).create(root.join(name)).unwrap();
        }
        // Only the approved ACP read fixture sees the content. The native sandbox's work tree is empty.
        let allowed = root.join("host/probe.txt");
        file(&allowed, TEXT.as_bytes());
        let config = root.join("config");
        file(&config.join("harn.json"), json!({"schema":1,"token":TOKEN}).to_string().as_bytes());
        file(&config.join("providers.toml"),
            b"default_provider = \"fixture\"\n[providers.fixture]\nbase_url = \"http://127.0.0.1:1/v1\"\nchat_endpoint = \"/chat/completions\"\nauth_style = \"bearer\"\nauth_env = \"SHIJU_HARN_RELAY_TOKEN\"\n");
        file(
            &config.join("agent.harn"),
            include_bytes!("../../../../patches/acp-model-source/harn/agent.harn"),
        );

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let relay = PrivateStdioRelay::start(SocketAddrV4::new(
            Ipv4Addr::LOCALHOST,
            listener.local_addr().unwrap().port(),
        ))
        .unwrap();
        trace.event(Event::RelayReady);
        trace.event(Event::WorkerSpawnStarted);
        let worker = Worker::spawn(
            &entry,
            &root.join("host"),
            &root.join("workspace"),
            &root.join("state"),
            &config,
            relay.socket_path(),
        )
        .unwrap();
        trace.event(Event::WorkerSpawned);
        (temporary, allowed, listener, relay, worker)
    };
    let (temporary, allowed, listener, relay, mut worker) =
        timeout_at(deadline, setup).await.unwrap_or_else(|_| {
            trace.event(Event::ProbeDeadlineElapsed);
            panic!("Harn probe timed out during startup");
        });
    let relay_path = relay.socket_path().to_owned();
    let pid = worker.id().unwrap();
    let mut peer = Peer(BufReader::new(worker.take_stream().unwrap()));
    let mut owned = Vec::new();
    let mut protocol =
        timeout_at(deadline, exercise(trace, &mut peer, listener, &allowed, pid, &mut owned)).await;
    let cleanup_deadline = if protocol.is_err() {
        trace.event(Event::ProbeDeadlineElapsed);
        Instant::now() + CLEANUP_GRACE
    } else {
        deadline
    };
    trace.event(Event::CleanupStarted);
    let cleanup = timeout_at(cleanup_deadline, async {
        owned.extend(descendants(pid));
        owned.sort_unstable();
        owned.dedup();
        let worker_result = worker.cancel().await;
        if worker_result.is_ok() {
            trace.event(Event::WorkerReaped);
        }
        relay.shutdown().await;
        assert!(!relay_path.exists());
        trace.event(Event::RelayStopped);
        worker_result.expect("Could not reap Harn Worker");
        if let Ok(held) = &mut protocol {
            assert_eq!(held.read(&mut [0u8; 1]).await.unwrap(), 0);
        }
        for seen in owned {
            while Path::new(&format!("/proc/{seen}")).exists() {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
        temporary.close().expect("Could not remove Harn fixture directory");
        trace.cleanup_verified.set(true);
        trace.event(Event::CleanupVerified);
    })
    .await;

    let cleanup_in_time = cleanup.is_ok() && Instant::now() < cleanup_deadline;
    if !cleanup_in_time {
        trace.event(Event::CleanupDeadlineElapsed);
    }
    assert!(protocol.is_ok(), "Harn probe timed out during the protocol exercise");
    assert!(cleanup_in_time, "Harn probe timed out during cleanup");
    trace.event(Event::Completed);
    println!(
        "Harn {} Worker: initialize; two turns; 5 authenticated Chat requests; one correlated read; MCP and load denied; cancellation and cleanup",
        std::env::consts::ARCH
    );
}

async fn exercise(
    trace: &Trace,
    peer: &mut Peer,
    listener: TcpListener,
    allowed: &Path,
    pid: u32,
    owned: &mut Vec<u32>,
) -> TcpStream {
    let init = peer
        .call(
            trace,
            AcpRequest::Initialize,
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":true}}}),
        )
        .await;
    assert!(init["result"]["protocolVersion"] == 1, "Unexpected ACP protocol version");
    assert!(
        init["result"]["agentCapabilities"]["loadSession"] == false,
        "Unexpected load capability"
    );
    assert!(
        init["result"]["agentCapabilities"]["mcpCapabilities"] == json!({}),
        "Unexpected MCP capability"
    );
    *owned = descendants(pid);
    check_native_sandbox(owned);
    trace.event(Event::NativeSandboxVerified);
    assert!(
        peer.call(
            trace,
            AcpRequest::McpRejection,
            "session/new",
            json!({"cwd":"/tmp/work","mcpServers":[{
                "name":"fixture","command":"/usr/bin/false","args":[],"env":[]
            }]})
        )
        .await
        .get("error")
        .is_some()
    );
    let new = peer
        .call(
            trace,
            AcpRequest::SessionNew,
            "session/new",
            json!({"cwd":"/tmp/work","mcpServers":[]}),
        )
        .await;
    let session = new["result"]["sessionId"].as_str().expect("Harn session setup failed");
    assert!(
        peer.call(
            trace,
            AcpRequest::LoadRejection,
            "session/load",
            json!({"sessionId":session,"cwd":"/tmp/work","mcpServers":[]})
        )
        .await
        .get("error")
        .is_some()
    );
    let model = peer
        .call(
            trace,
            AcpRequest::ModelSelection,
            "session/set_config_option",
            json!({
                "sessionId":session,"configId":"model","value":format!("fixture/{MODEL}")
            }),
        )
        .await;
    assert!(model.get("result").is_some(), "Harn selection failed");

    let fixture = async {
        let (mut client, body) = chat_request(trace, ChatRequest::ReadTool, &listener).await;
        assert!(
            body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["function"]["name"] == "read_file")
        );
        assert!(!body["messages"].to_string().contains(TEXT));
        respond(
            trace,
            ChatRequest::ReadTool,
            &mut client,
            json!({"role":"assistant","tool_calls":[{
                "index":0,"id":CALL_ID,"type":"function",
                "function":{"name":"read_file","arguments":"{\"path\":\"/tmp/work/probe.txt\"}"}
            }]}),
            "tool_calls",
        )
        .await;
        let (mut client, body) = chat_request(trace, ChatRequest::ToolResult, &listener).await;
        assert!(body["messages"].as_array().unwrap().iter().any(|row| row["role"] == "tool"
            && row["tool_call_id"] == CALL_ID
            && row["content"].to_string().contains(TEXT)));
        respond(
            trace,
            ChatRequest::ToolResult,
            &mut client,
            json!({"role":"assistant","content":FIRST}),
            "stop",
        )
        .await;
        let (mut client, body) = chat_request(trace, ChatRequest::Followup, &listener).await;
        assert!(body["messages"].as_array().unwrap().iter().any(|row|
            row["role"] == "assistant" && row["content"].to_string().contains(FIRST)));
        respond(
            trace,
            ChatRequest::Followup,
            &mut client,
            json!({"role":"assistant","content":SECOND}),
            "stop",
        )
        .await;
        // This fixed Harn version asks the model to confirm a tool-free final answer.
        let (mut client, confirmation) =
            chat_request(trace, ChatRequest::FollowupConfirmation, &listener).await;
        assert!(
            confirmation["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["content"].to_string().contains("restate it briefly")),
            "Expected the native completion confirmation before starting cancellation"
        );
        respond(
            trace,
            ChatRequest::FollowupConfirmation,
            &mut client,
            json!({"role":"assistant","content":SECOND}),
            "stop",
        )
        .await;
    };
    let turns = async {
        assert!(
            peer.turn(
                trace,
                AcpRequest::FirstTurn,
                session,
                "Read the approved file.",
                Some(allowed)
            )
            .await
            .contains(FIRST)
        );
        assert!(
            peer.turn(trace, AcpRequest::SecondTurn, session, "Continue the same session.", None)
                .await
                .contains(SECOND)
        );
    };
    // Keep the fixture in the same future so a probe deadline cancels both sides.
    tokio::join!(fixture, turns);

    peer.prompt(trace, AcpRequest::CancelTurn, session, "Wait for cancellation.").await;
    let (mut held, cancelled) = chat_request(trace, ChatRequest::CancelTurn, &listener).await;
    assert!(cancelled["messages"].as_array().unwrap().iter().any(|row| row["role"] == "user"
        && row["content"].to_string().contains("Wait for cancellation.")));
    held.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n").await.unwrap();
    trace.relay(Event::RelayReplyWritten, ChatRequest::CancelTurn);
    peer.send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session}}))
        .await;
    trace.event(Event::CancelNotificationSent);
    loop {
        let frame = peer.next().await;
        if frame["id"] == AcpRequest::CancelTurn as u32 && frame.get("method").is_none() {
            trace.acp(Event::AcpReply, AcpRequest::CancelTurn);
            assert!(frame["result"]["stopReason"] == "cancelled", "Harn cancel failed");
            return held;
        }
        assert!(frame["method"] == "session/update", "Unexpected ACP cancellation message");
    }
}
