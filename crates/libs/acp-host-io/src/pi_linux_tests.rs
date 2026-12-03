use super::*;

#[test]
fn pi_linux_binding_rejects_invalid_model_credential_and_limits() {
    let token = "a".repeat(64);
    assert!(validate_binding("model", &token, 16000, 4096).is_ok());
    for (model, token, context, output) in [
        ("", token.as_str(), 16000, 4096),
        ("model\n", token.as_str(), 16000, 4096),
        ("model", "fixture-provider-key", 16000, 4096),
        ("model", token.as_str(), 16000, 0),
        ("model", token.as_str(), 16000, 16001),
        ("model", token.as_str(), u64::MAX, 4096),
    ] {
        assert!(validate_binding(model, token, context, output).is_err());
    }
}

fn fixture(root: &Path) -> String {
    fs::create_dir(root.join("package")).unwrap();
    let node = root.join("package/node");
    fs::write(&node, b"pinned-node").unwrap();
    fs::set_permissions(&node, fs::Permissions::from_mode(0o700)).unwrap();
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema": 1,
        "target": format!("{}-unknown-linux-gnu", std::env::consts::ARCH),
        "managed_files": {"package/node": {
            "sha256": format!("{:x}", Sha256::digest(b"pinned-node")), "executable": true,
        }},
    }))
    .unwrap();
    fs::write(root.join("managed-files.json"), &bytes).unwrap();
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn pi_linux_runtime_copies_only_measured_inputs_and_detaches_from_source() {
    let source = tempfile::tempdir().unwrap();
    let source = source.path().canonicalize().unwrap();
    let digest = fixture(&source);
    fs::write(source.join("package/unexpected.mjs"), b"unmeasured code").unwrap();
    let stage = tempfile::tempdir().unwrap();
    stage_runtime(&source, stage.path(), &digest).unwrap();
    assert!(!stage.path().join("package/unexpected.mjs").exists());
    fs::write(source.join("package/node"), b"replaced source").unwrap();
    assert_eq!(fs::read(stage.path().join("package/node")).unwrap(), b"pinned-node");
}

#[test]
fn pi_linux_runtime_rejects_manifest_payload_mode_and_link_tampering() {
    for kind in ["manifest", "payload", "mode", "link"] {
        let source = tempfile::tempdir().unwrap();
        let root = source.path().canonicalize().unwrap();
        let digest = fixture(&root);
        let node = root.join("package/node");
        match kind {
            "manifest" => fs::write(root.join("managed-files.json"), b"{}").unwrap(),
            "payload" => fs::write(&node, b"tampered").unwrap(),
            "mode" => fs::set_permissions(&node, fs::Permissions::from_mode(0o600)).unwrap(),
            "link" => {
                fs::rename(&node, root.join("other-node")).unwrap();
                std::os::unix::fs::symlink(root.join("other-node"), &node).unwrap();
            }
            _ => unreachable!(),
        }
        let stage = tempfile::tempdir().unwrap();
        assert!(stage_runtime(&root, stage.path(), &digest).is_err(), "{kind}");
    }
}

