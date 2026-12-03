use vw_acp::built_in_agent_specs;

#[test]
fn acp_onboarding_deepagents_registry_contract() {
    let specs = built_in_agent_specs();
    let spec = specs.get("deepagents").expect("DeepAgents must be registered");
    assert_eq!(spec.display_name, "DeepAgents");
    if cfg!(windows) {
        if spec.command.is_empty() {
            assert!(spec.args.is_empty());
        } else {
            assert_eq!(std::path::Path::new(&spec.command).file_name().unwrap(), "node.exe");
            assert_eq!(spec.args.len(), 1);
            assert!(std::path::Path::new(&spec.args[0]).is_absolute());
            assert!(
                std::path::Path::new(&spec.args[0])
                    .ends_with("node_modules/deepagents-acp/dist/cli.js")
            );
        }
    } else if spec.command == "npx" {
        assert_eq!(spec.args, ["-y", "deepagents-acp@0.1.42"]);
    } else {
        assert_eq!(std::path::Path::new(&spec.command).file_name().unwrap(), "deepagents-acp");
        assert!(spec.args.is_empty());
    }
}

#[cfg(windows)]
#[test]
fn windows_deepagents_rejects_stock_npm_entry_for_both_model_sources() {
    use acp_agent_registry::{
        builtin_agent_install_supported, verify_windows_acp_launch, windows_acp_model_sources,
    };

    assert!(builtin_agent_install_supported("deepagents"));
    assert_eq!(windows_acp_model_sources("deepagents"), (false, false));
    let args = ["-y".into(), "deepagents-acp@0.1.42".into()];
    for session_model in [false, true] {
        let error =
            verify_windows_acp_launch("deepagents", "npx.cmd", &args, session_model).unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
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
 elif m=='session/new':result={'sessionId':'deepagents-fixture'}
 elif m=='session/prompt':
  if r['params']['prompt'][0]['text']=='cancel':
   cancel=json.loads(sys.stdin.readline())
   with open(sys.argv[1],'a') as f:f.write(json.dumps(cancel)+'\n')
   assert cancel['method']=='session/cancel',cancel
   print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'stopReason':'cancelled'}}),flush=True)
   continue
  if sys.argv[2]=='deny':
   print(json.dumps({'jsonrpc':'2.0','id':900,'method':'fs/write_text_file','params':{'sessionId':'deepagents-fixture','path':sys.argv[1]+'.denied','content':'denied'}}),flush=True)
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
            command: if cfg!(windows) { "python.exe" } else { "python3" }.into(),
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
async fn acp_onboarding_deepagents_session_lifecycle() {
    run_peer(false).await;
}

#[tokio::test]
async fn acp_onboarding_deepagents_permission_denial() {
    run_peer(true).await;
}

#[tokio::test]
async fn acp_onboarding_deepagents_unreviewed_launch_rejected() {
    let client = vw_acp::AcpClient::new(
        "deepagents",
        vw_acp::AcpAgentConfig {
            command: "npx".into(),
            args: vec!["-y".into(), "deepagents-acp@0.1.42".into()],
            env: Default::default(),
        },
    );
    let directory = tempfile::tempdir().unwrap();
    let result = client.create_session(directory.path()).await;
    let error = result.unwrap_err().to_string();
    if cfg!(windows) {
        assert!(error.contains("Windows ACP has no reviewed launch for the selected model source"));
    } else {
        assert!(error.to_lowercase().contains("reviewed"));
    }
}
