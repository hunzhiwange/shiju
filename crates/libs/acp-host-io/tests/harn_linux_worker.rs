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
    fs, io,
    net::{Ipv4Addr, SocketAddrV4},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const MODEL: &str = "deepseek-v4.1-flash-1017";
const CALL_ID: &str = "call_harn_native_fixture_read";
const TEXT: &str = "HARN_PRIVATE_FILE_CONTENT";
const FIRST: &str = "HARN_READ_COMPLETE";
const SECOND: &str = "HARN_SECOND_TURN_COMPLETE";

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

    async fn call(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})).await;
        loop {
            let frame = self.next().await;
            if frame["id"] == id && frame.get("method").is_none() {
                return frame;
            }
            assert_eq!(frame["method"], "session/update");
        }
    }

    async fn turn(
        &mut self,
        id: u32,
        session: &str,
        prompt: &str,
        allowed: Option<&Path>,
    ) -> String {
        self.send(prompt_frame(id, session, prompt)).await;
        let mut text = String::new();
        let mut read_seen = false;
        loop {
            let frame = self.next().await;
            if frame["id"] == id && frame.get("method").is_none() {
                assert_eq!(
                    frame["result"]["stopReason"], "end_turn",
                    "Harn prompt failed: {frame}"
                );
                assert_eq!(read_seen, allowed.is_some());
                return text;
            }
            assert_eq!(frame["params"]["sessionId"], session);
            if frame["method"] == "fs/read_text_file" {
                assert!(!read_seen, "Unexpected additional read");
                let path = allowed.expect("Harn read outside the approved turn");
                assert_eq!(frame["params"]["path"], path.to_str().unwrap());
                let read_id = frame.get("id").expect("Uncorrelated Harn read");
                self.send(json!({"jsonrpc":"2.0","id":read_id,"result":{
                    "content":fs::read_to_string(path).unwrap()}}))
                    .await;
                read_seen = true;
            } else {
                assert_eq!(frame["method"], "session/update");
                let update = &frame["params"]["update"];
                if update["sessionUpdate"] == "agent_message_chunk" {
                    text.push_str(update["content"]["text"].as_str().unwrap());
                }
            }
        }
    }
}

fn prompt_frame(id: u32, session: &str, prompt: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"session/prompt","params":{
        "sessionId":session,"prompt":[{"type":"text","text":prompt}]}})
}

async fn chat_request(listener: &TcpListener) -> (TcpStream, Value) {
    let (client, _) = listener.accept().await.unwrap();
    let mut client = BufReader::new(client);
    let mut line = String::new();
    client.read_line(&mut line).await.unwrap();
    assert_eq!(line.trim_end(), "POST /v1/chat/completions HTTP/1.1");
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
    let request: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(request["model"], MODEL);
    assert_eq!(request["stream"], true);
    (client.into_inner(), request)
}

fn chunk(delta: Value, finish: Value) -> String {
    let frame = json!({"id":"chatcmpl-harn-fixture","object":"chat.completion.chunk","created":1,
        "model":MODEL,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]});
    format!("data: {frame}\n\n")
}

async fn respond(client: &mut TcpStream, delta: Value, finish: &str) {
    let body = chunk(delta, json!(null)) + &chunk(json!({}), json!(finish)) + "data: [DONE]\n\n";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(response.as_bytes()).await.unwrap();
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
    timeout(Duration::from_secs(120), scenario()).await.expect("Harn acceptance timed out");
}