#[test]
fn pi_linux_runtime_rejects_wrong_target_even_with_matching_manifest_digest() {
    let source = tempfile::tempdir().unwrap();
    let root = source.path().canonicalize().unwrap();
    fixture(&root);
    let path = root.join("managed-files.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["target"] = serde_json::json!("other-linux-target");
    let bytes = serde_json::to_vec(&manifest).unwrap();
    fs::write(path, &bytes).unwrap();
    let digest = format!("{:x}", Sha256::digest(bytes));
    let stage = tempfile::tempdir().unwrap();
    assert!(stage_runtime(&root, stage.path(), &digest).is_err());
}

// Kept ignored until an authorized native GNU host runs the offline sandbox.
// The fixture substitutes only the remote model endpoint, not Pi or ACP.
#[tokio::test]
#[ignore = "requires native GNU Linux, bwrap and SHIJU_PI_LINUX_CANDIDATE_ROOT"]
async fn pi_linux_candidate_native_two_turns_and_cleanup() {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;
    use tokio::process::{ChildStdin, ChildStdout};

    async fn call(
        stdin: &mut ChildStdin,
        stdout: &mut BufReader<ChildStdout>,
        id: u64,
        method: &str,
        params: serde_json::Value,
    ) -> serde_json::Value {
        let line = serde_json::to_vec(&serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": method, "params": params,
        }))
        .unwrap();
        stdin.write_all(&line).await.unwrap();
        stdin.write_all(b"\n").await.unwrap();
        loop {
            let mut line = String::new();
            assert!(
                stdout.read_line(&mut line).await.unwrap() > 0,
                "Pi exited before ACP response"
            );
            let frame: serde_json::Value = serde_json::from_str(&line).unwrap();
            if frame["id"] == id {
                assert!(frame.get("error").is_none(), "Pi ACP response failed");
                return frame["result"].clone();
            }
        }
    }

    tokio::time::timeout(std::time::Duration::from_secs(90), async {
        let runtime = std::env::var_os("SHIJU_PI_LINUX_CANDIDATE_ROOT")
            .expect("set SHIJU_PI_LINUX_CANDIDATE_ROOT to this architecture's assembled tree");
        let token = "b".repeat(64);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = match listener.local_addr().unwrap() {
            std::net::SocketAddr::V4(address) => address,
            _ => unreachable!(),
        };
        let expected_token = token.clone();
        let (started, held) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();
            let mut started = Some(started);
            for turn in 1..=3 {
                let (stream, _) = listener.accept().await.unwrap();
                let mut stream = BufReader::new(stream);
                let mut headers = String::new();
                loop {
                    let mut line = String::new();
                    assert!(stream.read_line(&mut line).await.unwrap() > 0);
                    headers.push_str(&line);
                    assert!(headers.len() < 65536);
                    if line == "\r\n" { break; }
                }
                let headers_lower = headers.to_ascii_lowercase();
                assert!(headers_lower.starts_with("post /v1/chat/completions http/1.1\r\n"));
                assert!(headers_lower.contains(&format!("authorization: bearer {expected_token}\r\n")));
                let length = headers_lower.lines().find_map(|line| {
                    line.strip_prefix("content-length: ").and_then(|length| length.parse::<usize>().ok())
                }).unwrap();
                assert!(length < 8 * 1024 * 1024);
                let mut body = vec![0; length]; stream.read_exact(&mut body).await.unwrap();
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["model"], "fixture-pi-model");
                assert_eq!(body["stream"], true);
                assert!(body.get("tools").is_none_or(|tools| tools.as_array().is_some_and(Vec::is_empty)));
                assert!(body["messages"].to_string().contains(&format!("Pi fixture turn {turn}")));
                if turn == 2 {
                    assert!(body["messages"].to_string().contains("PI_CANDIDATE_REPLY_1"));
                }
                requests.push(body);
                if turn == 3 {
                    stream.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n: held\n\n").await.unwrap();
                    started.take().unwrap().send(()).unwrap();
                    let mut remaining = Vec::new();
                    // Killing the candidate must close the active host TCP stream.
                    stream.read_to_end(&mut remaining).await.unwrap();
                    break;
                }
                let first = serde_json::json!({"id": "fixture", "object": "chat.completion.chunk",
                    "created": 1, "model": "fixture-pi-model", "choices": [{"index": 0,
                        "delta": {"role": "assistant", "content": format!("PI_CANDIDATE_REPLY_{turn}")},
                        "finish_reason": null}]});
                let last = serde_json::json!({"id": "fixture", "object": "chat.completion.chunk",
                    "created": 1, "model": "fixture-pi-model", "choices": [{"index": 0,
                        "delta": {}, "finish_reason": "stop"}]});
                let body = format!("data: {first}\n\ndata: {last}\n\ndata: [DONE]\n\n");
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                stream.get_mut().write_all(reply.as_bytes()).await.unwrap();
                stream.get_mut().shutdown().await.unwrap();
            }
            requests
        });
        let mut candidate = spawn_candidate(Path::new(&runtime), address, "fixture-pi-model", &token, 16000, 4096).unwrap();
        let private_root = candidate._directory.path().to_path_buf();
        let mut stdin = candidate.process().take_stdin().unwrap();
        let mut stdout = BufReader::new(candidate.process().take_stdout().unwrap());
        // Drain diagnostics without retaining potentially sensitive supplier text.
        let mut stderr = candidate.process().take_stderr().unwrap();
        let diagnostics = tokio::spawn(async move {
            tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await.unwrap();
        });
        let hello = call(&mut stdin, &mut stdout, 1, "initialize", serde_json::json!({
            "protocolVersion": 1, "clientCapabilities": {},
        })).await;
        assert_eq!(hello["agentInfo"]["name"], "pi-acp");
        assert_eq!(hello["agentInfo"]["version"], "0.0.22");
        assert_eq!(hello["authMethods"], serde_json::json!([]));
        assert_eq!(hello["agentCapabilities"]["promptCapabilities"]["image"], false);
        let session = call(&mut stdin, &mut stdout, 2, "session/new", serde_json::json!({
            "cwd": "/tmp/work", "mcpServers": [],
        })).await;
        for turn in 1..=2 {
            let reply = call(&mut stdin, &mut stdout, turn + 2, "session/prompt", serde_json::json!({
                "sessionId": session["sessionId"],
                "prompt": [{"type": "text", "text": format!("Pi fixture turn {turn}")}],
            })).await;
            assert_eq!(reply["stopReason"], "end_turn");
        }
        let held_prompt = serde_json::json!({"jsonrpc": "2.0", "id": 5,
            "method": "session/prompt", "params": {"sessionId": session["sessionId"],
            "prompt": [{"type": "text", "text": "Pi fixture turn 3"}]}});
        stdin.write_all(format!("{held_prompt}\n").as_bytes()).await.unwrap();
        held.await.unwrap();
        candidate.cancel().await.unwrap();
        assert_eq!(server.await.unwrap().len(), 3);
        diagnostics.await.unwrap();
        drop(stdin); drop(stdout); drop(candidate);
        assert!(!private_root.exists());
    }).await.expect("native Pi candidate acceptance timed out");
}
