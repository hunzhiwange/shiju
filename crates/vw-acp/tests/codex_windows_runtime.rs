//! Native, credential-free acceptance of the installed Node/ACP/engine closure.
#![cfg(windows)]

use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

#[tokio::test]
#[ignore = "requires a native Windows host and the formally installed reviewed Codex runtime"]
async fn windows_codex_reviewed_bridge_initialize() {
    let (entry, args) = acp_agent_registry::reviewed_agent_command("codex")
        .unwrap()
        .expect("install Codex through the gateway's managed installer first");
    acp_agent_registry::verify_windows_acp_installation("codex", &entry, &args).unwrap();
    assert_eq!(args.len(), 1);
    assert!(PathBuf::from(&args[0]).is_absolute());
    assert_eq!(acp_agent_registry::windows_acp_model_sources("codex"), (false, false));
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let private = config_runtime_paths::windows_private_dir::PrivateTempDir::new_in(
        &local,
        "shiju-codex-acceptance-",
    )
    .unwrap();
    let mut command = tokio::process::Command::new(&entry);
    command.args(&args).env_clear();
    for key in ["SystemRoot", "SystemDrive", "WINDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    for key in ["HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "CODEX_HOME", "TEMP", "TMP"] {
        command.env(key, private.path());
    }
    command
        .current_dir(private.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let job = acp_host_io::windows_job::WindowsJob::new().unwrap();
    let mut child = job.spawn(&mut command).unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":1,\"clientCapabilities\":{},\"clientInfo\":{\"name\":\"shiju-runtime-acceptance\",\"version\":\"1\"}}}\n").await.unwrap();
    input.flush().await.unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap().take(1024 * 1024)).lines();
    let reply = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(line) = output.next_line().await.unwrap() {
            let frame: serde_json::Value = serde_json::from_str(&line).expect("ACP JSON-RPC frame");
            if frame["id"] == 1 {
                return frame;
            }
        }
        panic!("Codex bridge closed before initialization");
    })
    .await
    .expect("Codex initialization timeout");
    assert!(reply.get("error").is_none(), "Codex initialization failed");
    assert_eq!(reply["result"]["protocolVersion"], 1);
    assert_eq!(reply["result"]["agentInfo"]["version"], "2.5.0");
    drop(input);
    job.shutdown(Duration::from_secs(5)).await.unwrap();
    let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await.unwrap().unwrap();
    println!(
        "codex-runtime initialized=true credentials=false prompts_sent=0 job_empty=true exit={status}"
    );
}