async fn scenario() {
    let entry = PathBuf::from(
        std::env::var_os("SHIJU_HARN_TEST_ELF").expect("Specify the measured Harn v6 ELF"),
    );
    assert_eq!(entry.canonicalize().unwrap(), entry);
    let mut native = fs::File::open(&entry).unwrap();
    let mut hash = Sha256::new();
    io::copy(&mut native, &mut hash).unwrap();
    assert_eq!(format!("{:x}", hash.finalize()), std::env::var("SHIJU_HARN_TEST_SHA256").unwrap());

    let root = tempfile::Builder::new().prefix("harn-native-review-").tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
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
    let relay_path = relay.socket_path().to_owned();
    let mut worker = Worker::spawn(
        &entry,
        &root.join("host"),
        &root.join("workspace"),
        &root.join("state"),
        &config,
        &relay_path,
    )
    .unwrap();
    let pid = worker.id().unwrap();
    let mut peer = Peer(BufReader::new(worker.take_stream().unwrap()));
    let init = peer
        .call(
            1,
            "initialize",
            json!({"protocolVersion":1,"clientCapabilities":{"fs":{"readTextFile":true}}}),
        )
        .await;
    assert_eq!(init["result"]["protocolVersion"], 1);
    assert_eq!(init["result"]["agentCapabilities"]["loadSession"], false);
    assert_eq!(init["result"]["agentCapabilities"]["mcpCapabilities"], json!({}));
    let owned = descendants(pid);
    check_native_sandbox(&owned);
    assert!(
        peer.call(
            2,
            "session/new",
            json!({"cwd":"/tmp/work","mcpServers":[{
                "name":"fixture","command":"/usr/bin/false","args":[],"env":[]
            }]})
        )
        .await
        .get("error")
        .is_some()
    );
    let new = peer.call(3, "session/new", json!({"cwd":"/tmp/work","mcpServers":[]})).await;
    let session = new["result"]["sessionId"].as_str().expect("Harn session setup failed");
    assert!(
        peer.call(
            4,
            "session/load",
            json!({"sessionId":session,"cwd":"/tmp/work","mcpServers":[]})
        )
        .await
        .get("error")
        .is_some()
    );
    let model = peer
        .call(
            5,
            "session/set_config_option",
            json!({
                "sessionId":session,"configId":"model","value":format!("fixture/{MODEL}")
            }),
        )
        .await;
    assert!(model.get("result").is_some(), "Harn selection failed: {model}");

    let model_task = tokio::spawn(async move {
        let (mut client, body) = chat_request(&listener).await;
        assert!(
            body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["function"]["name"] == "read_file")
        );
        assert!(!body["messages"].to_string().contains(TEXT));
        respond(
            &mut client,
            json!({"role":"assistant","tool_calls":[{
                "index":0,"id":CALL_ID,"type":"function",
                "function":{"name":"read_file","arguments":"{\"path\":\"/tmp/work/probe.txt\"}"}
            }]}),
            "tool_calls",
        )
        .await;
        let (mut client, body) = chat_request(&listener).await;
        assert!(body["messages"].as_array().unwrap().iter().any(|row| row["role"] == "tool"
            && row["tool_call_id"] == CALL_ID
            && row["content"].to_string().contains(TEXT)));
        respond(&mut client, json!({"role":"assistant","content":FIRST}), "stop").await;
        let (mut client, body) = chat_request(&listener).await;
        assert!(body["messages"].as_array().unwrap().iter().any(|row|
            row["role"] == "assistant" && row["content"].to_string().contains(FIRST)));
        respond(&mut client, json!({"role":"assistant","content":SECOND}), "stop").await;
        // This fixed Harn version asks the model to confirm a tool-free final answer.
        let (mut client, confirmation) = chat_request(&listener).await;
        assert!(
            confirmation["messages"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["content"].to_string().contains("restate it briefly")),
            "Expected the native completion confirmation before starting cancellation"
        );
        respond(&mut client, json!({"role":"assistant","content":SECOND}), "stop").await;
        listener
    });
    assert!(peer.turn(6, session, "Read the approved file.", Some(&allowed)).await.contains(FIRST));
    assert!(peer.turn(7, session, "Continue the same session.", None).await.contains(SECOND));
    let listener = model_task.await.unwrap();

    peer.send(prompt_frame(8, session, "Wait for cancellation.")).await;
    let (mut held, cancelled) = chat_request(&listener).await;
    assert!(cancelled["messages"].as_array().unwrap().iter().any(|row| row["role"] == "user"
        && row["content"].to_string().contains("Wait for cancellation.")));
    held.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\n").await.unwrap();
    peer.send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session}}))
        .await;
    loop {
        let frame = peer.next().await;
        if frame["id"] == 8 && frame.get("method").is_none() {
            assert_eq!(frame["result"]["stopReason"], "cancelled", "Harn cancel failed: {frame}");
            break;
        }
        assert_eq!(frame["method"], "session/update");
    }
    worker.cancel().await.unwrap();
    relay.shutdown().await;
    assert_eq!(held.read(&mut [0u8; 1]).await.unwrap(), 0);
    assert!(!relay_path.exists());
    for seen in owned {
        while Path::new(&format!("/proc/{seen}")).exists() {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
    println!(
        "Harn {} Worker: initialize; two turns; 5 authenticated Chat requests; one correlated read; MCP and load denied; cancellation and cleanup",
        std::env::consts::ARCH
    );
}
