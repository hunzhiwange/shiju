use vw_acp::built_in_agent_specs;

#[test]
fn acp_onboarding_corust_agent_registry_contract() {
    let specs = built_in_agent_specs();
    let spec = specs.get("corust-agent").expect("Corust Agent must be registered");
    assert_eq!(spec.display_name, "Corust Agent");
    if !cfg!(windows) || !spec.command.is_empty() {
        assert_eq!(
            std::path::Path::new(&spec.command).file_stem().unwrap().to_str().unwrap(),
            "corust-agent-acp"
        );
    }
    assert_eq!(vw_acp::resolve_agent_spec("corust-agent"), Some(spec.clone()));
    assert!(spec.env.is_empty());
    assert!(spec.args.is_empty());
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn windows_corust_agent_install_does_not_enable_unreviewed_launch() {
    use acp_agent_registry::{
        builtin_agent_install_supported, verify_windows_acp_launch, windows_acp_model_sources,
    };

    let x64 = cfg!(target_arch = "x86_64");
    assert_eq!(builtin_agent_install_supported("corust-agent"), x64);
    assert_eq!(windows_acp_model_sources("corust-agent"), (false, false));
    let expected = if x64 {
        "Windows ACP has no reviewed launch for the selected model source"
    } else {
        "当前 Windows 架构暂无受审 ACP 托管制品"
    };
    for session_model in [false, true] {
        let error =
            verify_windows_acp_launch("corust-agent", "corust-agent-acp.exe", &[], session_model)
                .unwrap_err();
        assert_eq!(error, expected);
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[tokio::test]
#[ignore = "requires a gateway-installed Corust 0.6.0 in a private Windows x64 test runtime"]
async fn windows_corust_agent_stock_lpac_initialize() {
    use acp_agent_registry::{reviewed_agent_command, verify_windows_acp_installation};
    use acp_host_io::isolated_stdio::spawn_isolated_stdio;
    use std::{path::Path, time::Duration};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    let (entry, args) = reviewed_agent_command("corust-agent")
        .expect("verify the installed Corust artifact")
        .expect("install Corust through the private gateway first");
    assert!(args.is_empty(), "Corust must use its stock ACP entry");
    verify_windows_acp_installation("corust-agent", &entry, &args).unwrap();
    let entry = Path::new(&entry);
    assert_eq!(
        entry.parent().and_then(Path::file_name).and_then(|name| name.to_str()),
        Some("corust-agent-0.6.0-x86_64")
    );
    let mut child =
        spawn_isolated_stdio(entry, &[]).expect("launch reviewed Corust in the offline LPAC");

    let result = tokio::time::timeout(Duration::from_secs(15), async {
        let mut stdin = child.take_stdin().unwrap();
        let stdout = child.take_stdout().unwrap();
        let mut stdout = BufReader::new(stdout.take(64 * 1024));
        let request = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}"#,
            "\n"
        );
        stdin.write_all(request.as_bytes()).await?;
        stdin.flush().await?;
        let mut frame = Vec::new();
        stdout.read_until(b'\n', &mut frame).await?;
        Ok::<_, std::io::Error>(frame)
    }).await;
    child.cancel().await.expect("reap Corust and remove its LPAC profile");
    let frame = result.expect("Corust initialize deadline").expect("Corust stdio");
    assert!(frame.ends_with(b"\n"), "missing or oversized ACP frame");
    let reply: serde_json::Value = serde_json::from_slice(&frame).expect("valid ACP JSON");
    assert_eq!(reply["id"].as_u64(), Some(1));
    assert_eq!(reply["jsonrpc"].as_str(), Some("2.0"));
    assert_eq!(reply["result"]["protocolVersion"].as_u64(), Some(1));
}

async fn run_peer(deny: bool) {
    use vw_acp::{AcpAgentConfig, AcpClient, PromptRequest, SessionStrategy};
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("peer.py");
    let capture = directory.path().join("frames.jsonl");
    std::fs::write(&script, r#"
import json,sys
for line in sys.stdin:
 r=json.loads(line)
 with open(sys.argv[1],'a') as f:f.write(line)
 if 'method' not in r:continue
 m=r['method']
 if m=='initialize':result={'protocolVersion':1,'agentCapabilities':{},'authMethods':[]}
 elif m=='session/new':result={'sessionId':'corust_agent-fixture'}
 elif m=='session/prompt':
  if r['params']['prompt'][0]['text']=='cancel':
   cancel=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(cancel)+'\n')
   assert cancel['method']=='session/cancel',cancel
   print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'stopReason':'cancelled'}}),flush=True)
   continue
  if sys.argv[2]=='deny':
   print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'corust_agent-fixture','path':sys.argv[1]+'.denied','content':'denied'}}),flush=True)
   response=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(response)+'\n')
   assert 'error' in response,response
  result={'stopReason':'end_turn'}
 else:result={}
 if 'id' in r:print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}),flush=True)
"#).unwrap();
    let client = AcpClient::new(
        "fixture",
        AcpAgentConfig {
            command: "python3".into(),
            args: vec![
                "-u".into(),
                script.display().to_string(),
                capture.display().to_string(),
                if deny { "deny" } else { "allow" }.into(),
            ],
            env: Default::default(),
        },
    )
    .with_permission_mode(vw_acp::PermissionMode::DenyAll);
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        let session = client.create_session(directory.path()).await.unwrap();
        for _ in 0..2 {
            let response = client
                .run_prompt(
                    PromptRequest::new(directory.path().to_path_buf(), "fixture")
                        .with_session_strategy(SessionStrategy::ResumeOrLoad(
                            session.session_id.clone(),
                        )),
                    &mut |_| {},
                )
                .await
                .unwrap();
            assert_eq!(response.session_id, session.session_id);
        }
        if !deny {
            let request = PromptRequest::new(directory.path().to_path_buf(), "cancel")
                .with_session_strategy(SessionStrategy::ResumeOrLoad(session.session_id.clone()));
            let mut callback = |_| {};
            let prompt = client.run_prompt(request, &mut callback);
            let cancel = async {
                while !client.has_active_prompt() {
                    tokio::task::yield_now().await;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                assert!(client.cancel(&session.session_id).await.unwrap());
            };
            let (outcome, ()) = tokio::join!(prompt, cancel);
            outcome.unwrap();
            client
                .run_prompt(
                    PromptRequest::new(directory.path().to_path_buf(), "after cancel")
                        .with_session_strategy(SessionStrategy::ResumeOrLoad(
                            session.session_id.clone(),
                        )),
                    &mut |_| {},
                )
                .await
                .unwrap();
        }
    })
    .await
    .unwrap();
    client.close().await.unwrap();
    let frames: Vec<serde_json::Value> = std::fs::read_to_string(&capture)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(frames.iter().filter(|r| r["method"] == "initialize").count(), 1);
    assert_eq!(frames.iter().filter(|r| r["method"] == "session/new").count(), 1);
    assert_eq!(
        frames.iter().filter(|r| r["method"] == "session/prompt").count(),
        if deny { 2 } else { 4 }
    );
    if !deny {
        assert!(frames.iter().any(|r| r["method"] == "session/cancel"));
    }
    if deny {
        assert_eq!(frames.iter().filter(|r| r["id"] == 900 && r.get("error").is_some()).count(), 2);
        assert!(!capture.with_extension("jsonl.denied").exists());
    }
}

#[tokio::test]
async fn acp_onboarding_corust_agent_session_lifecycle() {
    run_peer(false).await;
}

#[tokio::test]
async fn acp_onboarding_corust_agent_permission_denial() {
    run_peer(true).await;
}
